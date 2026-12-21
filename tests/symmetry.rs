use gemcraft::{
    geometry::{CutSpec, Side},
    parametric::Document,
    persistence,
    symmetry::{Input, PendingCut, solve},
};
use std::sync::atomic::{AtomicBool, AtomicUsize};
fn design(second_index: u32, second_depth: f64) -> Document {
    let mut d = Document::default();
    d.commit(CutSpec {
        angle: 45.0,
        offset: 0.7065,
        index: 0,
        symmetry: 4,
        ..Default::default()
    })
    .unwrap();
    d.commit(CutSpec {
        angle: 45.0,
        offset: second_depth,
        index: second_index,
        symmetry: 4,
        ..Default::default()
    })
    .unwrap();
    d
}
fn pending() -> PendingCut {
    PendingCut {
        spec: CutSpec {
            angle: 90.0,
            offset: 0.90346,
            symmetry: 8,
            ..Default::default()
        },
        meets: vec![],
        override_depth: false,
    }
}
fn check(d: &Document) -> gemcraft::symmetry::Report {
    solve(
        Input {
            base: d.working_copy(),
            pending: Some(pending()),
            girdle_id: None,
            side: Side::Pavilion,
            order: 8,
            tolerance_mm: 0.001,
        },
        &AtomicBool::new(false),
        &AtomicUsize::new(0),
    )
    .unwrap()
}
#[test]
fn one_tooth_phase_error_is_detected_and_repaired_without_changing_angles() {
    let d = design(13, 0.7065);
    let before = persistence::encode(&d).unwrap();
    let r = check(&d);
    assert!(
        r.original.deviation_mm > 0.01,
        "{}",
        r.original.deviation_mm
    );
    let p = &r.proposals[0];
    assert!(p.measure.deviation_mm < 1e-8);
    assert_eq!(p.shift.abs(), 1);
    assert_eq!(p.depth_change_mm, 0.0);
    assert_eq!(p.changes[0].tier_id, d.tiers[1].id);
    assert_eq!(p.changes[0].old_teeth, vec![13, 37, 61, 85]);
    assert_eq!(p.changes[0].new_teeth, vec![12, 36, 60, 84]);
    for (a, b) in d.tiers.iter().zip(&p.repaired.tiers) {
        assert_eq!(a.spec.angle, b.spec.angle);
        assert_eq!(a.spec.gear, b.spec.gear);
        assert_eq!(
            a.facets.iter().map(|f| f.id).collect::<Vec<_>>(),
            b.facets.iter().map(|f| f.id).collect::<Vec<_>>()
        );
    }
    assert_eq!(before, persistence::encode(&d).unwrap());
    assert_eq!(
        p.repaired.tiers.len(),
        2,
        "Pending girdle must not be committed by a repair"
    );
}
#[test]
fn already_eightfold_seam_needs_no_repair() {
    let r = check(&design(12, 0.7065));
    assert!(r.original.deviation_mm < 1e-8);
    assert!(r.proposals.is_empty());
    assert_eq!(r.trials, 0);
}
#[test]
fn depth_only_mismatch_can_be_repaired_with_angles_and_indices_locked() {
    let r = check(&design(12, 0.7165));
    assert!(r.original.deviation_mm > 0.005);
    let p = &r.proposals[0];
    assert!(p.measure.deviation_mm < 1e-8);
    assert_eq!(p.shift, 0);
    assert!(p.depth_change_mm.abs() > 0.01);
    assert_eq!(p.changes[0].old_teeth, p.changes[0].new_teeth);
    assert_eq!(p.changes[0].angle, 45.0);
}
#[test]
fn requested_fourfold_symmetry_preserves_the_intentional_uneven_eightfold_pattern() {
    let d = design(13, 0.7065);
    let r = solve(
        Input {
            base: d.working_copy(),
            pending: Some(pending()),
            girdle_id: None,
            side: Side::Pavilion,
            order: 4,
            tolerance_mm: 0.001,
        },
        &AtomicBool::new(false),
        &AtomicUsize::new(0),
    )
    .unwrap();
    assert!(r.original.deviation_mm < 1e-8);
    assert!(r.proposals.is_empty());
}
#[test]
fn applying_one_proposal_is_one_undo_step_and_keeps_pending_cut_separate() {
    let mut d = design(13, 0.7065);
    let original = persistence::encode(&d).unwrap();
    let r = check(&d);
    d.apply_candidate(r.proposals[0].repaired.working_copy());
    assert!(check(&d).original.deviation_mm < 1e-8);
    d.undo();
    assert_eq!(original, persistence::encode(&d).unwrap());
    d.redo();
    assert!(check(&d).original.deviation_mm < 1e-8);
}
#[test]
fn missing_girdle_bad_gear_and_cancellation_are_explicit() {
    let d = design(13, 0.7065);
    let input = || Input {
        base: d.working_copy(),
        pending: None,
        girdle_id: None,
        side: Side::Pavilion,
        order: 8,
        tolerance_mm: 0.001,
    };
    assert!(
        solve(input(), &AtomicBool::new(false), &AtomicUsize::new(0))
            .unwrap_err()
            .contains("girdle")
    );
    let mut i = input();
    i.pending = Some(pending());
    i.order = 5;
    assert!(
        solve(i, &AtomicBool::new(false), &AtomicUsize::new(0))
            .unwrap_err()
            .contains("whole teeth")
    );
    let mut i = input();
    i.pending = Some(pending());
    assert!(
        solve(i, &AtomicBool::new(true), &AtomicUsize::new(0))
            .unwrap_err()
            .contains("cancelled")
    );
}

