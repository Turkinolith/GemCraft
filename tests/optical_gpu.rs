//! Opt-in hardware test. Run with --ignored --nocapture on the target machine.
use eframe::{egui, egui_wgpu, wgpu};
use gemcraft::{
    geometry::{CutSpec, Side, Solid, Vec3},
    optical_gpu::{OpticalCamera, SHADER, Tracer, scene_bytes},
    optics::OpticalSettings,
};
use std::{
    future::Future,
    pin::pin,
    sync::{Arc, mpsc},
    task::{Context, Poll, Wake, Waker},
    time::{Duration, Instant},
};

fn block_on<T>(future: impl Future<Output = T>) -> T {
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
            Poll::Pending => std::thread::park_timeout(Duration::from_millis(10)),
        }
    }
}
fn wait(device: &wgpu::Device, index: Option<wgpu::SubmissionIndex>) {
    device
        .poll(wgpu::PollType::Wait {
            submission_index: index,
            timeout: Some(Duration::from_secs(30)),
        })
        .unwrap();
}
fn read_buffer(tracer: &Tracer, source: &wgpu::Buffer, size: u64) -> Vec<u8> {
    let buffer = tracer.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Optical verification readback"),
        size,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = tracer.device.create_command_encoder(&Default::default());
    encoder.copy_buffer_to_buffer(source, 0, &buffer, 0, size);
    let index = tracer.queue.submit([encoder.finish()]);
    let (tx, rx) = mpsc::channel();
    buffer.slice(..).map_async(wgpu::MapMode::Read, move |r| {
        tx.send(r).unwrap();
    });
    wait(&tracer.device, Some(index));
    rx.recv_timeout(Duration::from_secs(5)).unwrap().unwrap();
    let bytes = buffer.slice(..).get_mapped_range().unwrap().to_vec();
    buffer.unmap();
    bytes
}
fn as_floats(bytes: &[u8]) -> Vec<f32> {
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| f32::from_le_bytes(*b))
        .collect()
}
fn save_ppm(path: &std::path::Path, size: [u32; 2], pixels: &[f32]) {
    let mut ppm = format!("P6\n{} {}\n255\n", size[0], size[1]).into_bytes();
    for p in pixels.as_chunks::<4>().0 {
        for &v in &p[..3] {
            let linear = v / (1.0 + v);
            let s = if linear <= 0.0031308 {
                12.92 * linear
            } else {
                1.055 * linear.powf(1.0 / 2.4) - 0.055
            };
            ppm.push((s.clamp(0.0, 1.0) * 255.0).round() as u8);
        }
    }
    std::fs::write(path, ppm).unwrap();
}
fn interior_laplacian_rms(pixels: &[f32]) -> f64 {
    let luminance = |x: usize, y: usize| f64::from(pixels[(y * 64 + x) * 4]);
    let mut sum = 0.0;
    for y in 24..40 {
        for x in 24..40 {
            let lap = luminance(x, y)
                - 0.25
                    * (luminance(x - 1, y)
                        + luminance(x + 1, y)
                        + luminance(x, y - 1)
                        + luminance(x, y + 1));
            sum += lap * lap;
        }
    }
    (sum / 256.0).sqrt()
}
fn clear_round_stone() -> gemcraft::parametric::Document {
    let mut document = gemcraft::parametric::Document::default();
    for (side, angle, depth, index) in [
        (Side::Pavilion, 90.0, 0.9, 0),
        (Side::Pavilion, 42.0, 0.60, 0),
        (Side::Crown, 36.0, 0.72, 6),
        (Side::Crown, 0.0, 0.43, 0),
    ]
    .into_iter()
    {
        document
            .commit(CutSpec {
                side,
                angle,
                offset: depth,
                index,
                gear: 96,
                symmetry: 8,
            })
            .unwrap();
    }
    document.title = "Clear contrast fixture (synthetic)".into();
    document.solid.validate_closed().unwrap();
    document
}

