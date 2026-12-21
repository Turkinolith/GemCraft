use gemcraft::{
    geometry::{CutSpec, Side},
    parametric::{Document, EdgePosition, MM_PER_UNIT, Meet, MeetTarget},
    persistence,
};

fn cut(side: Side, angle: f64, offset: f64) -> CutSpec {
    CutSpec {
        side,
        angle,
        offset,
        ..Default::default()
    }
}
fn vertical_meet(d: &Document, stage: u64, fraction: f64) -> Meet {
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
fn setup() -> Document {
    let mut d = Document::default();
    d.commit(cut(Side::Crown, 90.0, 0.8)).unwrap();
    d
}
fn edit(d: &mut Document, id: u64, s: CutSpec, meets: Vec<Meet>, manual: bool) {
    let teeth = d
        .tiers
        .iter()
        .find(|t| t.id == id)
        .unwrap()
        .facets
        .iter()
        .map(|f| f.tooth)
        .collect::<Vec<_>>();
    let draft = d.edit_candidate(id, s, &teeth, meets, manual).unwrap();
    d.apply_candidate(draft);
}
#[test]
fn initial_rough_has_physical_millimeter_dimensions() {
    let d = Document::default();
    assert_eq!(d.rough_mm, [10.0; 3]);
    assert!((d.solid.volume() * MM_PER_UNIT.powi(3) - 1000.0).abs() < 1e-10);
}
#[test]
fn upstream_edit_updates_depth_but_keeps_chosen_angle_and_stable_targets() {
    let mut d = setup();
    let parent = d.tiers[0].id;
    let meet = vertical_meet(&d, parent, 0.35);
    d.commit_meets(cut(Side::Pavilion, 43.0, 1.75), vec![meet.clone()], false)
        .unwrap();
    let child = d.tiers[1].id;
    let old = d.tiers[1].spec.offset;
    let mut spec = d.tiers[0].spec;
    spec.offset = 0.7;
    edit(&mut d, parent, spec, vec![], false);
    assert!(d.is_valid());
    assert_eq!(d.tiers[1].id, child);
    assert_eq!(d.tiers[1].spec.angle, 43.0);
    assert_eq!(d.tiers[1].meets[0], meet);
    assert!((d.tiers[1].spec.offset - old).abs() > 0.01);
    let target = d.resolve_meet(&meet).unwrap();
    assert!((d.tiers[1].planes[0].normal.dot(target) - d.tiers[1].spec.offset).abs() < 1e-10);
}
#[test]
fn crown_can_depend_on_girdle_before_later_pavilion_cuts() {
    let mut d = setup();
    let root = d.tiers[0].id;
    d.commit_meets(
        cut(Side::Pavilion, 43.0, 1.75),
        vec![vertical_meet(&d, root, 0.35)],
        false,
    )
    .unwrap();
    d.commit_meets(
        cut(Side::Crown, 32.0, 1.75),
        vec![vertical_meet(&d, root, 0.75)],
        false,
    )
    .unwrap();
    assert!(d.is_valid());
    assert_eq!(d.tiers[2].meets[0].stage, root);
    d.solid.validate_closed().unwrap();
}
#[test]
fn incompatible_meets_remain_invalid_and_are_undoable() {
    let mut d = setup();
    let meet = vertical_meet(&d, d.tiers[0].id, 0.35);
    d.commit_meets(cut(Side::Pavilion, 43.0, 1.75), vec![meet.clone()], false)
        .unwrap();
    let id = d.tiers[1].id;
    let mut s = d.tiers[1].spec;
    s.offset += 0.2;
    edit(&mut d, id, s, vec![meet.clone()], true);
    assert_eq!(d.invalid_count(), 1);
    assert!(d.tiers[1].error.as_ref().unwrap().contains("Manual depth"));
    assert_eq!(d.tiers[1].meets, vec![meet]);
    assert!(d.undo());
    assert!(d.is_valid());
    assert!(d.redo());
    assert!(!d.is_valid());
}
#[test]
fn two_inconsistent_meets_do_not_silently_change_the_angle() {
    let mut d = setup();
    let stage = d.tiers[0].id;
    let a = vertical_meet(&d, stage, 0.25);
    let b = vertical_meet(&d, stage, 0.75);
    assert!(
        d.commit_meets(cut(Side::Pavilion, 43.0, 1.75), vec![a, b], false)
            .is_err()
    );
    assert_eq!(d.tiers.len(), 1);
}
#[test]
fn deleted_targets_stay_invalid_if_no_valid_predecessor_exists() {
    let mut d = setup();
    let root = d.tiers[0].id;
    let meet = vertical_meet(&d, root, 0.35);
    d.commit_meets(cut(Side::Pavilion, 43.0, 1.75), vec![meet.clone()], false)
        .unwrap();
    d.delete_tier(root).unwrap();
    assert_eq!(d.tiers.len(), 1);
    assert!(d.tiers[0].error.is_some());
    assert_eq!(d.tiers[0].meets[0], meet);
    d.undo();
    assert!(d.is_valid());
    assert_eq!(d.tiers.len(), 2);
}
#[test]
fn physical_edge_distances_follow_the_selected_endpoint() {
    let d = setup();
    let stage = d.tiers[0].id;
    let mut meet = vertical_meet(&d, stage, 0.25);
    let fractional = d.resolve_meet(&meet).unwrap();
    if let MeetTarget::Edge { position, .. } = &mut meet.target {
        *position = EdgePosition::Millimeters(2.5);
    }
    assert!((d.resolve_meet(&meet).unwrap() - fractional).length() < 1e-10);
}
#[test]
fn native_round_trip_keeps_links_and_invalid_records_but_not_history() {
    let mut d = setup();
    let meet = vertical_meet(&d, d.tiers[0].id, 0.35);
    d.commit_meets(cut(Side::Pavilion, 43.0, 1.75), vec![meet], false)
        .unwrap();
    let bytes = persistence::encode(&d).unwrap();
    let text = std::str::from_utf8(&bytes).unwrap();
    assert!(text.contains("depth_mm"));
    let mut reopened = persistence::decode(&bytes).unwrap();
    assert_eq!(d.tiers[1].meets, reopened.tiers[1].meets);
    assert!(!reopened.can_undo());
    let id = reopened.tiers[0].id;
    let mut spec = reopened.tiers[0].spec;
    spec.offset = 0.7;
    edit(&mut reopened, id, spec, vec![], false);
    assert!(reopened.is_valid());
    let child = reopened.tiers[1].id;
    let mut s = reopened.tiers[1].spec;
    s.offset += 0.1;
    let meets = reopened.tiers[1].meets.clone();
    edit(&mut reopened, child, s, meets, true);
    let invalid = persistence::decode(&persistence::encode(&reopened).unwrap()).unwrap();
    assert!(!invalid.is_valid());
    assert!(!invalid.tiers[1].meets.is_empty());
}
#[test]
fn shallower_edit_regrows_material_from_authoritative_rough() {
    let mut d = setup();
    let before = d.solid.volume();
    let id = d.tiers[0].id;
    let mut s = d.tiers[0].spec;
    s.offset = 0.9;
    edit(&mut d, id, s, vec![], false);
    assert!(d.solid.volume() > before);
    d.solid.validate_closed().unwrap();
    d.undo();
    assert!((d.solid.volume() - before).abs() < 1e-12);
}
#[test]
fn stable_reference_rejects_a_point_that_is_not_an_existing_vertex() {
    let d = Document::default();
    let (_, v) = d.vertex_refs(0)[0].clone();
    let target = Meet {
        stage: 0,
        target: MeetTarget::Vertex(v),
    };
    let p = d.resolve_meet(&target).unwrap();
    assert!(p.finite());
    assert_eq!(p.x.abs(), 1.0);
    let mut broken = target;
    if let MeetTarget::Vertex(v) = &mut broken.target {
        v.faces[1] = v.faces[0];
    }
    assert!(d.resolve_meet(&broken).is_err());
}
#[test]
fn malformed_or_future_native_files_do_not_enter_the_document() {
    let d = setup();
    let mut v: serde_json::Value =
        serde_json::from_slice(&persistence::encode(&d).unwrap()).unwrap();
    v["version"] = 7.into();
    assert!(persistence::decode(&serde_json::to_vec(&v).unwrap()).is_err());
    v["version"] = 1.into();
    v["design"]["tiers"][0]["facets"][0]["id"] = v["design"]["tiers"][0]["id"].clone();
    assert!(persistence::decode(&serde_json::to_vec(&v).unwrap()).is_err());
}
#[test]
fn replacing_a_native_file_keeps_the_previous_save_as_backup() {
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tmp")
        .join(format!("save-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("design.gemcraft");
    let mut d = setup();
    persistence::save(&path, &d).unwrap();
    let old = std::fs::read(&path).unwrap();
    d.commit(cut(Side::Crown, 0.0, 0.8)).unwrap();
    persistence::save(&path, &d).unwrap();
    assert_eq!(std::fs::read(persistence::backup_path(&path)).unwrap(), old);
    assert_eq!(persistence::load(&path).unwrap().tiers.len(), 2);
    std::fs::remove_file(&path).unwrap();
    std::fs::remove_file(persistence::backup_path(&path)).unwrap();
    std::fs::remove_dir(&dir).unwrap();
}

#[test]
fn independence_preserves_geometry_links_and_facet_ids() {
    let mut d = setup();
    let meet = vertical_meet(&d, d.tiers[0].id, 0.35);
    d.commit_meets(cut(Side::Pavilion, 43.0, 1.75), vec![meet], false)
        .unwrap();
    let before = persistence::encode(&d).unwrap();
    let volume = d.solid.volume();
    let tier = d.tiers[1].id;
    let facet = d.tiers[1].facets[0].id;
    let independent = d.split_facet(tier, facet).unwrap();
    assert!(d.is_valid(), "{:?}", d.tiers);
    assert!((d.solid.volume() - volume).abs() < 1e-10);
    assert_eq!(d.tiers[2].id, independent);
    assert_eq!(d.tiers[2].facets[0].id, facet);
    assert_eq!(d.tiers[1].spec.index, d.tiers[1].facets[0].tooth);
    assert_eq!(d.tiers[1].meets.len(), 1);
    assert_eq!(d.tiers[2].meets.len(), 1);
    d.solid.validate_closed().unwrap();
    d.undo();
    assert_eq!(persistence::encode(&d).unwrap(), before);
    d.redo();
    assert!(d.is_valid());
}

#[test]
fn explicit_tooth_reorder_and_removal_do_not_reassign_facet_identity() {
    let d = setup();
    let original = &d.tiers[0];
    let teeth: Vec<_> = original.facets.iter().rev().map(|f| f.tooth).collect();
    let draft = d
        .edit_candidate(original.id, original.spec, &teeth, vec![], false)
        .unwrap();
    for facet in &draft.tiers[0].facets {
        assert_eq!(
            facet.id,
            original
                .facets
                .iter()
                .find(|f| f.tooth == facet.tooth)
                .unwrap()
                .id
        );
    }
    let mut teeth: Vec<_> = original.facets.iter().map(|f| f.tooth).collect();
    teeth[1] += 1;
    let draft = d
        .edit_candidate(original.id, original.spec, &teeth, vec![], false)
        .unwrap();
    assert_ne!(draft.tiers[0].facets[1].id, original.facets[1].id);
    assert_eq!(draft.tiers[0].facets[2].id, original.facets[2].id);
    let mut cyclic: Vec<_> = original.facets.iter().map(|f| f.tooth).collect();
    cyclic.rotate_left(1);
    let reordered = d
        .edit_candidate(original.id, original.spec, &cyclic, vec![], false)
        .unwrap();
    assert_eq!(reordered.tiers[0].facets[0].id, original.facets[1].id);
    let rotated = d
        .edit_rotated_candidate(original.id, original.spec, &cyclic, vec![], false)
        .unwrap();
    assert_eq!(rotated.tiers[0].facets[0].id, original.facets[0].id);
}

#[test]
fn deleting_parent_reparents_to_construction_predecessor_not_instruction_predecessor() {
    let mut d = setup();
    let previous = d.tiers[0].id;
    d.commit(cut(Side::Crown, 90.0, 0.7)).unwrap();
    let deleted = d.tiers[1].id;
    let meet = vertical_meet(&d, deleted, 0.35);
    d.commit_meets(cut(Side::Pavilion, 43.0, 1.75), vec![meet], false)
        .unwrap();
    let mut a = d.authoring();
    a.instruction_order.reverse();
    let mut d = Document::from_authoring(a).unwrap();
    let before = persistence::encode(&d).unwrap();
    d.delete_tier(deleted).unwrap();
    assert!(d.is_valid(), "{:?}", d.tiers);
    assert_eq!(d.tiers[1].meets[0].stage, previous);
    let p = d.resolve_meet(&d.tiers[1].meets[0]).unwrap();
    assert!((d.tiers[1].planes[0].normal.dot(p) - d.tiers[1].spec.offset).abs() < 1e-10);
    d.undo();
    assert_eq!(persistence::encode(&d).unwrap(), before);
}

#[test]
fn rough_edit_keeps_absolute_distance_and_recomputes_relative_position() {
    let mut d = setup();
    let relative = vertical_meet(&d, d.tiers[0].id, 0.25);
    let mut absolute = relative.clone();
    if let MeetTarget::Edge { position, .. } = &mut absolute.target {
        *position = EdgePosition::Millimeters(2.5);
    }
    d.set_rough([10.0, 10.0, 20.0]).unwrap();
    let r = d.resolve_meet(&relative).unwrap();
    let a = d.resolve_meet(&absolute).unwrap();
    assert!((r.z - a.z).abs() > 0.4);
    assert!(d.is_valid());
}

#[test]
fn cyclic_edit_retains_invalid_source_and_propagates_to_dependents() {
    let mut d = setup();
    let parent = d.tiers[0].id;
    d.commit_meets(
        cut(Side::Pavilion, 43.0, 1.75),
        vec![vertical_meet(&d, parent, 0.35)],
        false,
    )
    .unwrap();
    let mut bad = d.tiers[1].meets[0].clone();
    bad.stage = d.tiers[1].id;
    let spec = d.tiers[0].spec;
    edit(&mut d, parent, spec, vec![bad.clone()], false);
    assert_eq!(d.invalid_count(), 2);
    assert_eq!(d.tiers[0].meets, vec![bad]);
    assert!(d.tiers[0].error.as_ref().unwrap().contains("cycle"));
    d.undo();
    assert!(d.is_valid());
}

#[test]
#[cfg(windows)]
fn failed_replacement_preserves_the_existing_native_file() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tmp")
        .join(format!("locked-save-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("design.gemcraft");
    let mut d = setup();
    persistence::save(&path, &d).unwrap();
    let old = std::fs::read(&path).unwrap();
    let lock = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&path)
        .unwrap();
    d.commit(cut(Side::Crown, 0.0, 0.8)).unwrap();
    assert!(persistence::save(&path, &d).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), old);
    drop(lock);
    for file in std::fs::read_dir(&dir).unwrap() {
        std::fs::remove_file(file.unwrap().path()).unwrap();
    }
    std::fs::remove_dir(&dir).unwrap();
}

#[test]
fn three_construction_levels_propagate_after_reopen_and_undo_atomically() {
    let mut d = setup();
    let root = d.tiers[0].id;
    d.commit_meets(
        cut(Side::Pavilion, 43.0, 1.75),
        vec![vertical_meet(&d, root, 0.35)],
        false,
    )
    .unwrap();
    let middle = d.tiers[1].id;
    d.commit_meets(
        cut(Side::Crown, 32.0, 1.75),
        vec![vertical_meet(&d, middle, 0.75)],
        false,
    )
    .unwrap();
    let mut d = persistence::decode(&persistence::encode(&d).unwrap()).unwrap();
    let before = persistence::encode(&d).unwrap();
    let offsets: Vec<_> = d.tiers.iter().map(|t| t.spec.offset).collect();
    let mut s = d.tiers[0].spec;
    s.offset = 0.7;
    edit(&mut d, root, s, vec![], false);
    assert!(d.is_valid(), "{:?}", d.tiers);
    for (tier, old) in d.tiers.iter().zip(offsets) {
        assert!((tier.spec.offset - old).abs() > 1e-4);
        for meet in &tier.meets {
            let p = d.resolve_meet(meet).unwrap();
            assert!((tier.planes[0].normal.dot(p) - tier.spec.offset).abs() < 1e-10);
        }
    }
    assert_eq!(d.tiers[1].spec.angle, 43.0);
    assert_eq!(d.tiers[2].spec.angle, 32.0);
    d.undo();
    assert_eq!(persistence::encode(&d).unwrap(), before);
    d.redo();
    assert!(d.is_valid());
}

#[test]
fn two_consistent_meets_constrain_one_depth_at_a_non_axis_index() {
    let mut d = setup();
    let stage = d.tiers[0].id;
    let target = vertical_meet(&d, stage, 0.35);
    let mut s = cut(Side::Pavilion, 43.0, 1.75);
    s.index = 12;
    // At index 12 (45 degrees azimuth), mirrored vertical edges give
    // independent points on the same cut plane.
    let p = d.resolve_meet(&target).unwrap();
    let (_, _, a, b) = d
        .edge_refs(stage)
        .into_iter()
        .find(|(a, b, _, _)| {
            (a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9 && a.x < 0.0 && a.y < 0.0
        })
        .unwrap();
    let second = Meet {
        stage,
        target: MeetTarget::Edge {
            a,
            b,
            position: EdgePosition::Fraction(0.35),
        },
    };
    let q = d.resolve_meet(&second).unwrap();
    // The opposite corner is not generally co-planar: use a single facet's
    // normal perpendicular to the separation of these two distinct targets.
    s.index = 36;
    s.symmetry = 1;
    assert!((s.planes(0).unwrap()[0].normal.dot(p - q)).abs() < 1e-9);
    d.commit_meets(s, vec![target, second], false).unwrap();
    assert!(d.is_valid());
    assert_eq!(d.tiers[1].spec.angle, 43.0);
    assert_eq!(d.tiers[1].facets[0].tooth, 36);
}
#[test]
fn several_finish_changes_are_one_undo_step() {
    let mut d = gemcraft::optimizer::demo().working_copy();
    let crown = d.tiers[2].id;
    let facets: Vec<u64> = d.tiers[2].facets.iter().map(|f| f.id).collect();
    let changes = [(crown, facets[0], true), (crown, facets[3], true)];
    assert_eq!(d.set_finishes(&changes).unwrap(), 2);
    assert_eq!(d.solid.faces.iter().filter(|f| f.frosted).count(), 2);
    // Already frosted: nothing changes and no undo step is added.
    assert_eq!(d.set_finishes(&changes).unwrap(), 0);
    assert!(d.undo());
    assert!(d.solid.faces.iter().all(|f| !f.frosted));
    assert!(d.set_finishes(&[(crown, 999_999, true)]).is_err());
}
