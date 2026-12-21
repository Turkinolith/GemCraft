use gemcraft::{
    geometry::{CutSpec, Side, Vec3},
    operations::{Transform, rotate_sides, transform},
    parametric::{Document, EdgePosition, Meet, MeetTarget, Metadata},
    persistence,
};
fn design() -> Document {
    persistence::load(std::path::Path::new(
        "assets/examples/Meetpoint Demo.gemcraft",
    ))
    .unwrap()
}
fn close_geometry(a: &Document, b: &Document, map: impl Fn(Vec3) -> Vec3) {
    a.solid.validate_closed().unwrap();
    b.solid.validate_closed().unwrap();
    let points = b.solid.vertices();
    for p in a.solid.vertices() {
        assert!(
            points.iter().any(|q| (*q - map(p)).length() < 1e-7),
            "missing transformed vertex {:?}",
            map(p)
        );
    }
    assert_eq!(a.solid.vertices().len(), points.len());
}
#[test]
fn uniform_scale_preserves_relationships_and_is_one_undo_step() {
    let mut d = design();
    let original = persistence::encode(&d).unwrap();
    let old = d.working_copy();
    let c = transform(&d, Transform::Uniform(2.)).unwrap();
    assert!(c.document.is_valid());
    assert_eq!(c.document.rough_mm, [20.; 3]);
    assert_eq!(c.document.tiers[1].meets, d.tiers[1].meets);
    assert!((c.document.solid.volume() - d.solid.volume() * 8.).abs() < 1e-8);
    close_geometry(&d, &c.document, |v| v * 2.);
    assert_eq!(
        c.document.tiers.iter().map(|t| t.id).collect::<Vec<_>>(),
        d.tiers.iter().map(|t| t.id).collect::<Vec<_>>()
    );
    d.apply_candidate(c.document);
    d.undo();
    assert_eq!(persistence::encode(&d).unwrap(), original);
    assert!(!d.can_undo());
    d.redo();
    close_geometry(&old, &d, |v| v * 2.);
}
#[test]
fn absolute_edge_distances_scale_while_percentages_stay_relative() {
    let d = design();
    let mut a = d.authoring();
    for tier in &mut a.tiers {
        for meet in &mut tier.meets {
            if let MeetTarget::Edge { a, b, position } = &mut meet.target {
                let point = |v| {
                    d.resolve_meet(&Meet {
                        stage: meet.stage,
                        target: MeetTarget::Vertex(v),
                    })
                    .unwrap()
                };
                let length = (point(b.clone()) - point(a.clone())).length() * 5.;
                if let EdgePosition::Fraction(f) = position {
                    *position = EdgePosition::Millimeters(*f * length);
                }
            }
        }
    }
    let d = Document::from_authoring(a).unwrap();
    let c = transform(&d, Transform::Uniform(1.5)).unwrap().document;
    assert!(c.is_valid());
    if let (
        MeetTarget::Edge {
            position: EdgePosition::Millimeters(a),
            ..
        },
        MeetTarget::Edge {
            position: EdgePosition::Millimeters(b),
            ..
        },
    ) = (&d.tiers[1].meets[0].target, &c.tiers[1].meets[0].target)
    {
        assert!((b - a * 1.5).abs() < 1e-9)
    } else {
        panic!()
    }
    close_geometry(&d, &c, |v| v * 1.5);
}
#[test]
fn height_transform_recalculates_angles_and_linked_depths_exactly() {
    let d = design();
    let c = transform(&d, Transform::Axes([1., 1., 1.4])).unwrap();
    assert!(c.document.is_valid());
    assert_ne!(d.tiers[1].spec.angle, c.document.tiers[1].spec.angle);
    assert_eq!(d.tiers[1].meets, c.document.tiers[1].meets);
    close_geometry(&d, &c.document, |v| Vec3::new(v.x, v.y, v.z * 1.4));
}
#[test]
fn rotating_the_stone_rotates_rough_and_stable_targets_together() {
    let d = design();
    let c = transform(&d, Transform::RotateTeeth(7)).unwrap().document;
    assert!(c.is_valid());
    let (s, cos) = (-7. * std::f64::consts::TAU / 96.).sin_cos();
    close_geometry(&d, &c, |v| {
        Vec3::new(cos * v.x - s * v.y, s * v.x + cos * v.y, v.z)
    });
    assert_eq!(d.tiers[1].meets, c.tiers[1].meets);
    let reopened = persistence::decode(&persistence::encode(&c).unwrap()).unwrap();
    close_geometry(&c, &reopened, |v| v);
    assert!((d.solid.volume() - c.solid.volume()).abs() < 1e-8);
}
#[test]
fn flip_is_a_half_turn_and_round_trips_without_mirroring() {
    let d = design();
    let c = transform(&d, Transform::FlipCrownPavilion)
        .unwrap()
        .document;
    assert!(c.is_valid());
    assert_eq!(c.tiers[1].spec.side, Side::Crown);
    close_geometry(&d, &c, |v| Vec3::new(-v.x, v.y, -v.z));
    let twice = transform(&c, Transform::FlipCrownPavilion)
        .unwrap()
        .document;
    close_geometry(&d, &twice, |v| v);
}
#[test]
fn axis_transform_splits_different_angles_without_losing_facet_ids() {
    let mut d = Document::default();
    d.commit(CutSpec {
        offset: 0.8,
        ..Default::default()
    })
    .unwrap();
    let c = transform(&d, Transform::Axes([1.3, 1., 1.])).unwrap();
    assert_eq!(c.split_tiers, 3);
    assert_eq!(c.document.tiers.len(), 4);
    assert!(c.document.is_valid());
    let mut ids = d.tiers[0].facets.iter().map(|f| f.id).collect::<Vec<_>>();
    ids.sort();
    let mut after = c
        .document
        .tiers
        .iter()
        .flat_map(|t| t.facets.iter().map(|f| f.id))
        .collect::<Vec<_>>();
    after.sort();
    assert_eq!(ids, after);
    close_geometry(&d, &c.document, |v| Vec3::new(v.x * 1.3, v.y, v.z));
}
#[test]
fn aspect_transform_refuses_between_tooth_results_atomically() {
    let mut d = Document::default();
    d.commit(CutSpec {
        index: 5,
        offset: 0.8,
        ..Default::default()
    })
    .unwrap();
    let before = persistence::encode(&d).unwrap();
    assert!(
        transform(&d, Transform::Axes([1.3, 1., 1.]))
            .unwrap_err()
            .contains("between teeth")
    );
    assert_eq!(before, persistence::encode(&d).unwrap());
    assert!(transform(&d, Transform::Uniform(f64::NAN)).is_err());
    assert!(transform(&d, Transform::Axes([1., 0., 1.])).is_err());
    assert!(transform(&d, Transform::Uniform(101.)).is_err());
}

