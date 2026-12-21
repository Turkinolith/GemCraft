//! Real GPU searches and independent sparse-light reference. No desktop interaction.
use eframe::wgpu;
use gemcraft::{
    auto_optimizer::{self, Objective},
    geometry::Vec3,
    light_path::{RaySeed, trace},
    optics::OpticalSettings,
    optimizer::{self, GridConfig},
    parametric::Document,
    tilt::{self, DiagnosticMode, TiltAxis, TiltConfig},
    tilt_gpu::{AnalysisScene, Analyzer, block_on},
};

#[test]
#[ignore = "Requires a real adapter; run explicitly for release verification"]
fn automated_objectives_search_verify_and_sparse_lights_match_independent_reference() {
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
    let dir = std::env::var("GEMCRAFT_VERIFY_DIR")
        .unwrap_or_else(|_| "output/verification/m4.7.0".into());
    let out = std::path::Path::new(&dir);
    std::fs::create_dir_all(out).unwrap();
    let doc = optimizer::demo();
    let material = [1.549, 0.044];
    let no_dispersion = auto_optimizer::measure(
        &analyzer,
        &doc,
        [material[0], 0.0],
        Objective::Fire,
        64,
        &|| false,
    )
    .unwrap();
    assert_eq!(no_dispersion.fire, Some(0.0));
    let source = optimizer::source_key(&doc);
    let mut reports = vec![];
    for objective in Objective::ALL {
        let time = std::time::Instant::now();
        let proposal = auto_optimizer::search(
            &doc,
            GridConfig::default(),
            objective,
            |d, res| auto_optimizer::measure(&analyzer, d, material, objective, res, &|| false),
            || false,
            |n, phase| {
                if n % 10 == 0 {
                    println!("{objective:?}: {n}, {phase}")
                }
            },
        )
        .unwrap();
        assert!(proposal.evaluated <= 50);
        if objective == Objective::Fire {
            assert!(proposal.baseline.fire.unwrap() > 0.0);
        }
        assert!(proposal.metrics.score(objective) >= proposal.baseline.score(objective));
        assert!(auto_optimizer::eligible(
            objective,
            proposal.baseline,
            proposal.metrics
        ));
        if let Some(d) = &proposal.document {
            d.solid.validate_closed().unwrap();
            assert_eq!(d.gear, doc.gear);
            for (a, b) in doc.tiers.iter().zip(&d.tiers) {
                assert_eq!(a.id, b.id);
                assert_eq!(a.spec.index, b.spec.index);
                assert_eq!(a.spec.symmetry, b.spec.symmetry);
                assert_eq!(a.meets.len(), b.meets.len());
            }
            let verified =
                auto_optimizer::measure(&analyzer, d, material, objective, 128, &|| false).unwrap();
            assert!((verified.score(objective) - proposal.metrics.score(objective)).abs() < 1e-12);
        }
        assert_eq!(optimizer::source_key(&doc), source);
        reports.push(serde_json::json!({"objective":objective,"baseline":proposal.baseline,"suggested":proposal.metrics,"ratios":[proposal.ratios.pavilion,proposal.ratios.crown],"improved":proposal.document.is_some(),"evaluated":proposal.evaluated,"rejected":proposal.rejected,"seconds":time.elapsed().as_secs_f64()}));
        println!("{}", reports.last().unwrap());
    }
    // Independent CPU ray paths and an independently specified four-lamp response.
    // A tilted slab makes the same known lamp visible over every covered pixel.
    let slab = Document::default();
    let scene = AnalysisScene {
        doc: slab.working_copy(),
        ior: 1.5,
        max_bounces: 256,
        config: TiltConfig {
            resolution: 32,
            ..Default::default()
        },
        mode: DiagnosticMode::Iso,
    };
    let camera = auto_optimizer::cone_camera(
        (0.45f64.hypot(0.15)).atan().to_degrees(),
        (-0.15f64).atan2(-0.45).to_degrees(),
        slab.view_extent(),
    );
    let gpu = analyzer
        .sample(&scene, camera, true, TiltAxis::X, 0)
        .unwrap();
    let lamps = [
        Vec3::new(0.45, 0.15, 1.),
        Vec3::new(-0.35, 0.55, 1.),
        Vec3::new(-0.6, -0.25, 1.),
        Vec3::new(0.25, -0.7, 1.),
    ]
    .map(Vec3::normalized);
    let mut max_error = 0f64;
    let mut count = 0;
    for y in 0..32 {
        for x in 0..32 {
            let i = y * 32 + x;
            if !gpu.mask[i] {
                continue;
            }
            let seed = RaySeed {
                origin: (camera.eye * 8. + camera.right * ((x as f64 + 0.5) / 32. - 0.5) / 0.27
                    - camera.up * ((y as f64 + 0.5) / 32. - 0.5) / 0.27)
                    * camera.extent,
                direction: -camera.eye,
            };
            let path = trace(
                &slab.solid,
                seed,
                &OpticalSettings {
                    ior: 1.5,
                    max_bounces: 256,
                    ..Default::default()
                },
            )
            .unwrap();
            let mut expected = 0.;
            for interaction in path.interactions {
                if let Some(d) = interaction.escape_direction {
                    let radiance = lamps
                        .iter()
                        .map(|lamp| {
                            let t = ((d.dot(*lamp) - 0.9781476) / (0.9902681 - 0.9781476))
                                .clamp(0., 1.);
                            t * t * (3. - 2. * t)
                        })
                        .fold(0f64, f64::max);
                    expected += radiance * interaction.escape_weight[0];
                }
            }
            max_error = max_error.max((expected - f64::from(gpu.radiance[i])).abs());
            count += 1;
        }
    }
    assert!(count > 20);
    assert!(max_error < 2e-5, "CPU/GPU sparse rig error {max_error}");
    // The normal analysis path must remain unit-hemisphere ISO after sparse work.
    let iso = analyzer.frame(&scene, TiltAxis::X, 0).unwrap();
    assert!((iso.whole.values[0] - 0.08 / 1.04).abs() < 2e-6);
    let scene = AnalysisScene {
        doc: doc.working_copy(),
        ior: 1.549,
        ..scene
    };
    let a = analyzer
        .sample(
            &scene,
            tilt::camera(TiltAxis::X, -4, doc.view_extent()),
            true,
            TiltAxis::X,
            -4,
        )
        .unwrap();
    let b = analyzer
        .sample(
            &scene,
            tilt::camera(TiltAxis::X, 4, doc.view_extent()),
            true,
            TiltAxis::X,
            4,
        )
        .unwrap();
    assert_ne!(a.radiance, b.radiance);
    let report = serde_json::json!({"adapter":info.name,"backend":format!("{:?}",info.backend),"searches":reports,"sparse_cpu_max_error":max_error,"cpu_reference_pixels":count,"normal_iso_after_sparse":iso.whole,"native_fps":"not measured"});
    std::fs::write(
        out.join("auto-optimizer-gpu.json"),
        serde_json::to_string_pretty(&report).unwrap(),
    )
    .unwrap();
}
