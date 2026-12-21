use gemcraft::{material::GemMaterial, optimizer, parametric::Document, persistence};

#[test]
fn native_material_round_trip_and_legacy_files_preserve_geometry() {
    let mut doc = optimizer::demo().working_copy();
    let solid = doc.solid.clone();
    let m = GemMaterial {
        name: "My sapphire".into(),
        ior: 1.773,
        dispersion_bg: 0.0192,
        color: [80, 120, 220],
        specific_gravity: Some(4.02),
        custom_sg: true,
    };
    doc.set_material(m.clone(), true).unwrap();
    let bytes = persistence::encode(&doc).unwrap();
    let value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(value["version"], 4);
    let decoded = persistence::decode(&bytes).unwrap();
    assert_eq!(decoded.material(), m);
    assert_eq!(decoded.solid, solid);
    assert!(!decoded.can_undo());
    let root = std::path::Path::new("output/test-tmp");
    std::fs::create_dir_all(root).unwrap();
    let path = root.join(format!("material-{}.gemcraft", std::process::id()));
    persistence::save(&path, &doc).unwrap();
    assert_eq!(persistence::load(&path).unwrap().material(), m);
    std::fs::remove_file(&path).unwrap();
    let _ = std::fs::remove_file(persistence::backup_path(&path));
    for version in [1, 2, 3] {
        let mut legacy = value.clone();
        legacy["version"] = version.into();
        legacy["design"]["metadata"]
            .as_object_mut()
            .unwrap()
            .remove("material");
        let d = persistence::decode(&serde_json::to_vec(&legacy).unwrap()).unwrap();
        assert_eq!(d.material(), GemMaterial::default());
        assert_eq!(d.solid, solid);
    }
}
#[test]
fn invalid_saved_properties_are_rejected() {
    let doc = Document::default();
    let value: serde_json::Value =
        serde_json::from_slice(&persistence::encode(&doc).unwrap()).unwrap();
    for (field, bad) in [
        ("ior", 99.),
        ("specific_gravity", -1.),
        ("dispersion_bg", 0.9),
    ] {
        let mut data = value.clone();
        data["design"]["metadata"]["material"][field] = bad.into();
        assert!(persistence::decode(&serde_json::to_vec(&data).unwrap()).is_err());
    }
}
#[test]
fn material_gesture_is_one_undo_step_and_geometry_candidates_preserve_it() {
    let mut doc = optimizer::demo().working_copy();
    let original = doc.material();
    let solid = doc.solid.clone();
    let candidate = optimizer::candidate(
        &doc,
        optimizer::Ratios {
            pavilion: 0.9,
            crown: 1.1,
        },
    )
    .unwrap();
    let mut m = GemMaterial::preset(7, [255; 3]).unwrap();
    doc.set_material(m.clone(), true).unwrap();
    for n in 1..8 {
        m.ior = 2.42 + n as f32 * 0.001;
        doc.set_material(m.clone(), false).unwrap();
    }
    assert_eq!(doc.solid, solid);
    assert!(doc.undo());
    assert_eq!(doc.material(), original);
    assert!(!doc.can_undo());
    assert!(doc.redo());
    assert_eq!(doc.material(), m);
    doc.apply_candidate(candidate);
    assert_eq!(doc.material(), m);
    assert!(doc.undo());
    assert_eq!(doc.material(), m);
    assert_eq!(doc.solid, solid);
}