#[test]
fn nearest_tooth_aspect_preview_uses_the_nearest_integer_on_each_facet() {
    let mut design = Document::default();
    design
        .commit(CutSpec {
            index: 5,
            offset: 0.8,
            ..Default::default()
        })
        .unwrap();
    let before = persistence::encode(&design).unwrap();
    let candidate = transform(&design, Transform::AxesNearest([1.3, 1., 1.])).unwrap();
    assert!(candidate.document.is_valid());
    assert!(
        candidate
            .changes
            .iter()
            .any(|c| c.contains("nearest-tooth correction"))
    );
    for old in &design.tiers[0].facets {
        let phi = f64::from(old.tooth) * std::f64::consts::TAU / 96.;
        let transformed = (phi.sin() / 1.3)
            .atan2(phi.cos())
            .rem_euclid(std::f64::consts::TAU);
        let expected = (transformed * 96. / std::f64::consts::TAU).round() as u32 % 96;
        let actual = candidate
            .document
            .tiers
            .iter()
            .flat_map(|t| &t.facets)
            .find(|f| f.id == old.id)
            .unwrap();
        assert_eq!(actual.tooth, expected);
    }
    assert_eq!(persistence::encode(&design).unwrap(), before);
    design.apply_candidate(candidate.document);
    assert!(design.undo());
    assert_eq!(persistence::encode(&design).unwrap(), before);
}

#[test]
fn nearest_tooth_preview_refuses_collisions_in_a_single_tier() {
    let mut design = Document::default();
    design
        .commit(CutSpec {
            angle: 90.,
            symmetry: 96,
            offset: 0.8,
            ..Default::default()
        })
        .unwrap();
    assert!(
        transform(&design, Transform::AxesNearest([1.3, 1., 1.]))
            .unwrap_err()
            .contains("merge multiple facets")
    );
}