#[test]
#[ignore = "Requires a real graphics adapter; run explicitly for release verification"]
fn actual_gpu_optical_model_render_reset_and_target_sizes() {
    let instance = wgpu::Instance::default();
    let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        force_fallback_adapter: false,
        compatible_surface: None,
        apply_limit_buckets: false,
    }))
    .expect("Real GPU adapter required");
    let info = adapter.get_info();
    let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("GemCraft optical verification"),
        ..Default::default()
    }))
    .unwrap();
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let tracer = Tracer::new(device, queue);
    let creation_error = block_on(scope.pop());
    assert!(creation_error.is_none(), "{creation_error:?}");
    let camera = OpticalCamera {
        right: Vec3::new(1.0, 0.0, 0.0),
        up: Vec3::new(0.0, 1.0, 0.0),
        eye: Vec3::new(0.0, 0.0, 1.0),
        extent: 1.0,
        zoom: 1.0,
    };
    let settings = OpticalSettings::default();
    let cube = Solid::cube();
    // A spot offset from the top facet's mirror direction lights the frosted
    // surface through its spread of normals. Check that the same finish on a
    // side outside this straight camera ray does not affect the center pixel.
    let frosting_settings = OpticalSettings {
        light_elevation: 63.0,
        light_azimuth: 0.0,
        ..settings.clone()
    };
    let size = [32, 32];
    let target = tracer.target(size);
    let render_finish = |axis: Vec3| {
        let mut solid = cube.clone();
        for face in &mut solid.faces {
            face.frosted = face.normal.dot(axis) > 0.99;
        }
        let (planes, params) = scene_bytes(&solid, camera, &frosting_settings, size).unwrap();
        for previous in [0, 32] {
            wait(
                &tracer.device,
                Some(tracer.dispatch_batch(&target, &planes, &params, previous, 32)),
            );
        }
        as_floats(&read_buffer(&tracer, &target.accumulation, 32 * 32 * 16))
    };
    let polished = render_finish(Vec3::new(0.0, 0.0, 0.0));
    let front = render_finish(Vec3::new(0.0, 0.0, 1.0));
    let side = render_finish(Vec3::new(1.0, 0.0, 0.0));
    let center = (16 * 32 + 16) * 4;
    assert!(
        front[center] > polished[center] + 0.001,
        "Frosted top must pick up the off-axis spot: {} vs {}",
        front[center],
        polished[center]
    );
    assert_eq!(polished[center], side[center]);
    assert_eq!(&polished[..4], &front[..4]);
    eprintln!(
        "Frosted GPU center radiance: polished {:.6}, frosted top {:.6}, frosted side {:.6}",
        polished[center], front[center], side[center]
    );
    // Exercise the same texture registration, GPU queue gate and scene-reset path
    // used by the native app, without claiming an OS-window or display benchmark.
    let renderer = egui_wgpu::Renderer::new(
        &tracer.device,
        wgpu::TextureFormat::Bgra8Unorm,
        Default::default(),
    );
    let state = egui_wgpu::RenderState {
        adapter: adapter.clone(),
        available_adapters: vec![adapter.clone()],
        instance: instance.clone(),
        device: tracer.device.clone(),
        queue: tracer.queue.clone(),
        target_format: wgpu::TextureFormat::Bgra8Unorm,
        renderer: Arc::new(egui::mutex::RwLock::new(renderer)),
        surface_config: egui_wgpu::SurfaceConfig::LOW_LATENCY,
    };
    let mut preview = gemcraft::optical_gpu::GpuPreview::new(state);
    preview.quality = gemcraft::optical_gpu::RenderQuality {
        resolution_scale: 1.0,
        samples_per_update: 1,
        ..Default::default()
    };
    let ctx = egui::Context::default();
    let paint = |preview: &mut gemcraft::optical_gpu::GpuPreview,
                 camera,
                 settings: &OpticalSettings,
                 size: [u32; 2]| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(size[0] as f32, size[1] as f32),
                )),
                ..Default::default()
            },
            |ui| {
                let rect = ui.available_rect_before_wrap();
                preview.paint(ui, rect, &cube, camera, settings).unwrap();
            },
        );
        output.textures_delta.clear();
        output
    };
    paint(&mut preview, camera, &settings, [320, 240]);
    wait(&tracer.device, None);
    let output = paint(&mut preview, camera, &settings, [320, 240]);
    assert!(output.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Mesh(m) if matches!(m.texture_id,egui::TextureId::User(_)))));
    assert_eq!(preview.displayed_samples(), 1);
    assert_eq!(preview.samples, 2);
    assert_eq!(preview.resets, 1);
    wait(&tracer.device, None);
    paint(
        &mut preview,
        OpticalCamera {
            zoom: 1.5,
            ..camera
        },
        &settings,
        [320, 240],
    );
    assert_eq!(preview.samples, 1);
    assert_eq!(preview.resets, 2);
    wait(&tracer.device, None);
    paint(
        &mut preview,
        OpticalCamera {
            zoom: 1.5,
            ..camera
        },
        &OpticalSettings {
            ior: 2.42,
            ..settings.clone()
        },
        [320, 240],
    );
    assert_eq!(preview.samples, 1);
    assert_eq!(preview.resets, 3);
    wait(&tracer.device, None);
    paint(&mut preview, camera, &settings, [640, 360]);
    assert_eq!(preview.size(), Some([640, 360]));
    assert_eq!(preview.samples, 1);
    assert_eq!(preview.resets, 4);
    wait(&tracer.device, None);
    preview.restart();
    paint(&mut preview, camera, &settings, [640, 360]);
    assert_eq!(preview.samples, 1);
    assert_eq!(preview.resets, 5);
    wait(&tracer.device, None);
    preview.quality.samples_per_update = 8;
    preview.quality.target_samples = 10;
    preview.restart();
    paint(&mut preview, camera, &settings, [640, 360]);
    assert_eq!(preview.samples, 1, "New poses always start with one AA ray");
    wait(&tracer.device, None);
    paint(&mut preview, camera, &settings, [640, 360]);
    assert_eq!(preview.samples, 9);
    wait(&tracer.device, None);
    paint(&mut preview, camera, &settings, [640, 360]);
    assert_eq!(
        preview.samples, 10,
        "Final batch must stop exactly at the target"
    );
    wait(&tracer.device, None);
    paint(&mut preview, camera, &settings, [640, 360]);
    assert_eq!(
        preview.samples, 10,
        "Completed previews must stop dispatching"
    );
    wait(&tracer.device, None);
    let mut latest_camera = camera;
    for frame in 0..40 {
        latest_camera.zoom = 1.0 + f64::from(frame) * 0.003;
        let output = paint(&mut preview, latest_camera, &settings, [640, 360]);
        assert!(output.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Mesh(m) if matches!(m.texture_id,egui::TextureId::User(_)))), "Movement frame {frame} blanked the completed image");
        assert!(!output.shapes.iter().any(|s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text().contains("Updating optical scene"))));
    }
    for _ in 0..4 {
        wait(&tracer.device, None);
        paint(&mut preview, latest_camera, &settings, [640, 360]);
    }
    assert!(
        !preview.refresh_pending,
        "Latest coalesced pose must reach the display"
    );
    let presentation = serde_json::json!({"continuous_movement_frames":40,"blank_movement_frames":0,"held_frames":preview.held_frames,"presentations":preview.presentations,"latest_pose_presented":!preview.refresh_pending});
    wait(&tracer.device, None);
    drop(preview);
    let size = [64, 64];
    let target = tracer.target(size);
    let (planes, params) = scene_bytes(&cube, camera, &settings, size).unwrap();
    wait(
        &tracer.device,
        Some(tracer.dispatch(&target, &planes, &params, 0)),
    );
    let shader = tracer
        .device
        .create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Numerical optical probes"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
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
            entry_point: Some("probes"),
            compilation_options: Default::default(),
            cache: None,
        });
    let mut encoder = tracer.device.create_command_encoder(&Default::default());
    {
        let mut pass = encoder.begin_compute_pass(&Default::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &target.bind_group, &[]);
        pass.dispatch_workgroups(1, 1, 1);
    }
    wait(
        &tracer.device,
        Some(tracer.queue.submit([encoder.finish()])),
    );
    let probes = as_floats(&read_buffer(&tracer, &target.accumulation, 64));
    for (actual, expected) in probes.iter().zip([
        0.04,
        1.0,
        1.0 / 3.0,
        -(8.0_f32 / 9.0).sqrt(),
        3.0,
        1.0,
        0.25,
        0.0,
    ]) {
        assert!((actual - expected).abs() < 2e-6, "{actual} != {expected}");
    }
    // Infinite geometric series for a clear parallel slab at normal incidence.
    // This checks absolute energy, independently of the implementation's loop.
    let r = ((settings.ior - 1.0) / (settings.ior + 1.0)).powi(2);
    let expected_slab = (2.0 * r * probes[12] + (1.0 - r) * probes[13]) / (1.0 + r);
    for &channel in &probes[8..11] {
        assert!(
            (channel - expected_slab).abs() < 2e-6,
            "Weighted slab: {channel} != {expected_slab}"
        );
    }
    assert!(probes[11] < 1e-10);
    let cpu_path = gemcraft::light_path::trace(
        &cube,
        gemcraft::light_path::RaySeed {
            origin: Vec3::new(0.0, 0.0, 4.0),
            direction: Vec3::new(0.0, 0.0, -1.0),
        },
        &settings,
    )
    .unwrap();
    let cpu_slab_radiance: f64 = cpu_path
        .interactions
        .iter()
        .map(|i| {
            i.escape_weight[0]
                * f64::from(if i.escape_direction.is_some_and(|d| d.z > 0.0) {
                    probes[12]
                } else {
                    probes[13]
                })
        })
        .sum();
    assert!(
        (cpu_slab_radiance - f64::from(probes[8])).abs() < 2e-6,
        "Diagnostic and GPU slab energy must agree"
    );
    wait(
        &tracer.device,
        Some(tracer.dispatch(&target, &planes, &params, 0)),
    );
    let first = read_buffer(&tracer, &target.accumulation, 64 * 64 * 16);
    wait(
        &tracer.device,
        Some(tracer.dispatch(&target, &planes, &params, 1)),
    );
    let second = read_buffer(&tracer, &target.accumulation, 64 * 64 * 16);
    assert_ne!(
        first, second,
        "Stationary samples must refine rather than repeat a fixed ray"
    );
    for sample in 2..16 {
        wait(
            &tracer.device,
            Some(tracer.dispatch(&target, &planes, &params, sample)),
        );
    }
    let serial = as_floats(&read_buffer(&tracer, &target.accumulation, 64 * 64 * 16));
    wait(
        &tracer.device,
        Some(tracer.dispatch_batch(&target, &planes, &params, 0, 16)),
    );
    let batch = as_floats(&read_buffer(&tracer, &target.accumulation, 64 * 64 * 16));
    assert!(
        serial.iter().zip(&batch).all(|(a, b)| (a - b).abs() < 2e-6),
        "Batched samples must preserve the same paths and physics"
    );
    wait(
        &tracer.device,
        Some(tracer.dispatch(&target, &planes, &params, 0)),
    );
    assert_eq!(
        first,
        read_buffer(&tracer, &target.accumulation, 64 * 64 * 16),
        "Reset must discard old accumulated light"
    );
    // Frozen production shader from M3.1.4, same convex cube/light/material and
    // one pixel ray. This is a numerical grain comparison, not an FPS benchmark.
    let baseline_shader = tracer
        .device
        .create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Frozen M3.1.4 stochastic baseline"),
            source: wgpu::ShaderSource::Wgsl(
                include_str!("fixtures/optics/stochastic_m3_1_4.wgsl").into(),
            ),
        });
    let baseline_pipeline =
        tracer
            .device
            .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("Stochastic grain reference"),
                layout: Some(&layout),
                module: &baseline_shader,
                entry_point: Some("main"),
                compilation_options: Default::default(),
                cache: None,
            });
    let mut encoder = tracer.device.create_command_encoder(&Default::default());
    {
        let mut pass = encoder.begin_compute_pass(&Default::default());
        pass.set_pipeline(&baseline_pipeline);
        pass.set_bind_group(0, &target.bind_group, &[]);
        pass.dispatch_workgroups(8, 8, 1);
    }
    wait(
        &tracer.device,
        Some(tracer.queue.submit([encoder.finish()])),
    );
    let baseline = as_floats(&read_buffer(&tracer, &target.accumulation, 64 * 64 * 16));
    let weighted_grain = interior_laplacian_rms(&as_floats(&first));
    let stochastic_grain = interior_laplacian_rms(&baseline);
    assert!(
        weighted_grain < stochastic_grain * 0.1,
        "Flat-facet grain: weighted {weighted_grain}, stochastic {stochastic_grain}"
    );
    let (_, absorbing) = scene_bytes(
        &cube,
        camera,
        &OpticalSettings {
            stone_color_srgb: [32, 255, 255],
            ..settings.clone()
        },
        size,
    )
    .unwrap();
    wait(
        &tracer.device,
        Some(tracer.dispatch(&target, &planes, &absorbing, 0)),
    );
    let red = as_floats(&read_buffer(&tracer, &target.accumulation, 64 * 64 * 16));
    let first_values = as_floats(&first);
    let red_sum: f32 = red.as_chunks::<4>().0.iter().map(|p| p[0]).sum();
    let original_sum: f32 = first_values.as_chunks::<4>().0.iter().map(|p| p[0]).sum();
    assert!(
        red_sum < original_sum * 0.8,
        "Absorption must reduce transmitted red"
    );
    for (a, b) in red
        .as_chunks::<4>()
        .0
        .iter()
        .zip(first_values.as_chunks::<4>().0.iter())
    {
        assert_eq!(a[1], b[1]);
        assert_eq!(a[2], b[2]);
    }

    let doc =
        gemcraft::persistence::decode(include_bytes!("../assets/examples/Meetpoint Demo.gemcraft"))
            .unwrap();
    let yaw = 0.35_f64;
    let elevation = 0.9_f64;
    let eye = Vec3::new(
        yaw.sin() * elevation.cos(),
        -yaw.cos() * elevation.cos(),
        elevation.sin(),
    );
    let right = Vec3::new(yaw.cos(), yaw.sin(), 0.0);
    let camera = OpticalCamera {
        right,
        up: eye.cross(right),
        eye,
        extent: doc.view_extent(),
        zoom: 1.0,
    };
    let mut benchmarks = vec![];
    let out_dir = std::env::var("GEMCRAFT_VERIFY_DIR")
        .unwrap_or_else(|_| "output/verification/m4.1.0".into());
    let out = std::path::Path::new(&out_dir);
    std::fs::create_dir_all(out).unwrap();
    let small = tracer.target([320, 240]);
    let (small_planes, small_params) =
        scene_bytes(&doc.solid, camera, &settings, [320, 240]).unwrap();
    let mut batching = vec![];
    for batch in [1_u32, 16] {
        let start = Instant::now();
        for sample in (0..64).step_by(batch as usize) {
            wait(
                &tracer.device,
                Some(tracer.dispatch_batch(&small, &small_planes, &small_params, sample, batch)),
            );
        }
        batching.push(serde_json::json!({"samples_per_dispatch":batch,"total_samples":64,"size":[320,240],"elapsed_ms":start.elapsed().as_secs_f64()*1000.0,"note":"Offscreen upload/dispatch/completion cost, without UI frame pacing."}));
    }
    // A same-IOR object must not acquire a fake silhouette from compositing.
    // Compare a transparent cube with an off-camera cube, using identical rays.
    let background_camera = OpticalCamera {
        right: Vec3::new(1.0, 0.0, 0.0),
        up: Vec3::new(0.0, 1.0, 0.0),
        eye: Vec3::new(0.0, 0.0, 1.0),
        extent: 1.0,
        zoom: 1.0,
    };
    let transparent = OpticalSettings {
        ior: 1.0,
        ..settings.clone()
    };
    let mut far_cube = Solid::cube();
    for face in &mut far_cube.faces {
        for vertex in &mut face.vertices {
            *vertex = *vertex + Vec3::new(20.0, 0.0, 0.0);
        }
    }
    let mut backgrounds = Vec::new();
    // Keep the same receiving stage while moving only the test object off-camera.
    let anchor = scene_bytes(&cube, background_camera, &transparent, [128, 128])
        .unwrap()
        .1[128..160]
        .to_vec();
    for solid in [&cube, &far_cube] {
        let target = tracer.target([128, 128]);
        let (planes, mut params) =
            scene_bytes(solid, background_camera, &transparent, [128, 128]).unwrap();
        params[128..160].copy_from_slice(&anchor);
        wait(
            &tracer.device,
            Some(tracer.dispatch_batch(&target, &planes, &params, 0, 16)),
        );
        backgrounds.push(as_floats(&read_buffer(
            &tracer,
            &target.accumulation,
            128 * 128 * 16,
        )));
    }
    let backdrop_max_error = backgrounds[0]
        .iter()
        .zip(&backgrounds[1])
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f32, f32::max);
    assert!(
        backdrop_max_error < 2e-5,
        "Same-IOR transmission must preserve the backdrop: {backdrop_max_error}"
    );
    let corner = backgrounds[1][(4 * 128 + 4) * 4];
    let pool = backgrounds[1]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| p[0])
        .fold(0.0_f32, f32::max);
    assert!(
        corner < 0.0001 && pool > 0.05,
        "Dark edges and a visible neutral pool are required: {corner}, {pool}"
    );
    let footprint = |optical: &OpticalSettings, view: OpticalCamera| {
        let target = tracer.target([128, 128]);
        let (planes, mut params) = scene_bytes(&far_cube, view, optical, [128, 128]).unwrap();
        let stage = scene_bytes(&cube, view, optical, [128, 128]).unwrap().1[128..160].to_vec();
        params[128..160].copy_from_slice(&stage);
        wait(
            &tracer.device,
            Some(tracer.dispatch_batch(&target, &planes, &params, 0, 16)),
        );
        as_floats(&read_buffer(&tracer, &target.accumulation, 128 * 128 * 16))
    };
    let peak = |pixels: &[f32]| {
        let (index, p) = pixels
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
            .max_by(|a, b| a.1[0].total_cmp(&b.1[0]))
            .unwrap();
        [index as f32 % 128.0, (index / 128) as f32, p[0]]
    };
    let dark = footprint(
        &OpticalSettings {
            light_intensity: 0.0,
            ..transparent.clone()
        },
        background_camera,
    );
    assert!(dark.as_chunks::<4>().0.iter().all(|p| p[0].abs() < 1e-7));
    let bright = footprint(
        &OpticalSettings {
            light_intensity: 16.0,
            ..transparent.clone()
        },
        background_camera,
    );
    let power_error = bright
        .as_chunks::<4>()
        .0
        .iter()
        .zip(backgrounds[1].as_chunks::<4>().0)
        .map(|(a, b)| (a[0] - 2.0 * b[0]).abs())
        .fold(0.0_f32, f32::max);
    assert!(
        power_error < 2e-6,
        "Pool radiance must track light intensity"
    );
    let east = OpticalSettings {
        light_azimuth: 90.0,
        ..transparent.clone()
    };
    let west = OpticalSettings {
        light_azimuth: -90.0,
        ..transparent.clone()
    };
    let east_peak = peak(&footprint(&east, background_camera));
    let west_peak = peak(&footprint(&west, background_camera));
    assert!(
        east_peak[0] < 64.0 && west_peak[0] > 64.0,
        "The footprint must move opposite the incoming beam: {east_peak:?}, {west_peak:?}"
    );
    let high_peak = peak(&footprint(
        &OpticalSettings {
            light_elevation: 75.0,
            ..east.clone()
        },
        background_camera,
    ));
    assert!(
        high_peak[0] > east_peak[0],
        "Higher elevation should bring the footprint toward the stone"
    );
    let turned = OpticalCamera {
        right: Vec3::new(0.0, 1.0, 0.0),
        up: Vec3::new(-1.0, 0.0, 0.0),
        ..background_camera
    };
    let turned_peak = peak(&footprint(&east, turned));
    assert!(
        (turned_peak[0] - 63.5).abs() < 2.0 && turned_peak[1] < 64.0,
        "The stage must turn with the viewing frame: {turned_peak:?}"
    );
    let front = OpticalCamera {
        right: Vec3::new(1.0, 0.0, 0.0),
        up: Vec3::new(0.0, 0.0, 1.0),
        eye: Vec3::new(0.0, -1.0, 0.0),
        ..background_camera
    };
    assert!(footprint(&east, front).iter().all(|v| v.is_finite()));
    let tinted = footprint(
        &OpticalSettings {
            light_color: [1.0, 0.25, 0.0625],
            ..transparent.clone()
        },
        background_camera,
    );
    assert!(
        tinted
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| { (p[1] - 0.25 * p[0]).abs() < 2e-6 && (p[2] - 0.0625 * p[0]).abs() < 2e-6 })
    );
    assert!(
        backgrounds[1]
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| (p[0] - p[1]).abs() < 1e-7 && (p[1] - p[2]).abs() < 1e-7)
    );
    let round_document = clear_round_stone();
    std::fs::write(
        out.join("clear-round.gemcraft"),
        gemcraft::persistence::encode(&round_document).unwrap(),
    )
    .unwrap();
    let round = &round_document.solid;
    let round_camera = OpticalCamera {
        extent: 1.0,
        zoom: 1.0,
        ..camera
    };
    let round_size = [960, 640];
    let round_target = tracer.target(round_size);
    let (round_planes, round_params) =
        scene_bytes(round, round_camera, &settings, round_size).unwrap();
    for sample in (0..16).step_by(16) {
        wait(
            &tracer.device,
            Some(tracer.dispatch_batch(&round_target, &round_planes, &round_params, sample, 16)),
        );
    }
    let round_pixels = as_floats(&read_buffer(
        &tracer,
        &round_target.accumulation,
        960 * 640 * 16,
    ));
    save_ppm(
        &out.join("clear-round-preview.ppm"),
        round_size,
        &round_pixels,
    );
    // Glare investigation: freeze the backplate while removing only the finite
    // studio lamp. This distinguishes a reflected source from an added veil.
    let top_camera = OpticalCamera {
        right: Vec3::new(1.0, 0.0, 0.0),
        up: Vec3::new(0.0, 1.0, 0.0),
        eye: Vec3::new(0.0, 0.0, 1.0),
        extent: 1.0,
        zoom: 1.0,
    };
    let mut controlled_light_checks = vec![];
    for ior in [1.5, 2.42] {
        for (name, elevation, intensity) in [
            ("away", 5.0, 8.0),
            ("aligned", 90.0, 8.0),
            ("off", 90.0, 0.0),
        ] {
            let settings = OpticalSettings {
                ior,
                stone_color_srgb: [255, 0, 0],
                light_azimuth: 85.0,
                light_elevation: elevation,
                light_color: [0.0, 1.0, 0.0],
                light_intensity: intensity,
                ..Default::default()
            };
            let target = tracer.target([64, 64]);
            let (planes, params) = scene_bytes(&cube, top_camera, &settings, [64, 64]).unwrap();
            wait(
                &tracer.device,
                Some(tracer.dispatch(&target, &planes, &params, 0)),
            );
            let pixels = as_floats(&read_buffer(&tracer, &target.accumulation, 64 * 64 * 16));
            let max_neutral_leak = pixels
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| p[0].max(p[2]))
                .fold(0.0_f32, f32::max);
            assert!(
                max_neutral_leak < 1e-7,
                "Uncontrolled white light in {name}: {max_neutral_leak}"
            );
            let center = &pixels[(32 * 64 + 32) * 4..(32 * 64 + 32) * 4 + 3];
            if name == "aligned" {
                assert!(
                    center[1] > 0.2,
                    "Keep real green surface reflections on a red stone"
                );
            }
            if name == "off" {
                assert!(
                    pixels
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .all(|p| p[..3].iter().all(|v| *v < 1e-7))
                );
            }
            controlled_light_checks.push(serde_json::json!({"ior":ior,"case":name,"maximum_red_blue_radiance":max_neutral_leak,"center_rgb":center}));
        }
    }
    let light = settings.light_direction();
    let eye = Vec3::new(-light.x, -light.y, light.z);
    let right = Vec3::new(-eye.y, eye.x, 0.0).normalized();
    let aligned_camera = OpticalCamera {
        right,
        up: eye.cross(right),
        eye,
        ..top_camera
    };
    let mut glare = vec![];
    for (name, camera, lamp) in [
        ("faceup-studio", top_camera, true),
        ("faceup-no-lamp", top_camera, false),
        ("reflection-aligned-studio", aligned_camera, true),
        ("reflection-aligned-no-lamp", aligned_camera, false),
    ] {
        let size = [640, 480];
        let target = tracer.target(size);
        let (planes, mut params) = scene_bytes(round, camera, &settings, size).unwrap();
        if !lamp {
            params[124..128].copy_from_slice(&0.0_f32.to_le_bytes());
        }
        wait(
            &tracer.device,
            Some(tracer.dispatch_batch(&target, &planes, &params, 0, 16)),
        );
        let pixels = as_floats(&read_buffer(&tracer, &target.accumulation, 640 * 480 * 16));
        save_ppm(&out.join(format!("{name}.ppm")), size, &pixels);
        let bright = pixels
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[0] > 0.5)
            .count();
        glare.push(serde_json::json!({"case":name,"lamp_enabled":lamp,"linear_red_above_half_pixels":bright,"size":size,"aa_samples":16}));
    }
    for (benchmark_solid, size, samples) in [
        (&doc.solid, [1280, 720], 16),
        (&doc.solid, [5120, 1440], 8),
        (round, [1280, 720], 16),
        (round, [5120, 1440], 8),
    ] {
        let target = tracer.target(size);
        let (planes, params) = scene_bytes(benchmark_solid, camera, &settings, size).unwrap();
        wait(
            &tracer.device,
            Some(tracer.dispatch(&target, &planes, &params, 0)),
        );
        let mut times = vec![];
        for sample in 1..=samples {
            let start = Instant::now();
            wait(
                &tracer.device,
                Some(tracer.dispatch(&target, &planes, &params, sample)),
            );
            times.push(start.elapsed().as_secs_f64() * 1000.0);
        }
        let pixels = as_floats(&read_buffer(
            &tracer,
            &target.accumulation,
            size[0] as u64 * size[1] as u64 * 16,
        ));
        assert!(pixels.iter().all(|x| x.is_finite() && *x >= 0.0));
        let unresolved: f64 = pixels
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| p[3] as f64)
            .sum::<f64>()
            / (size[0] * size[1]) as f64;
        benchmarks.push(serde_json::json!({"internal_size":size,"aa_samples":samples+1,"max_interfaces":settings.max_bounces,"faces":benchmark_solid.faces.len(),"submission_to_completion_ms":times,"mean_unresolved_weight_bound":unresolved,"note":"Offscreen trace/upload/submit/wait latency; excludes UI and display. Not an interactive FPS result."}));
        if size[0] == 1280 && benchmark_solid.faces.len() == 14 {
            let mut ppm = format!("P6\n{} {}\n255\n", size[0], size[1]).into_bytes();
            for pixel in pixels.as_chunks::<4>().0.iter() {
                for &value in &pixel[..3] {
                    let v = value / (1.0 + value);
                    let s = if v <= 0.0031308 {
                        12.92 * v
                    } else {
                        1.055 * v.powf(1.0 / 2.4) - 0.055
                    };
                    ppm.push((s.clamp(0.0, 1.0) * 255.0).round() as u8);
                }
            }
            std::fs::write(out.join("optical-preview.ppm"), ppm).unwrap();
        }
    }
    let report = serde_json::json!({"adapter":info.name,"backend":format!("{:?}",info.backend),"driver":info.driver,"driver_info":info.driver_info,"numerical_probes":probes,"weighted_slab_expected":expected_slab,"diagnostic_cpu_slab_radiance":cpu_slab_radiance,"glare_isolation":glare,"controlled_light_checks":controlled_light_checks,"flat_facet_grain":{"weighted_laplacian_rms":weighted_grain,"stochastic_m3_1_4_laplacian_rms":stochastic_grain,"single_ray_both":true,"region":"16x16 interior of clear normal-incidence cube facet"},"presentation":presentation,"benchmarks":benchmarks,"batching":batching,"batch_equivalence_max_error":serial.iter().zip(&batch).map(|(a,b)|(a-b).abs()).fold(0.0_f32,f32::max),"backdrop":{"same_ior_transmission_max_error":backdrop_max_error,"corner_linear_radiance":corner,"pool_linear_radiance":pool,"intensity_scaling_max_error":power_error,"east_light_peak_xy_radiance":east_peak,"west_light_peak_xy_radiance":west_peak,"high_elevation_peak_xy_radiance":high_peak,"rotated_view_peak_xy_radiance":turned_peak,"edge_on_view_finite":true,"light_color_scaling_verified":true,"clear_round_faces":round.faces.len(),"clear_round_size":round_size,"clear_round_samples":16},"native_interactive_fps_verified":false});
    std::fs::write(
        out.join("gpu-verification.json"),
        serde_json::to_string_pretty(&report).unwrap(),
    )
    .unwrap();
    println!("{report}");
}

