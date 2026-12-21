use gemcraft::{
    geometry::{CutSpec, Plane, Side, Solid, Vec3},
    parametric::Document,
};

fn cut(side: Side, angle: f64, offset: f64, symmetry: u32) -> CutSpec {
    CutSpec {
        side,
        angle,
        offset,
        symmetry,
        ..Default::default()
    }
}
fn near(a: f64, b: f64, tol: f64) {
    assert!((a - b).abs() < tol, "{a} != {b}");
}

#[test]
fn gear_remapping_snaps_to_the_nearest_real_tooth() {
    let mut spec = CutSpec {
        index: 12,
        offset: 1.0,
        ..Default::default()
    };
    spec.remap_gear(77).unwrap();
    assert_eq!(spec.index, 10);
    assert_eq!(spec.symmetry, 1);
    let before = spec;
    assert!(spec.remap_gear(0).is_err());
    assert_eq!(spec, before);
    for tooth in 0..=96 {
        let mut s = CutSpec {
            index: tooth,
            ..Default::default()
        };
        s.remap_gear(77).unwrap();
        let old = std::f64::consts::TAU * tooth as f64 / 96.0;
        let new = std::f64::consts::TAU * s.index as f64 / 77.0;
        let distance = |a: f64, b: f64| {
            ((a - b + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU)
                - std::f64::consts::PI)
                .abs()
        };
        let error = distance(old, new);
        assert!(error <= std::f64::consts::PI / 77.0 + 1e-12);
        for candidate in 0..77 {
            assert!(
                error <= distance(old, std::f64::consts::TAU * candidate as f64 / 77.0) + 1e-12
            );
        }
    }
}

#[test]
fn fractional_indices_cannot_enter_the_domain() {
    let mut value = serde_json::to_value(CutSpec::default()).unwrap();
    value["index"] = serde_json::json!(12.5);
    assert!(serde_json::from_value::<CutSpec>(value).is_err());
}

