//! Focused production PDF fixtures for the optional facet-annotation style.
use gemcraft::{
    parametric::Document,
    persistence,
    printing::{self, Layout, Options},
};
fn main() {
    let out = std::path::Path::new("output/verification/m4.2.1/pdf");
    std::fs::create_dir_all(out).unwrap();
    let mut design = gemcraft::optimizer::demo().authoring();
    design.title = "Annotation Study".into();
    design.tiers[0].name = "Custom 1".into();
    design.metadata.comments = "Keep the custom notes for Crown 4 and Pavilion 2 unchanged.".into();
    let doc = Document::from_authoring(design).unwrap();
    let source = persistence::encode(&doc).unwrap();
    let mut cases = vec![];
    for layout in [Layout::Modern, Layout::Classic] {
        for abbreviated_annotations in [false, true] {
            let file = format!(
                "{}_{}.pdf",
                layout.name().to_lowercase(),
                if abbreviated_annotations {
                    "abbreviated"
                } else {
                    "full"
                }
            );
            let a = printing::encode(
                &doc,
                Options {
                    layout,
                    ior: 1.54,
                    angle_decimals: 2,
                    abbreviated_annotations,
                },
            )
            .unwrap();
            std::fs::write(out.join(&file), &a.bytes).unwrap();
            assert_eq!(persistence::encode(&doc).unwrap(), source);
            cases.push(
                serde_json::json!({"file":file,"report":a.report,"authoring_unchanged":true}),
            );
        }
    }
    std::fs::write(
        out.join("manifest.json"),
        serde_json::to_vec_pretty(&cases).unwrap(),
    )
    .unwrap();
}
