//! Offscreen GPU diagnostics. Readback is for analysis/plots only; the normal
//! optical renderer continues to present GPU textures directly.
use crate::{
    optical_gpu::{SHADER, Tracer, scene_bytes},
    optics::OpticalSettings,
    parametric::Document,
    tilt::{self, DiagnosticMode, Performance, TiltAxis, TiltConfig, TiltFrame},
};
use eframe::wgpu;
use std::{
    future::Future,
    pin::pin,
    sync::{Arc, mpsc},
    task::{Context, Poll, Wake, Waker},
    time::Duration,
};

#[derive(Clone)]
pub struct AnalysisScene {
    pub doc: Document,
    pub ior: f32,
    pub max_bounces: u32,
    pub config: TiltConfig,
    pub mode: DiagnosticMode,
}
impl AnalysisScene {
    pub fn validate(&self) -> Result<(), String> {
        self.config.validate()?;
        if self.doc.invalid_count() > 0 {
            return Err("Repair invalid tiers before running analysis.".into());
        }
        OpticalSettings {
            ior: self.ior,
            max_bounces: self.max_bounces,
            ..Default::default()
        }
        .validate()?;
        self.doc.solid.validate_closed()
    }
}
pub fn block_on<T>(future: impl Future<Output = T>) -> T {
    struct ThreadWake(std::thread::Thread);
    impl Wake for ThreadWake {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = Waker::from(Arc::new(ThreadWake(std::thread::current())));
    let mut cx = Context::from_waker(&waker);
    let mut future = pin!(future);
    loop {
        match future.as_mut().poll(&mut cx) {
            Poll::Ready(v) => return v,
            Poll::Pending => std::thread::park_timeout(Duration::from_millis(5)),
        }
    }
}
pub struct Analyzer {
    tracer: Tracer,
    pipeline: wgpu::ComputePipeline,
}
/// Linear radiance and coverage for controlled motion comparisons, before display encoding.
pub struct AnalysisSample {
    pub frame: TiltFrame,
    pub radiance: Vec<f32>,
    pub mask: Vec<bool>,
}
impl Analyzer {
    pub fn new(device: wgpu::Device, queue: wgpu::Queue) -> Result<Self, String> {
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let tracer = Tracer::new(device, queue);
        let shader = tracer
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("Unit illumination diagnostics"),
                source: wgpu::ShaderSource::Wgsl(
                    format!("{SHADER}\n{}", include_str!("tilt.wgsl")).into(),
                ),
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
                label: Some("Tilt analysis"),
                layout: Some(&layout),
                module: &shader,
                entry_point: Some("analyze"),
                compilation_options: Default::default(),
                cache: None,
            });
        if let Some(e) = block_on(scope.pop()) {
            return Err(e.to_string());
        }
        Ok(Self { tracer, pipeline })
    }
    pub fn frame(
        &self,
        scene: &AnalysisScene,
        axis: TiltAxis,
        angle: i32,
    ) -> Result<TiltFrame, String> {
        scene.validate()?;
        if angle.unsigned_abs() > 90 {
            return Err("Tilt angle is outside ±90 degrees.".into());
        }
        self.sample(
            scene,
            tilt::camera(axis, angle, scene.doc.view_extent()),
            false,
            axis,
            angle,
        )
        .map(|s| s.frame)
    }
    /// Sparse lights are fixed in stone coordinates while the observer rocks.
    pub fn sample(
        &self,
        scene: &AnalysisScene,
        camera: crate::optical_gpu::OpticalCamera,
        sparse_lights: bool,
        axis: TiltAxis,
        angle: i32,
    ) -> Result<AnalysisSample, String> {
        scene.validate()?;
        let size = [scene.config.resolution; 2];
        let target = self.tracer.analysis_target(size);
        let settings = OpticalSettings {
            ior: scene.ior,
            max_bounces: scene.max_bounces,
            ..Default::default()
        };
        let (planes, mut params) = scene_bytes(&scene.doc.solid, camera, &settings, size)?;
        params[8..12].copy_from_slice(
            &if sparse_lights {
                5u32
            } else {
                scene.mode.code()
            }
            .to_le_bytes(),
        );
        if sparse_lights {
            // A private analysis sentinel; the progressive diagnostic renderer uses
            // size.z as its sample index and must never select the sparse rig.
            params[148..152].copy_from_slice(&(-1.0f32).to_le_bytes());
        }
        params[152..156].copy_from_slice(
            &(tilt::table_height(&scene.doc).unwrap_or(-1000.) as f32).to_le_bytes(),
        );
        params[156..160].copy_from_slice(
            &(if scene.config.head_shadow == 0.0 {
                2.0
            } else {
                scene.config.head_shadow.to_radians().cos()
            })
            .to_le_bytes(),
        );
        self.tracer
            .queue
            .write_buffer(&self.tracer.planes, 0, &planes);
        self.tracer
            .queue
            .write_buffer(&self.tracer.uniform, 0, &params);
        let bytes = u64::from(size[0]) * u64::from(size[1]) * 48;
        let readback = self.tracer.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Tilt diagnostic readback"),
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
            pass.dispatch_workgroups(size[0].div_ceil(8), size[1].div_ceil(8), 1);
        }
        encoder.copy_buffer_to_buffer(&target.accumulation, 0, &readback, 0, bytes);
        let index = self.tracer.queue.submit([encoder.finish()]);
        let (tx, rx) = mpsc::channel();
        readback.slice(..).map_async(wgpu::MapMode::Read, move |r| {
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
        let data = readback
            .slice(..)
            .get_mapped_range()
            .map_err(|e| e.to_string())?;
        let floats: Vec<f32> = data
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b))
            .collect();
        if floats.iter().any(|v| !v.is_finite()) {
            return Err("Nonfinite diagnostic result.".into());
        }
        let mut whole = Performance::default();
        let mut table = Performance::default();
        let mut radiance = Vec::with_capacity((size[0] * size[1]) as usize);
        let mut mask = Vec::with_capacity(radiance.capacity());
        let mut image = Vec::with_capacity((size[0] * size[1] * 4) as usize);
        for pixel in floats.as_chunks::<12>().0 {
            radiance.push(pixel[0]);
            mask.push(pixel[5] > 0.5);
            if pixel[5] > 0.5 {
                whole.pixels += 1;
                whole.unresolved += f64::from(pixel[4]);
                for (c, v) in pixel[..4].iter().enumerate() {
                    whole.values[c] += f64::from(*v);
                }
                if pixel[6] > 0.5 {
                    table.pixels += 1;
                    table.unresolved += f64::from(pixel[4]);
                    for (c, v) in pixel[..4].iter().enumerate() {
                        table.values[c] += f64::from(*v);
                    }
                }
            }
            for v in &pixel[8..12] {
                image.push((v.clamp(0., 1.) * 255.).round() as u8);
            }
        }
        drop(data);
        readback.unmap();
        if whole.pixels == 0 {
            return Err("No projected gem pixels at this sampling resolution.".into());
        }
        for s in [&mut whole, &mut table] {
            if s.pixels > 0 {
                for v in &mut s.values {
                    *v /= f64::from(s.pixels);
                }
                s.unresolved /= f64::from(s.pixels);
            }
        }
        Ok(AnalysisSample {
            radiance,
            mask,
            frame: TiltFrame {
                axis,
                angle,
                whole,
                table: (table.pixels > 0).then_some(table),
                size: size[0],
                image,
            },
        })
    }
}