#[test]
fn initial_cube_is_closed_and_has_correct_volume() {
    let s = Solid::cube();
    assert_eq!(s.faces.len(), 6);
    assert_eq!(s.vertices().len(), 8);
    near(s.volume(), 8.0, 1e-12);
    s.validate_closed().unwrap();
}
#[test]
fn axial_half_cut_has_analytical_volume() {
    let s = Solid::cube()
        .clipped(Plane {
            normal: Vec3::new(0.0, 0.0, 1.0),
            offset: 0.0,
            tier: 0,
        })
        .unwrap();
    near(s.volume(), 4.0, 1e-12);
    assert_eq!(s.faces.len(), 6);
    s.validate_closed().unwrap();
}
#[test]
fn corner_tetrahedron_removal_matches_analytic_volume() {
    let root = 3f64.sqrt();
    let s = Solid::cube()
        .clipped(Plane {
            normal: Vec3::new(1.0, 1.0, 1.0) / root,
            offset: 2.0 / root,
            tier: 0,
        })
        .unwrap();
    near(s.volume(), 8.0 - 1.0 / 6.0, 1e-10);
    assert_eq!(s.faces.len(), 7);
    s.validate_closed().unwrap();
}
#[test]
fn fourfold_cut_is_symmetric_closed_and_one_history_step() {
    let mut d = Document::default();
    d.commit(cut(Side::Pavilion, 45.0, 1.0, 4)).unwrap();
    assert_eq!(d.tiers.len(), 1);
    assert_eq!(d.tiers[0].planes.len(), 4);
    d.solid.validate_closed().unwrap();
    for v in d.solid.vertices() {
        assert!(
            d.solid
                .vertices()
                .iter()
                .any(|q| q.near(Vec3::new(-v.y, v.x, v.z)))
        )
    }
    assert!(d.undo());
    near(d.solid.volume(), 8.0, 1e-12);
    assert!(!d.can_undo());
    assert!(d.redo());
    assert_eq!(d.tiers.len(), 1);
}
#[test]
fn preview_does_not_mutate_document_or_accumulate() {
    let d = Document::default();
    let a = d.preview(cut(Side::Pavilion, 43.0, 1.0, 4)).unwrap();
    let b = d.preview(cut(Side::Crown, 32.0, 0.9, 4)).unwrap();
    assert_ne!(a.solid, b.solid);
    assert!(d.tiers.is_empty());
    near(d.solid.volume(), 8.0, 1e-12);
    assert_eq!(a.solid, d.preview(a.spec).unwrap().solid);
}
#[test]
fn repeat_cut_is_no_op_and_does_not_add_history() {
    let mut d = Document::default();
    let s = cut(Side::Crown, 45.0, 1.0, 4);
    d.commit(s).unwrap();
    let before = d.solid.clone();
    assert!(d.commit(s).is_err());
    assert_eq!(before, d.solid);
    assert_eq!(d.tiers.len(), 1);
}
#[test]
fn whole_solid_removal_is_rejected_atomically() {
    let mut d = Document::default();
    let before = d.solid.clone();
    assert!(d.commit(cut(Side::Pavilion, 45.0, -1.75, 4)).is_err());
    assert_eq!(d.solid, before);
    assert!(!d.can_undo());
}
#[test]
fn tangent_and_missed_planes_do_not_modify_cube() {
    for offset in [1.0, 1.75] {
        let d = Document::default();
        assert!(d.preview(cut(Side::Crown, 0.0, offset, 1)).is_err());
        near(d.solid.volume(), 8.0, 1e-12);
    }
}
#[test]
fn invalid_values_do_not_enter_geometry() {
    for angle in [f64::NAN, f64::INFINITY, -1.0, 90.01] {
        assert!(
            Document::default()
                .preview(cut(Side::Crown, angle, 0.9, 4))
                .is_err()
        );
    }
    for offset in [f64::NAN, f64::INFINITY, -2.0, 2.0] {
        assert!(
            Document::default()
                .preview(cut(Side::Crown, 45.0, offset, 4))
                .is_err()
        );
    }
    let mut s = CutSpec {
        gear: 0,
        ..CutSpec::default()
    };
    assert!(s.planes(0).is_err());
    s.gear = 96;
    s.symmetry = 0;
    assert!(s.planes(0).is_err());
    s.symmetry = 4;
    s.index = 97;
    assert!(s.planes(0).is_err());
}
#[test]
fn hundredth_degree_edits_change_real_geometry() {
    let d = Document::default();
    let a = d.preview(cut(Side::Crown, 43.0, 1.0, 4)).unwrap();
    let b = d.preview(cut(Side::Crown, 43.01, 1.0, 4)).unwrap();
    assert!((a.solid.volume() - b.solid.volume()).abs() > 1e-7);
    assert_ne!(a.planes[0].normal, b.planes[0].normal);
    near(a.planes[0].normal.z.acos().to_degrees(), 43.0, 1e-12);
    near(b.planes[0].normal.z.acos().to_degrees(), 43.01, 1e-12);
}
#[test]
fn table_cut_ignores_symmetry_and_index() {
    let mut s = cut(Side::Crown, 0.0, 0.5, 8);
    s.index = 37;
    let p = s.planes(0).unwrap();
    assert_eq!(p.len(), 1);
    assert_eq!(p[0].normal, Vec3::new(0.0, 0.0, 1.0));
}
#[test]
fn zero_and_last_index_are_equivalent() {
    let mut a = cut(Side::Crown, 45.0, 1.0, 4);
    let p = a.planes(0).unwrap();
    a.index = 96;
    let q = a.planes(0).unwrap();
    for (a, b) in p.iter().zip(q) {
        assert!(a.normal.near(b.normal))
    }
}
#[test]
fn history_branch_and_gear_remap_preserve_physical_shape() {
    let mut d = Document::default();
    d.commit(cut(Side::Pavilion, 43.0, 1.0, 4)).unwrap();
    let first = d.solid.clone();
    d.commit(cut(Side::Crown, 32.0, 0.9, 4)).unwrap();
    let second = d.solid.clone();
    assert!(d.undo());
    assert_eq!(d.solid, first);
    assert!(d.redo());
    assert_eq!(d.solid, second);
    d.undo();
    d.change_gear(77).unwrap();
    assert_eq!(d.solid, first);
    assert!(!d.can_redo());
    d.undo();
    assert_eq!(d.gear, 96);
    d.redo();
    assert_eq!(d.gear, 77);
}
#[test]
fn reconstruction_from_authoritative_planes_matches_incremental() {
    let mut d = Document::default();
    for s in [
        cut(Side::Pavilion, 43.0, 0.8, 4),
        cut(Side::Crown, 32.0, 0.85, 4),
        cut(Side::Crown, 0.0, 0.7, 4),
    ] {
        d.commit(s).unwrap();
    }
    let rebuilt = Solid::from_planes(&d.planes()).unwrap();
    assert_eq!(d.solid, rebuilt);
    d.solid.validate_closed().unwrap();
}
#[test]
fn reverse_plane_order_preserves_solid_volume_and_vertices() {
    let mut d = Document::default();
    d.commit(cut(Side::Pavilion, 43.0, 0.8, 4)).unwrap();
    d.commit(cut(Side::Crown, 32.0, 0.85, 4)).unwrap();
    let mut p = d.planes();
    p.reverse();
    let b = Solid::from_planes(&p).unwrap();
    near(b.volume(), d.solid.volume(), 1e-10);
    for v in b.vertices() {
        assert!(d.solid.vertices().iter().any(|q| v.near(*q)))
    }
    b.validate_closed().unwrap();
}
#[test]
fn deterministic_sweep_stays_closed_and_monotonic() {
    for sym in [1, 2, 3, 4, 6, 8, 12, 16, 24, 32, 48, 96] {
        let mut d = Document::default();
        let mut prior = 8.0;
        for i in 0..8 {
            let angle = 20.0 + i as f64 * 8.0;
            let offset = 1.1 - i as f64 * 0.04;
            let s = cut(
                if i % 2 == 0 {
                    Side::Crown
                } else {
                    Side::Pavilion
                },
                angle,
                offset,
                sym,
            );
            if d.commit(s).is_ok() {
                d.solid.validate_closed().unwrap();
                let v = d.solid.volume();
                assert!(v < prior);
                prior = v;
                for vertex in d.solid.vertices() {
                    for p in d.planes() {
                        assert!(p.normal.dot(vertex) <= p.offset + 1e-7)
                    }
                }
            }
        }
    }
}
#[test]
fn symmetry_only_uses_whole_teeth_and_rejects_incompatible_groups() {
    let mut s = cut(Side::Crown, 45.0, 1.0, 5);
    s.gear = 96;
    assert!(s.indices().is_err());
    assert!(s.planes(0).is_err());
    assert!(Document::default().preview(s).is_err());
    s.gear = 120;
    let idx = s.indices().unwrap();
    assert_eq!(idx, vec![0, 24, 48, 72, 96]);
    let p = s.planes(0).unwrap();
    for i in 0..5 {
        near(
            p[i].normal.dot(p[(i + 1) % 5].normal),
            p[0].normal.dot(p[1].normal),
            1e-12,
        );
    }
}
#[test]
fn new_cube_clears_history() {
    let mut d = Document::default();
    d.commit(cut(Side::Crown, 45.0, 1.0, 4)).unwrap();
    d.change_gear(77).unwrap();
    d.new_block();
    assert_eq!(d.gear, 96);
    assert!(!d.can_undo());
    assert!(!d.can_redo());
    near(d.solid.volume(), 8.0, 1e-12);
}
