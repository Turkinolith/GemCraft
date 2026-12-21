//! Explicit real-adapter validation for diagnostic illumination and tilt metrics.
use eframe::wgpu;
use gemcraft::{
    geometry::{CutSpec, Side},
    light_path::{RaySeed, trace},
    optics::OpticalSettings,
    parametric::Document,
    tilt::{self, DiagnosticMode, TiltAxis, TiltConfig},
    tilt_gpu::{AnalysisScene, Analyzer, block_on},
};

#[test]
#[ignore = "Requires a real graphics adapter; run explicitly for release verification"]
fn actual_gpu_tilt_metrics_match_slab_cpu_reference_and_authored_table() {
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
    let analyzer = Analyzer::new(device, queue).unwrap();
    let mut scene = AnalysisScene {
        doc: Document::default(),
        ior: 1.5,
        max_bounces: 64,
        config: TiltConfig {
            resolution: 32,
            ..Default::default()
        },
        mode: DiagnosticMode::Iso,
    };
    let zero = analyzer.frame(&scene, TiltAxis::X, 0).unwrap();
    let expected = 0.08 / 1.04;
    assert!((zero.whole.values[0] - expected).abs() < 2e-6);
    assert!((zero.whole.values[2] - (1. - expected)).abs() < 2e-6);
    assert!(zero.table.is_none());
    assert_eq!(zero.whole.values[0], zero.whole.values[1]);
    assert_eq!(zero.whole.values[0], zero.whole.values[3]);
    let frame = analyzer.frame(&scene, TiltAxis::X, 25).unwrap();
    let camera = tilt::camera(TiltAxis::X, 25, scene.doc.view_extent());
    let mut cpu = [0.; 4];
    let mut count = 0;
    for y in 0..32 {
        for x in 0..32 {
            let uv = [(x as f64 + 0.5) / 32. - 0.5, (y as f64 + 0.5) / 32. - 0.5];
            let seed = RaySeed {
                origin: (camera.eye * 8. + camera.right * (uv[0] / 0.27)
                    - camera.up * (uv[1] / 0.27))
                    * camera.extent,
                direction: -camera.eye,
            };
            match trace(
                &scene.doc.solid,
                seed,
                &OpticalSettings {
                    ior: 1.5,
                    ..Default::default()
                },
            ) {
                Ok(p) => {
                    let m = tilt::reference(&p, camera.eye, 10.);
                    for (c, v) in cpu.iter_mut().enumerate() {
                        *v += m.values[c];
                    }
                    count += 1;
                }
                Err(e) => assert!(e.contains("misses"), "{e}"),
            }
        }
    }
    assert_eq!(count, frame.whole.pixels);
    for (c, v) in cpu.iter_mut().enumerate() {
        *v /= f64::from(count);
        assert!(
            (*v - frame.whole.values[c]).abs() < 2e-5,
            "CPU/GPU channel {c}: {v} / {}",
            frame.whole.values[c]
        );
    }
    let mirror = analyzer.frame(&scene, TiltAxis::X, -25).unwrap();
    for c in 0..4 {
        assert!((frame.whole.values[c] - mirror.whole.values[c]).abs() < 2e-5);
    }
    assert!(
        (frame.whole.values[0] + frame.whole.values[2] + frame.whole.unresolved - 1.).abs() < 2e-5
    );
    assert!(frame.whole.values[1] <= frame.whole.values[0] + 1e-6);
    assert!(frame.whole.values[3] <= frame.whole.values[0] + 1e-6);
    scene.config.head_shadow = 0.;
    let no_shadow = analyzer.frame(&scene, TiltAxis::X, 0).unwrap();
    assert_eq!(no_shadow.whole.values[3], 0.);
    scene
        .doc
        .commit(CutSpec {
            side: Side::Crown,
            angle: 0.,
            offset: 0.5,
            ..Default::default()
        })
        .unwrap();
    let table = analyzer.frame(&scene, TiltAxis::Y, 0).unwrap();
    let tm = table.table.unwrap();
    assert_eq!(tm.pixels, table.whole.pixels);
    assert_eq!(tm.values, table.whole.values);
    scene.mode = DiagnosticMode::AngleRings;
    let rings = analyzer.frame(&scene, TiltAxis::Y, 0).unwrap();
    assert!(
        rings
            .image
            .as_chunks::<4>()
            .0
            .iter()
            .any(|p| p[0] > 0 && p[1] == 0 && p[2] == 0)
    );
    assert_eq!(rings.whole.values, table.whole.values);
    for axis in [TiltAxis::X, TiltAxis::Y] {
        for angle in [-90, 90] {
            let f = analyzer.frame(&scene, axis, angle).unwrap();
            assert!(
                f.whole
                    .values
                    .iter()
                    .all(|v| v.is_finite() && *v >= 0.0 && *v <= 1.00001)
            );
            assert!(
                (f.whole.values[0] + f.whole.values[2] + f.whole.unresolved - 1.0).abs() < 2e-5
            );
        }
    }
    let dir = std::env::var("GEMCRAFT_VERIFY_DIR")
        .unwrap_or_else(|_| "output/verification/m4.6.1".into());
    let out = std::path::Path::new(&dir);
    std::fs::create_dir_all(out).unwrap();
    let report = serde_json::json!({"adapter":info.name,"backend":format!("{:?}",info.backend),"driver":info.driver_info,"zero_tilt":zero.whole,"slab_expected_iso":expected,"tilt_x_25_gpu":frame.whole,"tilt_x_25_cpu":cpu,"hit_pixels":count,"table_only":tm,"angle_ring_preview_has_red":true,"zero_shadow_disabled":true,"sampling_resolution":32,"max_interfaces":64});
    std::fs::write(
        out.join("tilt-gpu-verification.json"),
        serde_json::to_string_pretty(&report).unwrap(),
    )
    .unwrap();
    println!("{report}");
}
