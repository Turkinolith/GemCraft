//! Real-adapter optimizer images and diagnostic/studio pipeline switching.
use eframe::{egui, egui_wgpu, wgpu};
use gemcraft::{
    optical_gpu::{GpuPreview, Tracer, scene_bytes},
    optics::OpticalSettings,
    optimizer::{self, Ratios},
    optimizer_gpu::ThumbnailRenderer,
    tilt::{self, DiagnosticMode, TiltAxis},
    tilt_gpu::block_on,
};
use std::{
    sync::{Arc, mpsc},
    time::Duration,
};

fn wait(device: &wgpu::Device) {
    device
        .poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: Some(Duration::from_secs(30)),
        })
        .unwrap();
}
fn pixels(tracer: &Tracer, buffer: &wgpu::Buffer, size: u64) -> Vec<f32> {
    let read = tracer.device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = tracer.device.create_command_encoder(&Default::default());
    encoder.copy_buffer_to_buffer(buffer, 0, &read, 0, size);
    tracer.queue.submit([encoder.finish()]);
    let (tx, rx) = mpsc::channel();
    read.slice(..).map_async(wgpu::MapMode::Read, move |r| {
        tx.send(r).unwrap();
    });
    wait(&tracer.device);
    rx.recv_timeout(Duration::from_secs(5)).unwrap().unwrap();
    let result = read
        .slice(..)
        .get_mapped_range()
        .unwrap()
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| f32::from_le_bytes(*b))
        .collect();
    read.unmap();
    result
}
#[test]
#[ignore = "Requires a real graphics adapter; run explicitly for release verification"]
fn gpu_optimizer_thumbnails_and_preview_modes_are_consistent() {
    let instance = wgpu::Instance::default();
    let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        force_fallback_adapter: false,
        compatible_surface: None,
        apply_limit_buckets: false,
    }))
    .unwrap();
    let info = adapter.get_info();
    let (device, queue) = block_on(adapter.request_device(&Default::default())).unwrap();
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let thumbnail = ThumbnailRenderer::new(device.clone(), queue.clone()).unwrap();
    let source = optimizer::demo();
    let mut images = vec![];
    for r in [
        Ratios {
            pavilion: 0.8,
            crown: 1.2,
        },
        Ratios {
            pavilion: 1.2,
            crown: 0.8,
        },
    ] {
        let doc = optimizer::candidate(&source, r).unwrap();
        let image = thumbnail
            .render(
                &doc.solid,
                tilt::camera(TiltAxis::X, 0, source.view_extent()),
                &OpticalSettings::default(),
                64,
            )
            .unwrap();
        assert_eq!(image.len(), 64 * 64 * 4);
        assert!(image.as_chunks::<4>().0.iter().any(|p| p[0] > 20));
        images.push(image);
    }
    assert_ne!(
        images[0], images[1],
        "Changing ratios must change the candidate image"
    );
    let green = thumbnail
        .render(
            &source.solid,
            tilt::camera(TiltAxis::X, 0, source.view_extent()),
            &OpticalSettings {
                light_color: [0., 1., 0.],
                stone_color_srgb: [255, 0, 0],
                ..Default::default()
            },
            64,
        )
        .unwrap();
    assert!(
        green
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| p[0] == 0 && p[2] == 0),
        "No neutral fill or white glare may reappear"
    );
    let diagnostic = Tracer::diagnostic(device.clone(), queue.clone());
    let cube = gemcraft::parametric::Document::default();
    let camera = tilt::camera(TiltAxis::X, 0, cube.view_extent());
    let settings = OpticalSettings {
        ior: 1.5,
        ..Default::default()
    };
    let target = diagnostic.target([32; 2]);
    let (planes, mut params) = scene_bytes(&cube.solid, camera, &settings, [32; 2]).unwrap();
    params[152..156].copy_from_slice(&0f32.to_le_bytes());
    params[156..160].copy_from_slice(&2f32.to_le_bytes());
    diagnostic.dispatch(&target, &planes, &params, 0);
    wait(&device);
    let values = pixels(&diagnostic, &target.accumulation, 32 * 32 * 16);
    let center = (16 * 32 + 16) * 4;
    let expected = (0.08 / 1.04) as f32;
    assert!((values[center] - expected).abs() < 2e-6);
    assert_eq!(values[center], values[center + 1]);
    assert_eq!(values[center + 1], values[center + 2]);
    // Progressive sample indices, including five, must not select the automatic
    // optimizer's private sparse-light rig.
    for sample in 1..=7 {
        diagnostic.dispatch(&target, &planes, &params, sample);
        wait(&device);
        let v = pixels(&diagnostic, &target.accumulation, 32 * 32 * 16);
        assert!(
            (v[center] - expected).abs() < 2e-6,
            "ISO changed at sample {sample}"
        );
    }
    let renderer =
        egui_wgpu::Renderer::new(&device, wgpu::TextureFormat::Bgra8Unorm, Default::default());
    let state = egui_wgpu::RenderState {
        adapter: adapter.clone(),
        available_adapters: vec![adapter],
        instance,
        device: device.clone(),
        queue,
        target_format: wgpu::TextureFormat::Bgra8Unorm,
        renderer: Arc::new(egui::mutex::RwLock::new(renderer)),
        surface_config: egui_wgpu::SurfaceConfig::LOW_LATENCY,
    };
    let mut preview = GpuPreview::new(state);
    let ctx = egui::Context::default();
    let paint = |preview: &mut GpuPreview| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(96., 96.),
                )),
                ..Default::default()
            },
            |ui| {
                preview
                    .paint(
                        ui,
                        ui.available_rect_before_wrap(),
                        &cube.solid,
                        camera,
                        &settings,
                    )
                    .unwrap();
            },
        );
        output.textures_delta.clear();
    };
    for mode in [
        None,
        Some(DiagnosticMode::Iso),
        Some(DiagnosticMode::AngleRings),
        None,
    ] {
        preview.diagnostic = mode;
        paint(&mut preview);
        wait(&device);
        paint(&mut preview);
        wait(&device);
        assert!(preview.displayed_samples() > 0);
    }
    assert_eq!(preview.resets, 4);
    assert!(block_on(scope.pop()).is_none());
    let dir = std::env::var("GEMCRAFT_VERIFY_DIR")
        .unwrap_or_else(|_| "output/verification/m4.6.1".into());
    let out = std::path::Path::new(&dir);
    std::fs::create_dir_all(out).unwrap();
    std::fs::write(out.join("optimizer-gpu-verification.json"),serde_json::to_vec_pretty(&serde_json::json!({"adapter":info.name,"backend":format!("{:?}",info.backend),"driver":info.driver_info,"thumbnail_bytes":images[0].len(),"ratios_change_image":true,"green_only_has_no_red_blue":true,"slab_iso":values[center],"expected_iso":expected,"mode_switch_resets":preview.resets,"retained_display":true})).unwrap()).unwrap();
}
