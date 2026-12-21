//! Recreate the documented four-tier square using authored teeth and edge meets.
use gemcraft::{
    geometry::{CutSpec, Side},
    parametric::{Document, EdgePosition, Meet, MeetTarget},
    persistence,
};

fn edge_meet(doc: &Document, stage: u64, height: f64) -> Meet {
    let (a, b, va, vb) = doc
        .edge_refs(stage)
        .into_iter()
        .find(|(a, b, _, _)| {
            (a.x - 1.0).abs() < 1e-8
                && (b.x - 1.0).abs() < 1e-8
                && (a.y - 1.0).abs() < 1e-8
                && (b.y - 1.0).abs() < 1e-8
                && (a.z - b.z).abs() > 1e-8
        })
        .expect("Square girdle edge");
    Meet {
        stage,
        target: MeetTarget::Edge {
            a: va,
            b: vb,
            position: EdgePosition::Fraction((height - a.z) / (b.z - a.z)),
        },
    }
}

pub fn rebuild() -> Document {
    let mut design = Document::default();
    design.set_rough([12.0, 12.0, 10.0]).unwrap();
    design
        .commit(CutSpec {
            angle: 90.0,
            offset: 1.0,
            ..Default::default()
        })
        .unwrap();
    let girdle = design.tiers[0].id;
    let lower = edge_meet(&design, girdle, 0.297460668238973);
    design
        .commit_meets(
            CutSpec {
                angle: 43.0,
                ..Default::default()
            },
            vec![lower],
            false,
        )
        .unwrap();
    let pavilion = design.tiers[1].id;
    let upper = edge_meet(&design, pavilion, 0.359784205779961);
    design
        .commit_meets(
            CutSpec {
                angle: 32.0,
                side: Side::Crown,
                ..Default::default()
            },
            vec![upper],
            false,
        )
        .unwrap();
    design
        .commit(CutSpec {
            angle: 0.0,
            offset: 0.635054417898688,
            side: Side::Crown,
            ..Default::default()
        })
        .unwrap();
    let mut authoring = design.authoring();
    authoring.title = "Manual Square".into();
    authoring.metadata.comments = "Reconstructed from the published manual example using gear 96, fourfold symmetry and authored girdle-edge meets.".into();
    for (tier, (name, note)) in authoring.tiers.iter_mut().zip([
        ("G1", "Establish the four square girdle sides."),
        (
            "P1",
            "Cut to the lower girdle meet and bring the pavilion to a point.",
        ),
        ("C1", "Set the upper girdle edge using the stored meet."),
        ("T", "Cut the table to depth."),
    ]) {
        tier.name = name.into();
        tier.instructions = note.into();
    }
    Document::from_authoring(authoring).unwrap()
}

#[allow(dead_code)] // The integration test also imports the builder.
fn main() {
    let path = std::env::args_os()
        .nth(1)
        .expect("Destination .gemcraft file");
    persistence::atomic_write(
        std::path::Path::new(&path),
        &persistence::encode(&rebuild()).unwrap(),
        false,
    )
    .unwrap();
}
