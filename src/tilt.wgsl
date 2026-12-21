// Appended to the production optical shader, reusing hit/Fresnel/Snell helpers.
// Analysis is achromatic unit illumination; it never uses studio radiance or fill.
struct Perf { metrics:vec4<f32>, rings:vec3<f32>, residual:f32, hit:f32, table:f32 };
fn perf_classify(d:vec3<f32>)->vec4<f32>{
 // Automated sparkle test rig: four stationary white disks, black elsewhere.
 // Separate from the existing unit-hemisphere diagnostics and studio renderer.
 if p.stage_params.y<0.0 {
  var light=0.0;
  let lamps=array<vec3<f32>,4>(normalize(vec3<f32>(0.45,0.15,1.0)),normalize(vec3<f32>(-0.35,0.55,1.0)),normalize(vec3<f32>(-0.6,-0.25,1.0)),normalize(vec3<f32>(0.25,-0.7,1.0)));
  for(var i=0u;i<4u;i++){light=max(light,smoothstep(0.9781476,0.9902681,dot(d,lamps[i])));}
  return vec4<f32>(light,0.0,0.0,0.0);
 }
 let h=clamp(dot(d,p.eye.xyz),-1.0,1.0);
 if h>0.0{return vec4<f32>(1.0,h,0.0,select(0.0,1.0,h>=p.stage_params.w));}
 return vec4<f32>(0.0,0.0,1.0,0.0);
}
fn perf_ring(d:vec3<f32>)->vec3<f32>{
 let h=dot(d,p.eye.xyz);if h<=0.0{return vec3<f32>(0.0);}
 let a=acos(clamp(h,0.0,1.0))*57.295779513;
 if a<15.0{return vec3<f32>(1.0,0.0,0.0);}if a<30.0{return vec3<f32>(0.0,1.0,1.0);}if a<50.0{return vec3<f32>(1.0,1.0,0.0);}return vec3<f32>(1.0,0.0,1.0);
}
fn perf_trace(origin_in:vec3<f32>,direction_in:vec3<f32>)->Perf{
 var result=Perf(vec4<f32>(0.0),vec3<f32>(0.0),0.0,0.0,0.0);
 var origin=origin_in;var direction=direction_in;var weight=1.0;var inside=false;
 for(var bounce=0u;bounce<u32(p.material.w);bounce++){
  let h=hit(origin,direction,inside);
  if h.w<0.0 {if result.hit>0.0{result.residual=weight;}return result;}
  let position=origin+direction*h.w;
  if bounce==0u {result.hit=1.0;result.table=select(0.0,1.0,h.z>0.999999 && abs(position.z-p.stage_params.z)<2e-5);}
  let normal=select(h.xyz,-h.xyz,inside);let eta_i=select(1.0,p.material.x,inside);let eta_t=select(p.material.x,1.0,inside);
  let r=fresnel(clamp(-dot(direction,normal),0.0,1.0),eta_i,eta_t);
  if !inside {
   let escaped=reflect(direction,normal);result.metrics+=weight*r*perf_classify(escaped);result.rings+=weight*r*perf_ring(escaped);weight*=1.0-r;
   if r>=1.0{return result;}direction=refract(direction,normal,eta_i/eta_t);origin=position-normal*2e-6;inside=true;
  }else{
   if r<1.0 {let escaped=refract(direction,normal,eta_i/eta_t);result.metrics+=weight*(1.0-r)*perf_classify(escaped);result.rings+=weight*(1.0-r)*perf_ring(escaped);}
   weight*=r;if weight==0.0{return result;}direction=reflect(direction,normal);origin=position+normal*2e-6;
  }
 }
 result.residual=weight;return result;
}
@compute @workgroup_size(8,8)
fn analyze(@builtin(global_invocation_id) id:vec3<u32>){
 if id.x>=p.size.x || id.y>=p.size.y{return;}
 let index=id.y*p.size.x+id.x;
 let uv=(vec2<f32>(id.xy)+vec2<f32>(0.5))/vec2<f32>(p.size.xy)-vec2<f32>(0.5);
 let origin=p.eye.xyz*p.eye.w+p.right.xyz*(uv.x*p.right.w)-p.up.xyz*(uv.y*p.up.w);
 let result=perf_trace(origin,-p.eye.xyz);
 accumulation[index*3u]=result.metrics;accumulation[index*3u+1u]=vec4<f32>(result.residual,result.hit,result.table,0.0);
 var color=vec3<f32>(result.metrics.x);
 let mode=p.size.z;
 if mode==1u{color=vec3<f32>(result.metrics.y);}if mode==2u{color=vec3<f32>(1.0,0.45,0.15)*result.metrics.z;}if mode==3u{color=vec3<f32>(1.0,0.2,0.8)*result.metrics.w;}if mode==4u{color=result.rings;}
 let encoded=vec4<f32>(srgb(clamp(color,vec3<f32>(0.0),vec3<f32>(1.0))),1.0);
 accumulation[index*3u+2u]=encoded;
 textureStore(output_image,vec2<i32>(id.xy),encoded);
}
@compute @workgroup_size(8,8)
fn diagnostic_preview(@builtin(global_invocation_id) global:vec3<u32>){
 let id=vec3<u32>(global.x,global.y+u32(p.background.w),global.z);
 if id.x>=p.size.x || id.y>=p.size.y{return;}
 let index=id.y*p.size.x+id.x;let count=u32(p.absorption.w);let mode=u32(p.stage_params.z);
 var sum=vec3<f32>(0.0);
 for(var s=0u;s<count;s++){
  let uv=(vec2<f32>(id.xy)+subpixel(p.size.z+s))/vec2<f32>(p.size.xy)-vec2<f32>(0.5);
  let origin=p.eye.xyz*p.eye.w+p.right.xyz*(uv.x*p.right.w)-p.up.xyz*(uv.y*p.up.w);
  let result=perf_trace(origin,-p.eye.xyz);
  var color=vec3<f32>(result.metrics.x);
  if mode==1u{color=vec3<f32>(result.metrics.y);}if mode==2u{color=vec3<f32>(1.0,0.45,0.15)*result.metrics.z;}if mode==3u{color=vec3<f32>(1.0,0.2,0.8)*result.metrics.w;}if mode==4u{color=result.rings;}sum+=color;
 }
 var mean=sum/f32(count);if p.size.z>0u{mean=(accumulation[index].xyz*f32(p.size.z)+sum)/f32(p.size.z+count);}accumulation[index]=vec4<f32>(mean,0.0);
 textureStore(output_image,vec2<i32>(id.xy),vec4<f32>(srgb(clamp(mean,vec3<f32>(0.0),vec3<f32>(1.0))),1.0));
}