#[test]
fn split_rotation_checks_actual_girdle_symmetry_and_reviewed_unlock() {
    let mut design = gemcraft::optimizer::demo().working_copy();
    let before = persistence::encode(&design).unwrap();
    assert!(
        rotate_sides(&design, 6, 0, true)
            .unwrap_err()
            .contains("multiples of 12")
    );
    let unlocked = rotate_sides(&design, 6, 0, false).unwrap();
    assert!(unlocked.changes[0].contains("Review the girdle"));
    assert_eq!(unlocked.document.tiers[1].facets[0].tooth, 6);
    let rotated = rotate_sides(&design, 12, -24, true).unwrap().document;
    assert_eq!(rotated.rough_frame, design.rough_frame);
    assert_eq!(rotated.rough_mm, design.rough_mm);
    assert_eq!(rotated.instruction_order, design.instruction_order);
    for (idx, shift) in [0, 12, 72, 0].into_iter().enumerate() {
        for (old, new) in design.tiers[idx]
            .facets
            .iter()
            .zip(&rotated.tiers[idx].facets)
        {
            assert_eq!(old.id, new.id);
            assert_eq!((old.tooth + shift) % 96, new.tooth);
        }
        assert_eq!(design.tiers[idx].spec.angle, rotated.tiers[idx].spec.angle);
    }
    close_geometry(&design, &rotated, |p| p);
    let saved = persistence::decode(&persistence::encode(&rotated).unwrap()).unwrap();
    assert_eq!(saved.authoring(), rotated.authoring());
    design.apply_candidate(rotated);
    assert!(design.undo());
    assert_eq!(persistence::encode(&design).unwrap(), before);
    assert!(!design.can_undo());
}