#[test]
fn asymmetric_crown_does_not_fail_a_symmetric_pavilion_seam_check() {
    let mut d = design(12, 0.7065);
    d.commit(pending().spec).unwrap();
    d.commit(CutSpec {
        side: Side::Crown,
        angle: 35.0,
        offset: 0.8,
        index: 5,
        symmetry: 1,
        ..Default::default()
    })
    .unwrap();
    let input = |side| Input {
        base: d.working_copy(),
        pending: None,
        girdle_id: None,
        side,
        order: 8,
        tolerance_mm: 0.001,
    };
    let p = solve(
        input(Side::Pavilion),
        &AtomicBool::new(false),
        &AtomicUsize::new(0),
    )
    .unwrap();
    assert!(p.original.deviation_mm < 1e-8);
    assert!(p.proposals.is_empty());
    let c = solve(
        input(Side::Crown),
        &AtomicBool::new(false),
        &AtomicUsize::new(0),
    )
    .unwrap();
    assert!(c.original.deviation_mm > 0.01);
}

#[test]
fn persistent_meets_are_preserved_and_driven_depth_is_not_silently_overridden() {
    use gemcraft::parametric::{EdgePosition, Meet, MeetTarget};
    let mut d = design(13, 0.7065);
    let phi = std::f64::consts::TAU * 13.0 / 96.0;
    let z = phi.sin() + phi.cos() - 0.7065 / 45.0_f64.to_radians().cos();
    let (_, _, a, b) = d
        .edge_refs(0)
        .into_iter()
        .find(|(a, b, _, _)| {
            (a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9 && a.x > 0.0 && a.y > 0.0
        })
        .unwrap();
    let meet = Meet {
        stage: 0,
        target: MeetTarget::Edge {
            a,
            b,
            position: EdgePosition::Fraction((z + 1.0) / 2.0),
        },
    };
    let tier = &d.tiers[1];
    let teeth = tier.facets.iter().map(|f| f.tooth).collect::<Vec<_>>();
    let candidate = d
        .edit_candidate(tier.id, tier.spec, &teeth, vec![meet.clone()], false)
        .unwrap();
    d.apply_candidate(candidate);
    assert!(d.is_valid());
    let r = check(&d);
    assert!(!r.proposals.is_empty());
    assert!(r.proposals[0].measure.deviation_mm < 0.001);
    for p in r.proposals {
        assert_eq!(p.repaired.tiers[1].meets, vec![meet.clone()]);
        assert!(!p.repaired.tiers[1].override_depth);
    }
}
