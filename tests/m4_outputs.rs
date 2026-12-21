use gemcraft::{
    graph_output,
    media::{Frame, Gif},
    tilt::{Performance, TiltAxis, TiltFrame},
};
fn frames() -> Vec<TiltFrame> {
    [TiltAxis::X, TiltAxis::Y]
        .into_iter()
        .flat_map(|axis| {
            [-30, 0, 30].map(move |angle| TiltFrame {
                axis,
                angle,
                whole: Performance {
                    values: [0.4 + f64::from(angle) / 300., 0.3, 0.5, 0.1],
                    unresolved: 0.,
                    pixels: 100,
                },
                table: None,
                size: 32,
                image: vec![],
            })
        })
        .collect()
}
#[test]
fn independently_decodable_media_fixtures_and_csv() {
    let out = std::path::Path::new("output/verification/m4.6.1");
    std::fs::create_dir_all(out).unwrap();
    let mut gif = Gif::new([67, 49], 24).unwrap();
    for i in 0..24 {
        let rgba = (0..67 * 49)
            .flat_map(|p| {
                [
                    (p % 67 * 255 / 66) as u8,
                    (p / 67 * 255 / 48) as u8,
                    i * 10,
                    255,
                ]
            })
            .collect();
        gif.push(&Frame {
            width: 67,
            height: 49,
            rgba,
        })
        .unwrap();
    }
    std::fs::write(out.join("codec-fixture.gif"), gif.finish().unwrap()).unwrap();
    let f = frames();
    std::fs::write(out.join("graph.png"), graph_output::png(&f, true).unwrap()).unwrap();
    let csv = graph_output::csv(&f).unwrap();
    assert_eq!(String::from_utf8(csv.clone()).unwrap().lines().count(), 7);
    std::fs::write(out.join("graph.csv"), csv).unwrap();
    let chart = gemcraft::printing::size_chart(&gemcraft::optimizer::demo()).unwrap();
    std::fs::write(out.join("size-chart.pdf"), chart.bytes).unwrap();
}
#[test]
fn output_rejects_invalid_sizes_and_empty_data() {
    assert!(Gif::new([0, 20], 24).is_err());
    assert!(Gif::new([4000, 4000], 24).is_err());
    assert!(graph_output::csv(&[]).is_err());
    assert!(graph_output::png(&[], false).is_err());
    assert!(gemcraft::assets::LightingMap::from_rgb("invalid".into(), vec![0; 9]).is_err());
    assert!(gemcraft::assets::Library::legacy_xml(b"<GemCutStudio_materials><material name='Bad' ri='1.5' color='#\xc3\xa9ffff'/></GemCutStudio_materials>").is_err());
}
#[test]
fn standard_dbf_collection_is_read_only_and_preserves_missing_records() {
    let root = std::path::Path::new("tests/fixtures/datavue");
    let dbf = std::fs::read(root.join("DLIST.DBF")).unwrap();
    let sto = std::fs::read(root.join("GASC0101.STO")).unwrap();
    let c = gemcraft::datavue::open(root).unwrap();
    assert_eq!(c.entries.len(), 2);
    assert!(c.entries[0].matches("synthetic square GemCraft"));
    assert_eq!(c.entries[0].fields["DESIGNER"], "GemCraft test");
    assert!(c.entries[0].member.is_some());
    assert!(c.entries[1].member.is_none());
    let member = c.entries[0].member.as_ref().unwrap();
    let candidate = gemcraft::imports::from_bytes(
        "asc",
        &member.filename,
        &gemcraft::datavue::read(member).unwrap(),
    )
    .unwrap();
    assert!(candidate.document.has_source_geometry());
    assert_eq!(std::fs::read(root.join("DLIST.DBF")).unwrap(), dbf);
    assert_eq!(std::fs::read(root.join("GASC0101.STO")).unwrap(), sto);
}
