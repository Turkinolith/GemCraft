//! Production dispersion readback, independent CPU ray paths and bounded benchmarks.
//! No native window or desktop input.
use eframe::wgpu;
use gemcraft::{
    dispersion,
    geometry::{Plane, Solid, Vec3},
    light_path::{RaySeed, trace},
    optical_gpu::{OpticalCamera, Tracer, scene_bytes},
    optics::OpticalSettings,
    optimizer,
    tilt::{self, TiltAxis},
    tilt_gpu::block_on,
};
use std::{
    sync::mpsc,
    time::{Duration, Instant},
};
fn wait(t: &Tracer, index: wgpu::SubmissionIndex) {
    t.device
        .poll(wgpu::PollType::Wait {
            submission_index: Some(index),
            timeout: Some(Duration::from_secs(60)),
        })
        .unwrap();
}
fn read(t: &Tracer, target: &gemcraft::optical_gpu::Target) -> Vec<f32> {
    let bytes = u64::from(target.size[0]) * u64::from(target.size[1]) * 16;
    let buffer = t.device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: bytes,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = t.device.create_command_encoder(&Default::default());
    encoder.copy_buffer_to_buffer(&target.accumulation, 0, &buffer, 0, bytes);
    let i = t.queue.submit([encoder.finish()]);
    let (tx, rx) = mpsc::channel();
    buffer.slice(..).map_async(wgpu::MapMode::Read, move |r| {
        tx.send(r).unwrap();
    });
    wait(t, i);
    rx.recv_timeout(Duration::from_secs(10)).unwrap().unwrap();
    let data = buffer
        .slice(..)
        .get_mapped_range()
        .unwrap()
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| f32::from_le_bytes(*b))
        .collect();
    buffer.unmap();
    data
}
fn encode(data: &[f32]) -> Vec<u8> {
    data.as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| {
            [p[0], p[1], p[2]].map(|v| {
                let v = v.max(0.) / (1. + v.max(0.));
                let s = if v <= 0.0031308 {
                    12.92 * v
                } else {
                    1.055 * v.powf(1. / 2.4) - 0.055
                };
                (s * 255.).round().clamp(0., 255.) as u8
            })
        })
        .collect()
}
#[test]
#[ignore = "Requires a real GPU; no desktop interaction"]
fn dispersion_matches_prism_reference_has_repeatable_fire_and_retains_scalar_path() {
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
    let t = Tracer::new(device, queue);
    let out = std::path::Path::new("output/verification/m4.8.0");
    std::fs::create_dir_all(out).unwrap();
    let prism = Solid::cube()
        .clipped(Plane {
            normal: Vec3::new(0.3, 0., 1.).normalized(),
            offset: 0.5,
            tier: 1,
        })
        .unwrap();
    let camera = OpticalCamera {
        right: Vec3::new(1., 0., 0.),
        up: Vec3::new(0., 1., 0.),
        eye: Vec3::new(0., 0., 1.),
        extent: 1.,
        zoom: 1.,
    };
    let settings = OpticalSettings {
        ior: 2.42,
        dispersion_bg: 0.044,
        spectral_bands: 24,
        background_color_srgb: [255; 3],
        light_intensity: 0.,
        max_bounces: 128,
        ..Default::default()
    };
    let (planes, params) = scene_bytes(&prism, camera, &settings, [1; 2]).unwrap();
    let target = t.target([1; 2]);
    wait(&t, t.dispatch(&target, &planes, &params, 0));
    let actual = read(&t, &target);
    let mut expected = [0f64; 3];
    for band in dispersion::bands(24) {
        let n =
            dispersion::index(2.42, f64::from(settings.dispersion_bg), f64::from(band[0])) as f32;
        let path = trace(
            &prism,
            RaySeed {
                origin: Vec3::new(0., 0., 8.),
                direction: Vec3::new(0., 0., -1.),
            },
            &OpticalSettings {
                ior: n,
                max_bounces: 128,
                ..Default::default()
            },
        )
        .unwrap();
        for i in path.interactions {
            if i.escape_direction.is_some_and(|d| d.z < 0.) {
                for c in 0..3 {
                    expected[c] += i.escape_weight[c] * f64::from(band[c + 1]);
                }
            }
        }
    }
    for c in 0..3 {
        assert!(
            (f64::from(actual[c]) - expected[c]).abs() < 3e-5,
            "channel {c}: {} vs {}",
            actual[c],
            expected[c]
        );
    }
    assert!(
        actual[0] > actual[2] + 1e-4,
        "Blue RI must cause different Fresnel transmission"
    );
    let doc = optimizer::demo();
    let camera = tilt::camera(TiltAxis::X, 8, doc.view_extent());
    let mut settings = OpticalSettings {
        ior: 2.42,
        dispersion_bg: 0.044,
        spectral_bands: 24,
        background_color_srgb: [64; 3],
        light_intensity: 30.,
        environment: Some(dispersion::inspection_light()),
        ..Default::default()
    };
    t.set_environment(&settings);
    let size = [320; 2];
    let target = t.target(size);
    let (planes, on) = scene_bytes(&doc.solid, camera, &settings, size).unwrap();
    wait(&t, t.dispatch(&target, &planes, &on, 0));
    let single = read(&t, &target);
    wait(&t, t.dispatch(&target, &planes, &on, 0));
    assert_eq!(
        single,
        read(&t, &target),
        "Fixed wavelength set must repeat exactly"
    );
    for i in 1..8 {
        wait(&t, t.dispatch(&target, &planes, &on, i));
    }
    let serial = read(&t, &target);
    wait(&t, t.dispatch_batch(&target, &planes, &on, 0, 8));
    let dispersed = read(&t, &target);
    let batch_error = serial
        .iter()
        .zip(&dispersed)
        .map(|(a, b)| (a - b).abs())
        .fold(0f32, f32::max);
    assert!(batch_error < 2e-5);
    settings.dispersion_enabled = false;
    let (_, off) = scene_bytes(&doc.solid, camera, &settings, size).unwrap();
    wait(&t, t.dispatch_batch(&target, &planes, &off, 0, 8));
    let scalar = read(&t, &target);
    settings.dispersion_bg = 0.;
    settings.dispersion_enabled = true;
    let (_, zero) = scene_bytes(&doc.solid, camera, &settings, size).unwrap();
    wait(&t, t.dispatch_batch(&target, &planes, &zero, 0, 8));
    assert_eq!(
        scalar,
        read(&t, &target),
        "Disabled and zero dispersion must be the same scalar fast path"
    );
    let colored = dispersed
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[0].max(p[1]).max(p[2]) - p[0].min(p[1]).min(p[2]) > 0.01)
        .count();
    assert!(colored > 20, "Need visible chromatic fire, got {colored}");
    assert!(
        scalar
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| (p[0] - p[1]).abs() < 1e-6 && (p[0] - p[2]).abs() < 1e-6)
    );
    assert!(dispersed.iter().all(|v| v.is_finite() && *v >= 0.));
    image::save_buffer(
        out.join("dispersion-on.png"),
        &encode(&dispersed),
        320,
        320,
        image::ColorType::Rgb8,
    )
    .unwrap();
    image::save_buffer(
        out.join("dispersion-off.png"),
        &encode(&scalar),
        320,
        320,
        image::ColorType::Rgb8,
    )
    .unwrap();
    let mut timings = vec![];
    for size in [[1280, 720], [5120, 1440]] {
        for bands in [6, 12] {
            let settings = OpticalSettings {
                ior: 2.42,
                dispersion_bg: 0.044,
                spectral_bands: bands,
                environment: Some(dispersion::inspection_light()),
                ..Default::default()
            };
            let target = t.target(size);
            let (planes, params) = scene_bytes(&doc.solid, camera, &settings, size).unwrap();
            wait(&t, t.dispatch(&target, &planes, &params, 0));
            let mut ms = vec![];
            for _ in 0..3 {
                let start = Instant::now();
                wait(&t, t.dispatch(&target, &planes, &params, 0));
                ms.push(start.elapsed().as_secs_f64() * 1000.);
            }
            timings.push(serde_json::json!({"size":size,"bands":bands,"single_full_pixel_sample_gpu_wait_ms":ms,"fixture_faces":doc.solid.faces.len()}));
        }
    }
    assert!(block_on(scope.pop()).is_none());
    let report = serde_json::json!({"adapter":info.name,"backend":format!("{:?}",info.backend),"prism_rgb_gpu":actual,"prism_rgb_cpu":expected,"chromatic_pixels":colored,"single_sample_repeat_identical":true,"zero_and_disabled_identical":true,"serial_batch_max_error":batch_error,"benchmarks":timings,"native_fps":"not measured","color_model":"wavelength-dependent RGB bands; not full spectral colorimetry"});
    std::fs::write(
        out.join("dispersion-gpu.json"),
        serde_json::to_vec_pretty(&report).unwrap(),
    )
    .unwrap();
    println!("{report}");
}
