//! Small GPU-rendered optimizer thumbnails using the production optical model.
use crate::{
    geometry::Solid,
    optical_gpu::{OpticalCamera, SHADER, Tracer, scene_bytes},
    optics::OpticalSettings,
    tilt_gpu::block_on,
};
use eframe::wgpu;
use std::{sync::mpsc, time::Duration};
const THUMBNAIL: &str = r#"
@compute @workgroup_size(8,8)
fn thumbnail(@builtin(global_invocation_id) id:vec3<u32>){
 if id.x>=p.size.x || id.y>=p.size.y{return;}
 var color=vec3<f32>(0.0);
 for(var s=0u;s<4u;s++){
  let uv=(vec2<f32>(id.xy)+subpixel(s))/vec2<f32>(p.size.xy)-vec2<f32>(0.5);
  let origin=p.eye.xyz*p.eye.w+p.right.xyz*(uv.x*p.right.w)-p.up.xyz*(uv.y*p.up.w);
  color+=trace(origin,-p.eye.xyz,s).xyz;
 }
 let exposed=max(vec3<f32>(0.0),color*0.25*p.material.z);
 let encoded=vec4<f32>(srgb(exposed/(vec3<f32>(1.0)+exposed)),1.0);
 accumulation[id.y*p.size.x+id.x]=encoded;textureStore(output_image,vec2<i32>(id.xy),encoded);
}
"#;
pub struct ThumbnailRenderer {
    tracer: Tracer,
    pipeline: wgpu::ComputePipeline,
}
impl ThumbnailRenderer {
    pub fn new(device: wgpu::Device, queue: wgpu::Queue) -> Result<Self, String> {
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let tracer = Tracer::new(device, queue);
        let shader = tracer
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("Optimizer production-optics thumbnail"),
                source: wgpu::ShaderSource::Wgsl(format!("{SHADER}\n{THUMBNAIL}").into()),
            });
        let layout = tracer
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: None,
                bind_group_layouts: &[Some(&tracer.pipeline.get_bind_group_layout(0))],
                immediate_size: 0,
            });
        let pipeline = tracer
            .device
            .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: None,
                layout: Some(&layout),
                module: &shader,
                entry_point: Some("thumbnail"),
                compilation_options: Default::default(),
                cache: None,
            });
        if let Some(e) = block_on(scope.pop()) {
            return Err(e.to_string());
        }
        Ok(Self { tracer, pipeline })
    }
    pub fn render(
        &self,
        solid: &Solid,
        camera: OpticalCamera,
        settings: &OpticalSettings,
        size: u32,
    ) -> Result<Vec<u8>, String> {
        if !(32..=256).contains(&size) {
            return Err("Thumbnail size is out of bounds.".into());
        }
        let target = self.tracer.target([size; 2]);
        let (planes, params) = scene_bytes(solid, camera, settings, [size; 2])?;
        self.tracer.set_environment(settings);
        self.tracer
            .queue
            .write_buffer(&self.tracer.planes, 0, &planes);
        self.tracer
            .queue
            .write_buffer(&self.tracer.uniform, 0, &params);
        let bytes = u64::from(size) * u64::from(size) * 16;
        let read = self.tracer.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Optimizer thumbnail readback"),
            size: bytes,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self
            .tracer
            .device
            .create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &target.bind_group, &[]);
            pass.dispatch_workgroups(size.div_ceil(8), size.div_ceil(8), 1);
        }
        encoder.copy_buffer_to_buffer(&target.accumulation, 0, &read, 0, bytes);
        let index = self.tracer.queue.submit([encoder.finish()]);
        let (tx, rx) = mpsc::channel();
        read.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.tracer
            .device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(index),
                timeout: Some(Duration::from_secs(10)),
            })
            .map_err(|e| e.to_string())?;
        rx.recv_timeout(Duration::from_secs(10))
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
        let data = read
            .slice(..)
            .get_mapped_range()
            .map_err(|e| e.to_string())?;
        let mut image = Vec::with_capacity((size * size * 4) as usize);
        for b in data.as_chunks::<4>().0 {
            let v = f32::from_le_bytes(*b);
            if !v.is_finite() {
                return Err("Nonfinite optimizer thumbnail.".into());
            }
            image.push((v.clamp(0., 1.) * 255.).round() as u8);
        }
        drop(data);
        read.unmap();
        Ok(image)
    }
}
