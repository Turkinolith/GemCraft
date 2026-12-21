// Polished homogeneous dielectric in air. RGB absorption is per millimeter.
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
    stage_params: vec4<f32>, // inverse covariance cross term, light power, reserved
};
@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var<storage, read> planes: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read_write> accumulation: array<vec4<f32>>;
@group(0) @binding(3) var output_image: texture_storage_2d<rgba8unorm, write>;

fn hash(v: u32) -> u32 {
    var x = v;
    x = (x ^ (x >> 16u)) * 0x7feb352du;
    x = (x ^ (x >> 15u)) * 0x846ca68bu;
    return x ^ (x >> 16u);
}
fn random(state: ptr<function, u32>) -> f32 {
    *state = hash(*state + 0x9e3779b9u);
    return f32(*state >> 8u) * (1.0 / 16777216.0);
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
// Returns outward normal and positive ray distance; negative distance is a miss.
fn hit(origin: vec3<f32>, direction: vec3<f32>, inside: bool) -> vec4<f32> {
    var near = -1e20;
    var far = 1e20;
    var near_n = vec3<f32>(0.0);
    var far_n = vec3<f32>(0.0);
    for(var i = 0u; i < p.size.w; i++) {
        let plane = planes[i];
        let denom = dot(plane.xyz, direction);
        let distance = plane.w - dot(plane.xyz, origin);
        if abs(denom) < 1e-8 {
            if distance < -1e-6 { return vec4<f32>(0.0,0.0,0.0,-1.0); }
        } else {
            let t = distance / denom;
            if denom < 0.0 && t > near { near = t; near_n = plane.xyz; }
            if denom > 0.0 && t < far { far = t; far_n = plane.xyz; }
        }
        if near > far { return vec4<f32>(0.0,0.0,0.0,-1.0); }
    }
    if far <= 0.0 { return vec4<f32>(0.0,0.0,0.0,-1.0); }
    if inside { return vec4<f32>(far_n, far); }
    if near <= 0.0 { return vec4<f32>(0.0,0.0,0.0,-1.0); }
    return vec4<f32>(near_n, near);
}
fn environment(origin: vec3<f32>, d: vec3<f32>) -> vec3<f32> {
    // Fixed backplate, behind the stone, displaying a projected light footprint
    // on the stone's XY stage. All escaped rays sample the same backdrop.
    var ambient = vec3<f32>(0.035 + 0.065 * (0.5 + 0.5*d.z));
    let facing=dot(d,p.eye.xyz);
    if facing < -1e-5 {
        let distance=(-4.0-dot(origin,p.eye.xyz))/facing;
        if distance > 0.0 {
            let position=origin+d*distance;
            let uv=vec2<f32>(dot(position,p.right.xyz),-dot(position,p.up.xyz));
            let delta=uv-p.stage.xy;
            let radius2=max(0.0,p.stage.z*delta.x*delta.x+p.stage.w*delta.y*delta.y+p.stage_params.x*delta.x*delta.y);
            let pool=exp(-2.0*radius2);
            ambient=vec3<f32>(0.000015)+p.radiance.xyz*(p.stage_params.y*pool);
        }
    }
    let lamp = select(0.0, p.radiance.w, dot(d, p.light.xyz) >= p.light.w);
    return ambient + lamp * p.radiance.xyz;
}
// RGB throughput; Fresnel probabilities cancel their sampled lobe weights.
// All camera paths start/end in air, so refractive eta^2 radiance factors cancel.
fn trace(origin_in: vec3<f32>, direction_in: vec3<f32>, state: ptr<function,u32>) -> vec4<f32> {
    var origin = origin_in;
    var direction = direction_in;
    var throughput = vec3<f32>(1.0);
    var inside = false;
    for(var bounce = 0u; bounce < u32(p.material.w); bounce++) {
        let h = hit(origin, direction, inside);
        if h.w < 0.0 { return vec4<f32>(throughput * environment(origin,direction),0.0); }
        if inside { throughput *= exp(-p.absorption.xyz * (h.w * p.material.y)); }
        let position = origin + h.w * direction;
        let normal = select(h.xyz, -h.xyz, inside);
        let eta_i = select(1.0, p.material.x, inside);
        let eta_t = select(p.material.x, 1.0, inside);
        let c = clamp(-dot(direction,normal),0.0,1.0);
        let reflectance = fresnel(c,eta_i,eta_t);
        if random(state) < reflectance {
            direction = reflect(direction,normal);
            origin = position + normal * 2e-6;
        } else {
            direction = refract(direction,normal,eta_i/eta_t);
            inside = !inside;
            origin = position - normal * 2e-6;
        }
        // Convexity guarantees that an outward ray cannot strike another facet.
        if !inside { return vec4<f32>(throughput * environment(origin,direction),0.0); }
    }
    // Unresolved paths contribute zero, never an invented light leak.
    return vec4<f32>(0.0,0.0,0.0,1.0);
}
fn srgb(v: vec3<f32>) -> vec3<f32> {
    return select(12.92*v, 1.055*pow(v,vec3<f32>(1.0/2.4))-0.055, v > vec3<f32>(0.0031308));
}
@compute @workgroup_size(8,8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= p.size.x || id.y >= p.size.y { return; }
    let index = id.y*p.size.x + id.x;
    let count=u32(p.absorption.w);
    var sum=vec4<f32>(0.0);
    for(var sample_index=0u;sample_index<count;sample_index++) {
        var state = hash(index ^ hash(p.size.z+sample_index+1u));
        let jitter = vec2<f32>(random(&state),random(&state));
        let uv = (vec2<f32>(id.xy)+jitter)/vec2<f32>(p.size.xy) - vec2<f32>(0.5);
        let origin = p.eye.xyz*p.eye.w + p.right.xyz*(uv.x*p.right.w) - p.up.xyz*(uv.y*p.up.w);
        sum+=trace(origin,-p.eye.xyz,&state);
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
}
