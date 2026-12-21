#[path = "../examples/rebuild_manual_square.rs"]
mod manual_square;

use gemcraft::{exports, imports, persistence, printing};

#[test]
fn rectangular_table_reports_both_axes_in_calculator_and_pdf() {
    let mut doc = gemcraft::parametric::Document::default();
    doc.set_rough([8.0, 12.0, 10.0]).unwrap();
    doc.commit(gemcraft::geometry::CutSpec {
        angle: 0.0,
        offset: 0.5,
        side: gemcraft::geometry::Side::Crown,
        ..Default::default()
    })
    .unwrap();
    let ratios = gemcraft::size_yield::Measurements::from_document(&doc)
        .unwrap()
        .ratios();
    assert_eq!(ratios.table_length, Some(1.5));
    assert_eq!(ratios.table_width, Some(1.0));
    for layout in [printing::Layout::Classic, printing::Layout::Modern] {
        let pdf = printing::encode(
            &doc,
            printing::Options {
                layout,
                ior: 1.54,
                angle_decimals: 2,
                abbreviated_annotations: false,
            },
        )
        .unwrap();
        let stream = String::from_utf8_lossy(&pdf.bytes);
        for label in ["T/W 1.500", "U/W 1.000"] {
            let hex: String = label.bytes().map(|byte| format!("{byte:02X}")).collect();
            assert!(stream.contains(&hex), "Missing {label} in {layout:?}");
        }
    }
}

#[test]
fn authored_square_matches_its_gcs_export_and_retains_cut_relationships() {
    let design = manual_square::rebuild();
    assert_eq!(design.solid.faces.len(), 13);
    let vertices = design.solid.vertices();
    assert_eq!(vertices.len(), 13);
    assert_eq!(
        design
            .tiers
            .iter()
            .map(|tier| tier.meets.len())
            .collect::<Vec<_>>(),
        [0, 1, 1, 0]
    );
    // Written from the same design by examples/write_gcs_fixture.rs.
    let file = "tests/fixtures/interchange/manual_square.gcs";
    let source = imports::load(std::path::Path::new(file)).unwrap().document;
    let reference = source.solid.vertices();
    assert_eq!(reference.len(), vertices.len());
    let difference = vertices
        .iter()
        .map(|v| {
            reference
                .iter()
                .map(|q| (*v - *q).length())
                .fold(f64::INFINITY, f64::min)
        })
        .fold(0.0, f64::max);
    println!("{file}: {difference:.12} model units maximum nearest vertex distance");
    assert!(difference < 1e-6);
    let bytes = persistence::encode(&design).unwrap();
    let reopened = persistence::decode(&bytes).unwrap();
    assert_eq!(reopened.solid, design.solid);
    assert_eq!(reopened.tiers[2].meets, design.tiers[2].meets);
    for format in [exports::Format::Gem, exports::Format::Asc] {
        let artifact = exports::encode(&design, format, 1.54).unwrap();
        let back = imports::from_bytes(format.extension(), "manual-square", &artifact.bytes)
            .unwrap()
            .document;
        assert_eq!(back.solid.faces.len(), 13);
        assert!(back.tiers.iter().all(|tier| tier.meets.is_empty()));
    }
    for layout in [printing::Layout::Modern, printing::Layout::Classic] {
        let pdf = printing::encode(
            &design,
            printing::Options {
                layout,
                ior: 1.54,
                angle_decimals: 2,
                abbreviated_annotations: true,
            },
        )
        .unwrap();
        assert_eq!(pdf.report.tiers, 4);
        assert!(pdf.bytes.starts_with(b"%PDF"));
    }
}
