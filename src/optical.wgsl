// Homogeneous dielectric in air, with an optional rough finish per surface.
struct Params {
    size: vec4<u32>, // width, height, previous sample count, plane count
    right: vec4<f32>, // xyz, orthographic width
    up: vec4<f32>, // xyz, orthographic height
    eye: vec4<f32>, // xyz, origin distance
    material: vec4<f32>, // IOR, physical mm per render unit, exposure multiplier, max bounces
    absorption: vec4<f32>, // xyz coefficients, w samples in this dispatch
    light: vec4<f32>, // xyz direction, cosine angular radius
    radiance: vec4<f32>, // linear RGB, intensity
    stage: vec4<f32>, // projected center XY and inverse covariance diagonal
    stage_params: vec4<f32>, // inverse covariance cross term, light power, bench mode, bench height
    map_info: vec4<u32>, // width and immutable map fingerprint
    background: vec4<f32>, // linear RGB receiving backplate, w first image row of this dispatch
    dispersion: vec4<f32>, // enabled B-G, wavelength count, finish table present, reserved
    spectral: array<vec4<f32>,24>, // RI at wavelength, normalized RGB response weights
};
@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var<storage, read> planes: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read_write> accumulation: array<vec4<f32>>;
@group(0) @binding(3) var output_image: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(4) var<storage, read> lighting_pixels: array<vec4<f32>>;

// Deterministic subpixel coverage; sample zero is the pixel center.
fn radical_inverse(index_in:u32,base:u32)->f32 {
    var index=index_in;
    var fraction=1.0/f32(base);
    var result=0.0;
    while index>0u {result+=f32(index%base)*fraction;index/=base;fraction/=f32(base);}
    return result;
}
fn subpixel(index:u32)->vec2<f32> {
    if index==0u {return vec2<f32>(0.5);}
    return vec2<f32>(radical_inverse(index,2u),radical_inverse(index,3u));
}
fn fresnel(c: f32, eta_i: f32, eta_t: f32) -> f32 {
    if eta_i == eta_t { return 0.0; }
    let ratio = eta_i / eta_t;
    let st2 = ratio * ratio * max(0.0, 1.0 - c*c);
    if st2 >= 1.0 { return 1.0; }
    let ct = sqrt(1.0 - st2);
    let rs = (eta_i*c - eta_t*ct) / (eta_i*c + eta_t*ct);
    let rp = (eta_t*c - eta_i*ct) / (eta_t*c + eta_i*ct);
    return 0.5 * (rs*rs + rp*rp);
}
struct SurfaceHit {
    plane: vec4<f32>, // outward normal and positive ray distance, or negative distance for a miss
    index: u32,
};