#[test]
#[ignore = "Requires a real graphics adapter with hardware ray tracing; run explicitly for release verification"]
fn hardware_ray_tracing_matches_the_per_facet_intersection() {
    let instance = wgpu::Instance::default();
    let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        force_fallback_adapter: false,
        compatible_surface: None,
        apply_limit_buckets: false,
    }))
    .expect("Real GPU adapter required");
    let (device, queue) = block_on(adapter.request_device(
        &gemcraft::gpu_select::device_descriptor(&adapter, "GemCraft ray tracing verification"),
    ))
    .unwrap();
    let tracer = Tracer::new(device, queue);
    if tracer.acceleration() != "hardware ray tracing" {
        eprintln!("Adapter has no hardware ray tracing; nothing to compare.");
        return;
    }
    let doc = clear_round_stone();
    assert!(doc.solid.faces.len() >= gemcraft::optical_gpu::RAY_TRACING_MIN_FACES);
    let yaw: f64 = 0.35;
    let el: f64 = 1.0;
    let right = Vec3::new(yaw.cos(), yaw.sin(), 0.0);
    let eye = Vec3::new(yaw.sin() * el.cos(), -yaw.cos() * el.cos(), el.sin());
    let camera = OpticalCamera {
        right,
        up: eye.cross(right),
        eye,
        extent: doc.view_extent(),
        zoom: 1.4,
    };
    let settings = OpticalSettings {
        ior: 2.42,
        dispersion_bg: 0.044,
        dispersion_enabled: true,
        spectral_bands: 6,
        max_bounces: 128,
        ..OpticalSettings::default()
    };
    let size = [192, 144];
    let (planes, params) = scene_bytes(&doc.solid, camera, &settings, size).unwrap();
    let render = |ray_traced: bool| {
        // Until geometry is prepared the tracer uses the per-facet loop.
        if ray_traced {
            tracer.set_geometry(&doc.solid, doc.view_extent());
        }
        let target = tracer.target(size);
        wait(
            &tracer.device,
            Some(tracer.dispatch_batch(&target, &planes, &params, 0, 1)),
        );
        as_floats(&read_buffer(
            &tracer,
            &target.accumulation,
            u64::from(size[0] * size[1]) * 16,
        ))
    };
    let planes_image = render(false);
    let ray_image = render(true);
    let mut differing = 0;
    let mut total = 0.0;
    for (a, b) in planes_image.chunks(4).zip(ray_image.chunks(4)) {
        let difference = (0..3).map(|c| (a[c] - b[c]).abs()).fold(0.0, f32::max);
        total += f64::from(difference);
        if difference > 0.02 {
            differing += 1;
        }
    }
    let pixels = (size[0] * size[1]) as f64;
    eprintln!(
        "Ray traced vs per-facet: mean difference {:.2e}, {differing} pixels over 0.02",
        total / pixels
    );
    // Identical except where a ray grazes a facet edge.
    assert!(total / pixels < 1e-3);
    assert!((differing as f64) < pixels * 0.002);
}

