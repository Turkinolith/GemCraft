//! Deterministic files for the independent stdlib export reader; no desktop use.
use gemcraft::{
    exports::{self, Format},
    geometry::CutSpec,
    operations::{self, Transform},
    parametric::{Document, MM_PER_UNIT},
    persistence,
};
fn main() {
    let out = std::path::Path::new("output/verification/m4.1.0/exports");
    std::fs::create_dir_all(out).unwrap();
    let mut asym = Document::default();
    asym.set_rough([10., 8., 12.]).unwrap();
    asym.commit(CutSpec {
        angle: 47.,
        offset: 0.65,
        index: 7,
        symmetry: 1,
        ..Default::default()
    })
    .unwrap();
    let asym = operations::transform(&asym, Transform::RotateTeeth(3))
        .unwrap()
        .document;
    let off = gemcraft::imports::from_bytes(
        "asc",
        "off_tooth.asc",
        include_bytes!("../tests/fixtures/interchange/off_tooth.asc"),
    )
    .unwrap()
    .document;
    let mut cases = vec![];
    for (name, doc) in [
        ("cube", Document::default()),
        ("finished", gemcraft::optimizer::demo().working_copy()),
        ("asymmetric", asym),
        ("off_tooth", off),
    ] {
        let before = persistence::encode(&doc).unwrap();
        let mut formats = vec![];
        let mut refused = vec![];
        for format in Format::ALL {
            match exports::encode(&doc, format, 1.76) {
                Ok(a) => {
                    let file = format!("{name}.{}", format.extension());
                    std::fs::write(out.join(&file), &a.bytes).unwrap();
                    formats.push(serde_json::json!({"file":file,"report":a.report}));
                }
                Err(e) => refused.push(serde_json::json!({"format":format,"reason":e})),
            }
        }
        assert_eq!(persistence::encode(&doc).unwrap(), before);
        cases.push(serde_json::json!({"name":name,"title":doc.title,"expected_volume_mm3":doc.solid.volume()*MM_PER_UNIT.powi(3),"expected_vertices_mm":doc.solid.vertices().iter().map(|p|[*p*MM_PER_UNIT]).map(|p|[p[0].x,p[0].y,p[0].z]).collect::<Vec<_>>(),"files":formats,"refused":refused,"authoring_unchanged":true}));
    }
    std::fs::write(
        out.join("manifest.json"),
        serde_json::to_vec_pretty(&cases).unwrap(),
    )
    .unwrap();
}