#[test]
fn split_rotation_checks_mixed_gears_and_keeps_meetpoint_references() {
    let source = design();
    let after = rotate_sides(&source, 3, 5, false).unwrap().document;
    for (a, b) in source.tiers.iter().zip(&after.tiers) {
        assert_eq!(a.meets, b.meets);
        assert_eq!(a.override_depth, b.override_depth);
    }
    let mut authored = gemcraft::optimizer::demo().authoring();
    authored.tiers[2].spec.gear = 80;
    for facet in &mut authored.tiers[2].facets {
        facet.tooth = facet.tooth * 80 / 96;
    }
    let mixed = Document::from_authoring(authored).unwrap();
    assert!(
        rotate_sides(&mixed, 0, 1, false)
            .unwrap_err()
            .contains("gear 80")
    );
    let exact = rotate_sides(&mixed, 0, 12, true).unwrap().document;
    assert_eq!(exact.tiers[2].facets[0].tooth, 10);
    assert_eq!(exact.tiers[1].facets, mixed.tiers[1].facets);
}
#[test]
fn cutting_order_warns_about_dependencies_without_rebuilding_construction_order() {
    let mut d = design();
    let before = d.solid.clone();
    let mut order = d.instruction_order.clone();
    order.reverse();
    d.reorder_instructions(order).unwrap();
    assert!(
        d.instruction_warnings()
            .iter()
            .any(|s| s.contains("has not been cut"))
    );
    assert_eq!(d.solid.vertices(), before.vertices());
    assert!(d.is_valid());
    assert!(d.reorder_instructions(vec![0]).is_err());
    d.undo();
    assert!(d.instruction_warnings().is_empty());
}
#[test]
fn metadata_notes_and_instruction_convention_survive_save_and_undo() {
    let mut d = design();
    let before = persistence::encode(&d).unwrap();
    let mut a = d.authoring();
    a.metadata = Metadata {
        author: "Personal".into(),
        comments: "Asymmetric design".into(),
        ..Default::default()
    };
    a.tiers[1].instructions = "Cut until the meet reaches 35%.".into();
    a.reverse_instructions = true;
    d.apply_candidate(Document::from_authoring(a).unwrap());
    assert_eq!(d.instruction_tooth(5, 96), 91);
    let c = persistence::decode(&persistence::encode(&d).unwrap()).unwrap();
    assert_eq!(d.authoring(), c.authoring());
    assert_eq!(c.tiers[1].instructions, "Cut until the meet reaches 35%.");
    d.undo();
    assert_eq!(persistence::encode(&d).unwrap(), before);
}
#[test]
fn legacy_files_default_new_fields_and_invalid_frame_is_rejected() {
    let d = design();
    let mut value: serde_json::Value =
        serde_json::from_slice(&persistence::encode(&d).unwrap()).unwrap();
    value["version"] = 1.into();
    let a = value["design"].as_object_mut().unwrap();
    a.remove("rough_frame");
    a.remove("metadata");
    a.remove("reverse_instructions");
    for tier in a["tiers"].as_array_mut().unwrap() {
        tier.as_object_mut().unwrap().remove("instructions");
    }
    let legacy = persistence::decode(&serde_json::to_vec(&value).unwrap()).unwrap();
    close_geometry(&d, &legacy, |v| v);
    let mut a = d.authoring();
    a.rough_frame[0] = Vec3::new(0., 1., 0.);
    assert!(Document::from_authoring(a).is_err());
}
#[test]
fn aspect_change_of_linked_groups_keeps_complete_parent_stages_and_meets() {
    let d = design();
    let c = transform(&d, Transform::Axes([1.25, 1., 1.])).unwrap();
    assert!(
        c.document.is_valid(),
        "{:?}",
        c.document
            .tiers
            .iter()
            .filter_map(|t| t.error.as_ref())
            .collect::<Vec<_>>()
    );
    assert!(c.split_tiers > 0);
    for tier in &c.document.tiers {
        for meet in &tier.meets {
            c.document.resolve_meet(meet).unwrap();
        }
    }
    close_geometry(&d, &c.document, |v| Vec3::new(v.x * 1.25, v.y, v.z));
    let reopened = persistence::decode(&persistence::encode(&c.document).unwrap()).unwrap();
    assert!(reopened.is_valid());
    close_geometry(&c.document, &reopened, |v| v);
}
#[test]
fn mixed_gear_rotation_requires_exact_teeth_on_every_tier() {
    let mut d = Document::default();
    d.commit(CutSpec {
        offset: 0.8,
        ..Default::default()
    })
    .unwrap();
    d.commit(CutSpec {
        side: Side::Crown,
        gear: 80,
        angle: 32.,
        offset: 0.9,
        ..Default::default()
    })
    .unwrap();
    assert!(transform(&d, Transform::RotateTeeth(1)).is_err());
    assert!(
        transform(&d, Transform::RotateTeeth(6))
            .unwrap()
            .document
            .is_valid()
    );
}
#[test]
fn rotated_then_anisotropic_rough_keeps_valid_normals_and_vertex_references() {
    let d = transform(&Document::default(), Transform::RotateTeeth(7))
        .unwrap()
        .document;
    let c = transform(&d, Transform::Axes([1.4, 0.8, 1.2]))
        .unwrap()
        .document;
    close_geometry(&d, &c, |v| Vec3::new(v.x * 1.4, v.y * 0.8, v.z * 1.2));
    assert!((c.solid.volume() - c.rough_volume()).abs() < 1e-9);
    for (_, v) in c.vertex_refs(0) {
        c.resolve_meet(&Meet {
            stage: 0,
            target: MeetTarget::Vertex(v),
        })
        .unwrap();
    }
    assert!(c.view_extent() > 0.);
    let mut cut = c.working_copy();
    cut.commit(CutSpec {
        offset: 0.7,
        ..Default::default()
    })
    .unwrap();
    cut.solid.validate_closed().unwrap();
}
#[test]
fn construction_reordering_retains_invalid_links_while_instruction_order_is_unchanged() {
    let mut d = design();
    let original = persistence::encode(&d).unwrap();
    let instructions = d.instruction_order.clone();
    let mut order = d.tiers.iter().map(|t| t.id).collect::<Vec<_>>();
    order.swap(0, 1);
    d.reorder_construction(order).unwrap();
    assert!(!d.is_valid());
    assert!(!d.tiers[0].meets.is_empty());
    assert_eq!(d.instruction_order, instructions);
    d.undo();
    assert_eq!(persistence::encode(&d).unwrap(), original);
}