fn hit_planes(origin: vec3<f32>, direction: vec3<f32>, inside: bool) -> SurfaceHit {
    var near = -1e20;
    var far = 1e20;
    var near_n = vec3<f32>(0.0);
    var far_n = vec3<f32>(0.0);
    var near_index = 0u;
    var far_index = 0u;
    let miss = SurfaceHit(vec4<f32>(0.0,0.0,0.0,-1.0), 0u);
    for(var i = 0u; i < p.size.w; i++) {
        let plane = planes[i];
        let denom = dot(plane.xyz, direction);
        let distance = plane.w - dot(plane.xyz, origin);
        if abs(denom) < 1e-8 {
            if distance < -1e-6 { return miss; }
        } else {
            let t = distance / denom;
            if denom < 0.0 && t > near { near = t; near_n = plane.xyz; near_index = i; }
            if denom > 0.0 && t < far { far = t; far_n = plane.xyz; far_index = i; }
        }
        if near > far { return miss; }
    }
    if far <= 0.0 { return miss; }
    if inside { return SurfaceHit(vec4<f32>(far_n, far), far_index); }
    if near <= 0.0 { return miss; }
    return SurfaceHit(vec4<f32>(near_n, near), near_index);
}
// BEGIN SURFACE HIT (replaced by the hardware ray tracing variant)
fn hit_surface(origin: vec3<f32>, direction: vec3<f32>, inside: bool) -> SurfaceHit {
    return hit_planes(origin,direction,inside);
}
// END SURFACE HIT
fn hit(origin: vec3<f32>, direction: vec3<f32>, inside: bool) -> vec4<f32> {
    return hit_surface(origin,direction,inside).plane;
}
fn lamp_map(d: vec3<f32>) -> vec3<f32> {
    let z=p.light.xyz;
    var x=cross(vec3<f32>(0.0,0.0,1.0),z);
    if length(x)<0.0001{x=vec3<f32>(1.0,0.0,0.0);}else{x=normalize(x);}
    let y=cross(z,x);
    if dot(d,z)<=0.0{return vec3<f32>(0.0);}
    let xy=clamp(vec2<f32>(dot(d,x)*0.5+0.5,0.5-dot(d,y)*0.5)*255.0,vec2<f32>(0.0),vec2<f32>(255.0));
    let lo=vec2<u32>(floor(xy));let hi=min(lo+vec2<u32>(1u),vec2<u32>(255u));let f=fract(xy);
    let a=mix(lighting_pixels[lo.y*256u+lo.x].xyz,lighting_pixels[lo.y*256u+hi.x].xyz,f.x);
    let b=mix(lighting_pixels[hi.y*256u+lo.x].xyz,lighting_pixels[hi.y*256u+hi.x].xyz,f.x);
    return mix(a,b,f.y)*p.radiance.xyz*p.radiance.w;
}
fn shadow_texel(base:u32,i:u32)->f32 {
    return planes[base+i/4u][i%4u];
}
// A jeweller's bench: a horizontal mat just below the stone, lit by the lamp
// (the light direction, with the lighting map giving its shape and the room)
// and shadowed softly by the stone. Rays leaving upwards see the lamp map.
fn bench(origin: vec3<f32>, d: vec3<f32>) -> vec3<f32> {
    let lamp=p.light.xyz;
    if d.z > -1e-5 {
        let room=p.radiance.xyz*p.radiance.w*0.03;
        if p.map_info.x>0u {return max(lamp_map(d),room);}
        return room;
    }
    let t=(p.stage_params.w-origin.z)/d.z;
    if t <= 0.0 {return vec3<f32>(0.0);}
    let position=origin+d*t;
    // The broad lamp's soft shadow, baked per shape on the CPU (64 directions
    // over the lamp disk). The stone is clear, so its shadow passes some light.
    var lit=p.stage.w;
    let rel=(position.xy-p.stage.xy)/p.stage.z;
    if abs(rel.x)<1.0 && abs(rel.y)<1.0 {
        let texel=clamp((rel*0.5+vec2<f32>(0.5))*256.0-vec2<f32>(0.5),vec2<f32>(0.0),vec2<f32>(255.0));
        let lo=vec2<u32>(floor(texel));let hi=min(lo+vec2<u32>(1u),vec2<u32>(255u));let f=fract(texel);
        let base=u32(p.stage_params.x);
        let a=mix(shadow_texel(base,lo.y*256u+lo.x),shadow_texel(base,lo.y*256u+hi.x),f.x);
        let b=mix(shadow_texel(base,hi.y*256u+lo.x),shadow_texel(base,hi.y*256u+hi.x),f.x);
        lit=mix(a,b,f.y);
    }
    // The lamp's pool of light fades away from the stone.
    let falloff=1.0/(1.0+0.035*dot(position.xy,position.xy));
    let irradiance=(0.22+0.5*p.radiance.w*lit*falloff)*p.radiance.xyz;
    return p.background.xyz*irradiance;
}
fn environment(origin: vec3<f32>, d: vec3<f32>) -> vec3<f32> {
    if p.stage_params.z>0.5 {return bench(origin,d);}
    // Fixed backplate, behind the stone, displaying a projected light footprint
    // on the stone's XY stage. All escaped rays sample the same backdrop.
    // No independent white hemisphere: all scene illumination comes from the
    // controlled source and its light-colored inspection backplate.
    var ambient = vec3<f32>(0.0);
    var backdrop = vec3<f32>(0.0);
    let facing=dot(d,p.eye.xyz);
    if facing < -1e-5 {
        let distance=(-4.0-dot(origin,p.eye.xyz))/facing;
        if distance > 0.0 {
            backdrop=p.background.xyz;
            let position=origin+d*distance;
            let uv=vec2<f32>(dot(position,p.right.xyz),-dot(position,p.up.xyz));
            let delta=uv-p.stage.xy;
            let radius2=max(0.0,p.stage.z*delta.x*delta.x+p.stage.w*delta.y*delta.y+p.stage_params.x*delta.x*delta.y);
            let pool=exp(-2.0*radius2);
            ambient=p.radiance.xyz*(p.stage_params.y*pool);
        }
    }
    if p.map_info.x>0u {
        let mean=vec3<f32>(f32(p.map_info.w&255u),f32((p.map_info.w>>8u)&255u),f32((p.map_info.w>>16u)&255u))/(255.0*0.2158605);
        ambient*=mean;
        let z=p.light.xyz;
        var x=cross(vec3<f32>(0.0,0.0,1.0),z);
        if length(x)<0.0001{x=vec3<f32>(1.0,0.0,0.0);}else{x=normalize(x);}
        let y=cross(z,x);
        if dot(d,z)<=0.0{return backdrop+ambient;}
        let xy=clamp(vec2<f32>(dot(d,x)*0.5+0.5,0.5-dot(d,y)*0.5)*255.0,vec2<f32>(0.0),vec2<f32>(255.0));
        let lo=vec2<u32>(floor(xy));let hi=min(lo+vec2<u32>(1u),vec2<u32>(255u));let f=fract(xy);
        let a=mix(lighting_pixels[lo.y*256u+lo.x].xyz,lighting_pixels[lo.y*256u+hi.x].xyz,f.x);
        let b=mix(lighting_pixels[hi.y*256u+lo.x].xyz,lighting_pixels[hi.y*256u+hi.x].xyz,f.x);
        return backdrop+ambient+mix(a,b,f.y)*p.radiance.xyz*p.radiance.w;
    }
    let lamp = select(0.0, p.radiance.w, dot(d, p.light.xyz) >= p.light.w);
    return backdrop + ambient + lamp * p.radiance.xyz;
}
// In one convex homogeneous stone, each interface has exactly one continuing
// internal ray. Sum every escaping Fresnel lobe rather than choosing one at random.
// Complete camera paths start/end in air, so eta-squared radiance factors cancel.
// Sample a bounded disk of slopes on an unpolished surface. Intersections
// and origin offsets always use the actual facet plane. A rejected slope
// falls back to the planar normal so rays cannot cross the wrong hemisphere.
// A frosted (pre-polish) facet scatters like ground glass: slopes up to about
// 37 degrees. A slope that would send light the wrong way is redrawn, up to
// four times, so wide scattering does not collapse back to the polished normal.
fn finish_normal(normal: vec3<f32>, direction: vec3<f32>, ratio: f32, sequence: u32) -> vec3<f32> {
    let helper = select(vec3<f32>(0.0,0.0,1.0), vec3<f32>(1.0,0.0,0.0), abs(normal.z)>0.9);
    let tangent = normalize(cross(helper, normal));
    let bitangent = cross(normal, tangent);
    for (var attempt = 0u; attempt < 4u; attempt++) {
        let s = sequence + attempt * 7919u;
        let radius = 0.75 * sqrt(radical_inverse(s,5u));
        let phi = 6.283185307 * radical_inverse(s,7u);
        let rough = normalize(normal + radius * (tangent*cos(phi) + bitangent*sin(phi)));
        if dot(direction,rough) >= 0.0 || dot(reflect(direction,rough),normal) <= 0.0 { continue; }
        let transmitted = refract(direction,rough,ratio);
        if dot(transmitted,transmitted) > 0.0 && dot(transmitted,normal) >= 0.0 { continue; }
        return rough;
    }
    return normal;
}
fn trace_at_index(origin_in:vec3<f32>,direction_in:vec3<f32>,ior:f32,first_hit:SurfaceHit,sample_index:u32)->vec4<f32> {
    var origin=origin_in;
    var direction=direction_in;
    var throughput=vec3<f32>(1.0);
    var radiance=vec3<f32>(0.0);
    var inside=false;
    for(var bounce=0u;bounce<u32(p.material.w);bounce++) {
        var surface=first_hit;
        if bounce>0u {surface=hit_surface(origin,direction,inside);}
        let h=surface.plane;
        if h.w<0.0 {
            if !inside {return vec4<f32>(radiance+throughput*environment(origin,direction),0.0);}
            return vec4<f32>(radiance,max(throughput.x,max(throughput.y,throughput.z)));
        }
        if inside {throughput*=exp(-p.absorption.xyz*(h.w*p.material.y));}
        let position=origin+h.w*direction;
        let geometric_normal=select(h.xyz,-h.xyz,inside);
        var normal=geometric_normal;
        let eta_i=select(1.0,ior,inside);
        let eta_t=select(ior,1.0,inside);
        if p.dispersion.z>0.0 && planes[p.size.w+surface.index/4u][surface.index%4u]>0.0 {
            normal=finish_normal(geometric_normal,direction,eta_i/eta_t,sample_index+1u+bounce*31u+surface.index*13u);
        }
        let c=clamp(-dot(direction,normal),0.0,1.0);
        let reflection=fresnel(c,eta_i,eta_t);
        if !inside {
            let reflected=reflect(direction,normal);
            radiance+=throughput*reflection*environment(position+geometric_normal*2e-6,reflected);
            throughput*=1.0-reflection;
            if reflection>=1.0 {return vec4<f32>(radiance,0.0);}
            direction=refract(direction,normal,eta_i/eta_t);
            origin=position-geometric_normal*2e-6;
            inside=true;
        }else{
            if reflection<1.0 {
                let transmitted=refract(direction,normal,eta_i/eta_t);
                radiance+=throughput*(1.0-reflection)*environment(position-geometric_normal*2e-6,transmitted);
            }
            throughput*=reflection;
            // Stop once the light still inside could change the pixel by less
            // than 1e-4 of the light it sees: far below one display level.
            // Such a path is resolved, not trapped, so it reports no residual.
            if max(throughput.x,max(throughput.y,throughput.z))<1e-4 {return vec4<f32>(radiance,0.0);}
            direction=reflect(direction,normal);
            origin=position+geometric_normal*2e-6;
        }
    }
    // Remaining throughput is an upper bound on unresolved per-channel weight.
    return vec4<f32>(radiance,max(throughput.x,max(throughput.y,throughput.z)));
}
fn trace(origin:vec3<f32>,direction:vec3<f32>,sample_index:u32)->vec4<f32> {
    return trace_bands(origin,direction,sample_index,1u,0u);
}
// Every `stride`-th wavelength band starting at `phase`, each weighted by
// `stride`. Bands are interleaved, so each subset still spans the spectrum.
fn trace_bands(origin:vec3<f32>,direction:vec3<f32>,sample_index:u32,stride:u32,phase:u32)->vec4<f32> {
    // Intersection and background are shared by every wavelength. A stationary
    // full-color band set is present from sample zero: no random wavelength noise.
    let first=hit_surface(origin,direction,false);
    if p.dispersion.x<=0.0 {return trace_at_index(origin,direction,p.material.x,first,sample_index);}
    if first.plane.w<0.0 {return vec4<f32>(environment(origin,direction),0.0);}
    var color=vec3<f32>(0.0);var residual=0.0;
    for(var s=phase;s<u32(p.dispersion.y);s+=stride) {
        let sample=trace_at_index(origin,direction,p.spectral[s].x,first,sample_index);
        color+=sample.xyz*p.spectral[s].yzw*f32(stride);residual=max(residual,sample.w);
    }
    return vec4<f32>(color,residual);
}
fn srgb(v: vec3<f32>) -> vec3<f32> {
    return select(12.92*v, 1.055*pow(v,vec3<f32>(1.0/2.4))-0.055, v > vec3<f32>(0.0031308));
}
@compute @workgroup_size(8,8)
fn main(@builtin(global_invocation_id) global: vec3<u32>) {
    // A dispatch may cover a band of rows, so long renders stay short per submission.
    let id=vec3<u32>(global.x,global.y+u32(p.background.w),global.z);
    if id.x >= p.size.x || id.y >= p.size.y { return; }
    let index = id.y*p.size.x + id.x;
    let count=u32(p.absorption.w);
    var sum=vec4<f32>(0.0);
    for(var sample_index=0u;sample_index<count;sample_index++) {
        let jitter=subpixel(p.size.z+sample_index);
        let uv = (vec2<f32>(id.xy)+jitter)/vec2<f32>(p.size.xy) - vec2<f32>(0.5);
        let origin = p.eye.xyz*p.eye.w + p.right.xyz*(uv.x*p.right.w) - p.up.xyz*(uv.y*p.up.w);
        // The first sample traces every wavelength, so a new pose shows full
        // colour at once. Later samples each trace about three interleaved
        // bands, cycling per pixel, which averages to every band.
        let index_all=p.size.z+sample_index;
        var stride=1u;
        if index_all>0u {stride=max(1u,u32(p.dispersion.y)/3u);}
        let phase=(index_all+id.x+2u*id.y)%stride;
        sum+=trace_bands(origin,-p.eye.xyz,index_all,stride,phase);
    }
    var mean=sum/f32(count);
    if p.size.z > 0u {
        mean=(accumulation[index]*f32(p.size.z)+sum)/f32(p.size.z+count);
    }
    accumulation[index] = mean;
    let exposed = max(vec3<f32>(0.0),mean.xyz*p.material.z);
    let mapped = exposed/(vec3<f32>(1.0)+exposed);
    textureStore(output_image,vec2<i32>(id.xy),vec4<f32>(srgb(mapped),1.0));
}
// Independent numerical probes used by the opt-in real-GPU verification test.
@compute @workgroup_size(1)
fn probes() {
    let d = refract(vec3<f32>(0.5,0.0,-sqrt(0.75)),vec3<f32>(0.0,0.0,1.0),1.0/1.5);
    accumulation[0] = vec4<f32>(fresnel(1.0,1.0,1.5),fresnel(cos(0.8),1.5,1.0),d.x,d.z);
    let outside = hit(vec3<f32>(0.0,0.0,4.0),vec3<f32>(0.0,0.0,-1.0),false);
    let inside = hit(vec3<f32>(0.0),vec3<f32>(1.0,0.0,0.0),true);
    accumulation[1] = vec4<f32>(outside.w,inside.w,exp(-log(2.0)/10.0*20.0),0.0);
    accumulation[2]=trace(vec3<f32>(0.0,0.0,4.0),vec3<f32>(0.0,0.0,-1.0),0u);
    accumulation[3]=vec4<f32>(environment(vec3<f32>(0.0,0.0,1.0),vec3<f32>(0.0,0.0,1.0)).x,environment(vec3<f32>(0.0,0.0,-1.0),vec3<f32>(0.0,0.0,-1.0)).x,fresnel(1.0,1.0,p.material.x),0.0);
}