#[test]
#[ignore = "Requires real graphics adapters; run explicitly for release verification"]
fn gpu_choice_follows_the_system_default_unless_a_gpu_is_named() {
    let instance = wgpu::Instance::default();
    let adapters = block_on(instance.enumerate_adapters(wgpu::Backends::all()));
    let names = gemcraft::gpu_select::names(&adapters);
    let default = gemcraft::gpu_select::system_default(&adapters).expect("an adapter");
    assert_eq!(names.first(), Some(&default));
    let chosen = gemcraft::gpu_select::choose(&adapters, "", |_| true).unwrap();
    assert_eq!(chosen.get_info().name, default);
    for name in &names {
        let chosen = gemcraft::gpu_select::choose(&adapters, name, |_| true).unwrap();
        let info = chosen.get_info();
        eprintln!(
            "{name}: {:?} · {:?}",
            info.backend,
            chosen.features() & gemcraft::gpu_select::OPTIONAL_FEATURES
        );
        assert_eq!(&info.name, name);
        // Vulkan is preferred whenever it exposes the GPU.
        let has_vulkan = adapters
            .iter()
            .any(|a| a.get_info().name == *name && a.get_info().backend == wgpu::Backend::Vulkan);
        assert_eq!(info.backend == wgpu::Backend::Vulkan, has_vulkan);
    }
    // A GPU that is no longer installed falls back to the system default.
    let missing = gemcraft::gpu_select::choose(&adapters, "Removed GPU", |_| true).unwrap();
    assert_eq!(missing.get_info().name, default);
}
