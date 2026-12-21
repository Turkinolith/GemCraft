//! A synthetic reconstruction of the reported interleaved fourfold phase error.
use gemcraft::{
    geometry::CutSpec,
    parametric::Document,
    persistence,
    symmetry::{Input, solve},
};
use std::sync::atomic::{AtomicBool, AtomicUsize};
fn main() {
    let mut d = Document::default();
    for index in [0, 85] {
        d.commit(CutSpec {
            angle: 45.0,
            offset: 0.7065,
            index,
            symmetry: 4,
            ..Default::default()
        })
        .unwrap();
    }
    d.commit(CutSpec {
        angle: 90.0,
        offset: 0.90346,
        index: 0,
        symmetry: 8,
        ..Default::default()
    })
    .unwrap();
    let mut a = d.authoring();
    a.title = "Girdle phase mismatch example".into();
    a.metadata.author = "GemCraft synthetic test fixture".into();
    a.metadata.comments = "Intentional fourfold phase mismatch for the on-demand eightfold girdle check. This is synthetic geometry, not an imported user design.".into();
    for (tier, name) in a.tiers.iter_mut().zip([
        "P1 · first fourfold",
        "P2 · one-tooth phase mismatch",
        "G1 · eightfold girdle",
    ]) {
        tier.name = name.into();
    }
    let d = Document::from_authoring(a).unwrap();
    let report = solve(
        Input {
            base: d.working_copy(),
            pending: None,
            girdle_id: None,
            side: gemcraft::geometry::Side::Pavilion,
            order: 8,
            tolerance_mm: 0.001,
        },
        &AtomicBool::new(false),
        &AtomicUsize::new(0),
    )
    .unwrap();
    assert!(report.original.deviation_mm > 0.01 && report.proposals[0].measure.deviation_mm < 1e-8);
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("assets/examples/Girdle Phase Mismatch.gemcraft");
    persistence::atomic_write(&p, &persistence::encode(&d).unwrap(), false).unwrap();
    println!(
        "Generated {}: sampled seam deviation {:.6} mm; best shift {} tooth, residual {:.9} mm",
        p.display(),
        report.original.deviation_mm,
        report.proposals[0].shift,
        report.proposals[0].measure.deviation_mm
    );
}
