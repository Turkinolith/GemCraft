//! Rebuild the shipped M2 review fixture from public domain operations.
use gemcraft::{
    geometry::CutSpec,
    parametric::{Document, EdgePosition, Meet, MeetTarget},
    persistence,
};
fn edge(d: &Document, stage: u64, fraction: f64) -> Meet {
    let (_, _, a, b) = d
        .edge_refs(stage)
        .into_iter()
        .find(|(a, b, _, _)| {
            (a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9 && a.x > 0.0 && a.y > 0.0
        })
        .unwrap();
    Meet {
        stage,
        target: MeetTarget::Edge {
            a,
            b,
            position: EdgePosition::Fraction(fraction),
        },
    }
}
fn main() {
    let mut doc = Document::default();
    doc.commit(CutSpec {
        angle: 90.0,
        offset: 0.8,
        ..Default::default()
    })
    .unwrap();
    let root = doc.tiers[0].id;
    doc.commit_meets(
        CutSpec {
            angle: 43.0,
            ..Default::default()
        },
        vec![edge(&doc, root, 0.35)],
        false,
    )
    .unwrap();
    let middle = doc.tiers[1].id;
    doc.commit_meets(
        CutSpec {
            side: gemcraft::geometry::Side::Crown,
            angle: 32.0,
            ..Default::default()
        },
        vec![edge(&doc, middle, 0.75)],
        false,
    )
    .unwrap();
    let mut source = doc.authoring();
    source.title = "Meetpoint demonstration".into();
    source.metadata.author = "GemCraft synthetic test fixture".into();
    source.metadata.comments = "A girdle driver with persistent pavilion and crown edge meets. Use a saved copy to test transforms and ordering.".into();
    for (tier, name) in source.tiers.iter_mut().zip([
        "G1 · girdle driver",
        "P1 · 35% of G1 edge",
        "C1 · 75% of P1 edge",
    ]) {
        tier.name = name.into();
    }
    source.tiers[1].instructions =
        "Cut the first listed index until its meet reaches 35% from A on the selected G1 edge."
            .into();
    source.tiers[2].instructions =
        "Cut the first listed index until its meet reaches 75% from A on the selected P1 edge."
            .into();
    let doc = Document::from_authoring(source).unwrap();
    assert!(doc.is_valid());
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("assets/examples/Meetpoint Demo.gemcraft");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    persistence::atomic_write(&path, &persistence::encode(&doc).unwrap(), false).unwrap();
    println!(
        "Generated {}: {} tiers, {} faces, {:.3} mm³",
        path.display(),
        doc.tiers.len(),
        doc.solid.faces.len(),
        doc.solid.volume() * 125.0
    );
}
