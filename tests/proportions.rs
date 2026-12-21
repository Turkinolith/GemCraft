use gemcraft::{
    geometry::{CutSpec, Side, Vec3},
    optimizer::{self, Ratios},
    parametric::{Document, EdgePosition, MM_PER_UNIT, Meet, MeetTarget},
    persistence, proportions,
};

fn fixture(symmetry: u32, linked: bool, absolute: bool) -> Document {
    let mut d = Document::default();
    d.commit(CutSpec {
        angle: 90.,
        offset: 0.8,
        symmetry,
        ..Default::default()
    })
    .unwrap();
    let stage = d.tiers[0].id;
    for (side, angle, offset) in [(Side::Pavilion, 42., 0.6), (Side::Crown, 36., 0.55)] {
        let spec = CutSpec {
            side,
            angle,
            offset,
            symmetry,
            ..Default::default()
        };
        if linked {
            let (p, q, a, b) = d
                .edge_refs(stage)
                .into_iter()
                .find(|(p, q, _, _)| {
                    (p.x - q.x).abs() < 1e-8 && (p.y - q.y).abs() < 1e-8 && (p.y - 0.8).abs() < 1e-8
                })
                .unwrap();
            let n = spec.planes(0).unwrap()[0].normal;
            let z = (offset - n.x * p.x - n.y * p.y) / n.z;
            let t = (z - p.z) / (q.z - p.z);
            let position = if absolute {
                EdgePosition::Millimeters(t * (q - p).length() * MM_PER_UNIT)
            } else {
                EdgePosition::Fraction(t)
            };
            d.commit_meets(
                spec,
                vec![Meet {
                    stage,
                    target: MeetTarget::Edge { a, b, position },
                }],
                false,
            )
            .unwrap();
        } else {
            d.commit(spec).unwrap();
        }
    }
    d.commit(CutSpec {
        side: Side::Crown,
        angle: 0.,
        offset: 0.4,
        symmetry: 1,
        ..Default::default()
    })
    .unwrap();
    d.working_copy()
}
fn mapped(p: Vec3, b: optimizer::GirdleBand, target: f64) -> Vec3 {
    let mid = (b.top + b.bottom) / 2.;
    Vec3::new(
        p.x,
        p.y,
        if p.z > b.top {
            p.z + (target - (b.top - b.bottom)) / 2.
        } else if p.z < b.bottom {
            p.z - (target - (b.top - b.bottom)) / 2.
        } else {
            mid + (p.z - mid) * target / (b.top - b.bottom)
        },
    )
}
#[test]
fn girdle_resize_changes_only_band_and_exact_side_translations_with_full_precision() {
    for symmetry in [4, 8] {
        let mut d = fixture(symmetry, false, false);
        let before = optimizer::source_key(&d);
        let band = optimizer::girdle_band(&d).unwrap();
        let width = proportions::width(&d);
        for percent in [0.2, 3.116176877049387, 20.] {
            let c = proportions::resize_girdle(&d, percent).unwrap().document;
            let target = width * percent / 100.;
            assert!((proportions::girdle_percent(&c).unwrap() - percent).abs() < 1e-10);
            assert_eq!(c.rough_mm, d.rough_mm);
            assert_eq!(c.rough_frame, d.rough_frame);
            assert_eq!(c.material(), d.material());
            assert_eq!(c.instruction_order, d.instruction_order);
            assert_eq!(c.solid.faces.len(), d.solid.faces.len());
            for (a, b) in d.tiers.iter().zip(&c.tiers) {
                assert_eq!(a.spec.angle, b.spec.angle);
                assert_eq!(a.facets, b.facets);
            }
            let vertices = c.solid.vertices();
            for p in d.solid.vertices() {
                assert!(
                    vertices
                        .iter()
                        .any(|q| (*q - mapped(p, band, target)).length() < 1e-7)
                );
            }
            let encoded = persistence::encode(&c).unwrap();
            let restored = persistence::decode(&encoded).unwrap();
            assert!((restored.solid.volume() - c.solid.volume()).abs() < 1e-9);
            assert_eq!(optimizer::source_key(&d), before);
        }
        let c = proportions::resize_girdle(&d, 3.1).unwrap().document;
        d.apply_candidate(c);
        assert!(d.undo());
        assert_eq!(optimizer::source_key(&d), before);
        assert!(!d.can_undo());
        assert!(d.redo());
    }
}
#[test]
fn fractional_and_absolute_meets_follow_resized_rims_without_losing_references() {
    for absolute in [false, true] {
        let d = fixture(8, true, absolute);
        let c = proportions::resize_girdle(&d, 3.116176877049387)
            .unwrap()
            .document;
        assert!(c.is_valid());
        for (before, after) in d.tiers.iter().zip(&c.tiers) {
            assert_eq!(before.facets, after.facets);
            for (old, new) in before.meets.iter().zip(&after.meets) {
                assert_eq!(old.stage, new.stage);
                let (MeetTarget::Edge { a, b, .. }, MeetTarget::Edge { a: na, b: nb, .. }) =
                    (&old.target, &new.target)
                else {
                    panic!()
                };
                assert_eq!(a, na);
                assert_eq!(b, nb);
                let point = c.resolve_meet(new).unwrap();
                let plane = after.planes[0];
                assert!((plane.normal.dot(point) - plane.offset).abs() < 1e-8);
            }
        }
        assert_ne!(d.tiers[1].meets, c.tiers[1].meets);
    }
}
#[test]
fn bad_targets_and_nonlevel_designs_are_refused_without_changing_source() {
    let d = fixture(8, false, false);
    let key = optimizer::source_key(&d);
    for p in [0., -1., 20.1, f64::NAN, f64::INFINITY] {
        assert!(proportions::resize_girdle(&d, p).is_err());
    }
    let mut a = d.authoring();
    for f in &mut a.tiers[2].facets {
        f.tooth = (f.tooth + 6) % 96;
    }
    let wavy = Document::from_authoring(a).unwrap();
    assert!(proportions::resize_girdle(&wavy, 3.).is_err());
    assert!(proportions::resize_girdle(&Document::default(), 3.).is_err());
    assert_eq!(optimizer::source_key(&d), key);
}
#[test]
fn direct_tangent_edits_preserve_band_and_relationships_and_do_not_score_appearance() {
    let d = fixture(8, true, false);
    let key = optimizer::source_key(&d);
    let ratios = Ratios {
        pavilion: 0.95,
        crown: 1.1,
    };
    let c = proportions::tangent_ratios(&d, ratios).unwrap().document;
    let old = optimizer::girdle_band(&d).unwrap();
    let new = optimizer::girdle_band(&c).unwrap();
    assert!((old.bottom - new.bottom).abs() < 1e-9 && (old.top - new.top).abs() < 1e-9);
    for (a, b) in d.tiers.iter().zip(&c.tiers) {
        assert_eq!(a.facets, b.facets);
        if a.spec.angle > 0. && a.spec.angle < 90. {
            let ratio = if a.spec.side == Side::Pavilion {
                ratios.pavilion
            } else {
                ratios.crown
            };
            assert!(
                (b.spec.angle.to_radians().tan() - a.spec.angle.to_radians().tan() * ratio).abs()
                    < 1e-10
            );
        }
    }
    assert_eq!(optimizer::source_key(&d), key);
}
