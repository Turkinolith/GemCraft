//! Exact, reviewed crown/pavilion tangent-ratio candidates. The original rough,
//! outline, girdle and authored integer indices are retained.
use crate::{
    geometry::{Side, Vec3},
    parametric::{Authoring, Document, EdgePosition, MM_PER_UNIT, Meet, MeetTarget},
    persistence,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ratios {
    pub pavilion: f64,
    pub crown: f64,
}
#[derive(Clone, Copy, Debug)]
pub struct GirdleBand {
    pub bottom: f64,
    pub top: f64,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridConfig {
    pub pavilion: [f64; 2],
    pub crown: [f64; 2],
    pub divisions: u32,
}
impl Default for GridConfig {
    fn default() -> Self {
        Self {
            pavilion: [0.8, 1.2],
            crown: [0.8, 1.2],
            divisions: 5,
        }
    }
}
impl GridConfig {
    pub fn validate(self) -> Result<(), String> {
        if !(3..=12).contains(&self.divisions)
            || [self.pavilion, self.crown].iter().any(|r| {
                r.iter().any(|v| !v.is_finite() || !(0.5..=2.).contains(v))
                    || r[1] - r[0] < 0.01 - 1e-10
            })
        {
            return Err("Ranges must be within 50–200%, at least one percentage point wide; use 3–12 divisions.".into());
        }
        Ok(())
    }
    pub fn ratios(self, index: usize) -> Ratios {
        let n = self.divisions as usize;
        let t = |a: [f64; 2], i: usize| a[0] + (a[1] - a[0]) * i as f64 / (n - 1) as f64;
        Ratios {
            pavilion: t(self.pavilion, index % n),
            crown: t(self.crown, n - 1 - index / n),
        }
    }
    pub fn narrow(self, a: usize, b: usize) -> Self {
        let x = self.ratios(a);
        let y = self.ratios(b);
        let mut next = self;
        for (r, old) in [
            (
                [x.pavilion.min(y.pavilion), x.pavilion.max(y.pavilion)],
                &mut next.pavilion,
            ),
            (
                [x.crown.min(y.crown), x.crown.max(y.crown)],
                &mut next.crown,
            ),
        ] {
            if r[1] - r[0] >= 0.01 - 1e-10 {
                *old = r;
            }
        }
        next
    }
}
pub fn source_key(doc: &Document) -> Vec<u8> {
    persistence::encode(doc).unwrap_or_default()
}
pub fn girdle_band(doc: &Document) -> Result<GirdleBand, String> {
    if !doc.is_valid() || doc.tiers.is_empty() {
        return Err("A valid finished design is required.".into());
    }
    if doc.has_source_geometry() {
        return Err(
            "Review and convert preserved source directions to editable integer-index tiers first."
                .into(),
        );
    }
    if doc.solid.faces.len() > 512 || doc.tiers.len() > 128 {
        return Err(
            "This optimizer increment supports up to 512 visible faces and 128 tiers.".into(),
        );
    }
    let tol = doc.view_extent() * 1e-7;
    let mut band: Option<GirdleBand> = None;
    let mut vertical = 0;
    for f in &doc.solid.faces {
        if f.normal.z.abs() < 1e-8 {
            vertical += 1;
            let lo = f.vertices.iter().map(|p| p.z).fold(f64::INFINITY, f64::min);
            let hi = f
                .vertices
                .iter()
                .map(|p| p.z)
                .fold(f64::NEG_INFINITY, f64::max);
            if hi - lo <= tol
                || f.vertices
                    .iter()
                    .any(|p| (p.z - lo).abs() > tol && (p.z - hi).abs() > tol)
            {
                return Err("Tangent ratios currently require a continuous girdle with flat upper and lower rims.".into());
            }
            if let Some(b) = band {
                if (b.bottom - lo).abs() > tol || (b.top - hi).abs() > tol {
                    return Err("Girdle rims are not level. This increment cannot preserve that girdle exactly.".into());
                }
            } else {
                band = Some(GirdleBand {
                    bottom: lo,
                    top: hi,
                });
            }
        }
    }
    let b = band
        .filter(|_| vertical >= 3)
        .ok_or("A continuous, finite-height vertical girdle is required.")?;
    let (mut crown, mut pavilion) = (false, false);
    for f in &doc.solid.faces {
        if f.normal.z.abs() < 1e-8 {
            continue;
        }
        if f.tier.is_none() {
            return Err("Finish the crown/pavilion surfaces before optimizing; uncut rough faces cannot be moved.".into());
        }
        if f.normal.z > 0. {
            if f.vertices.iter().any(|p| p.z < b.top - tol) {
                return Err("Crown facets cross the girdle band; exact tangent-ratio mapping is unavailable.".into());
            }
            crown |= f.normal.z < 1. - 1e-8;
        } else {
            if f.vertices.iter().any(|p| p.z > b.bottom + tol) {
                return Err("Pavilion facets cross the girdle band; exact tangent-ratio mapping is unavailable.".into());
            }
            pavilion |= f.normal.z > -1. + 1e-8;
        }
    }
    if !crown || !pavilion {
        return Err("Authored sloping crown and pavilion facets are required.".into());
    }
    Ok(b)
}
pub fn map_point(p: Vec3, b: GirdleBand, r: Ratios) -> Vec3 {
    Vec3::new(
        p.x,
        p.y,
        if p.z > b.top {
            b.top + (p.z - b.top) * r.crown
        } else if p.z < b.bottom {
            b.bottom + (p.z - b.bottom) * r.pavilion
        } else {
            p.z
        },
    )
}

pub fn candidate(source: &Document, r: Ratios) -> Result<Document, String> {
    let b = girdle_band(source)?;
    if [r.pavilion, r.crown]
        .iter()
        .any(|v| !v.is_finite() || !(0.5..=2.).contains(v))
    {
        return Err("Tangent ratios must be 50–200%.".into());
    }
    if r == (Ratios {
        pavilion: 1.,
        crown: 1.,
    }) {
        return Ok(source.working_copy());
    }
    let mut a = source.authoring();
    for tier in &mut a.tiers {
        tier.meets.clear();
        tier.override_depth = false;
        if (tier.spec.angle - 90.).abs() < 1e-8 {
            continue;
        }
        let (factor, anchor) = match tier.spec.side {
            Side::Crown => (r.crown, b.top),
            Side::Pavilion => (r.pavilion, b.bottom),
        };
        let n = tier.spec.reference_normal()?;
        let new = Vec3::new(n.x, n.y, n.z / factor);
        let length = new.length();
        tier.spec.offset = (tier.spec.offset + (n.z / factor - n.z) * anchor) / length;
        tier.spec.angle = new.x.hypot(new.y).atan2(new.z.abs()).to_degrees();
    }
    mapped_candidate(source, a, |p| map_point(p, b, r))
}

/// Restore explicit meets against a proposed exact geometric map. The caller
/// supplies unlinked cuts; neither topology nor a reference may be guessed.
pub(crate) fn mapped_candidate(
    source: &Document,
    mut a: Authoring,
    map: impl Fn(Vec3) -> Vec3,
) -> Result<Document, String> {
    let unlinked = Document::from_authoring(a.clone())?;
    if !unlinked.is_valid() {
        return Err(
            "Candidate creates invalid tiers or removes a tier. Choose another edit.".into(),
        );
    }
    let tol = source.view_extent() * 2e-7;
    for (tier, old) in a.tiers.iter_mut().zip(&source.tiers) {
        tier.override_depth = old.override_depth;
        for meet in &old.meets {
            let target = map(source.resolve_meet(meet)?);
            let mut next = meet.clone();
            if let MeetTarget::Edge {
                a: va,
                b: vb,
                position,
            } = &mut next.target
            {
                let p = unlinked.resolve_meet(&Meet {
                    stage: next.stage,
                    target: MeetTarget::Vertex(va.clone()),
                })?;
                let q = unlinked.resolve_meet(&Meet {
                    stage: next.stage,
                    target: MeetTarget::Vertex(vb.clone()),
                })?;
                let edge = q - p;
                let t = (target - p).dot(edge) / edge.dot(edge);
                if !t.is_finite()
                    || !(-1e-8..=1. + 1e-8).contains(&t)
                    || (p + edge * t - target).length() > tol
                {
                    return Err(format!(
                        "{}: stored edge meet cannot be transferred exactly.",
                        old.name
                    ));
                }
                let t = t.clamp(0., 1.);
                *position = match position {
                    EdgePosition::Fraction(_) => EdgePosition::Fraction(t),
                    EdgePosition::Millimeters(_) => {
                        EdgePosition::Millimeters(t * edge.length() * MM_PER_UNIT)
                    }
                };
            }
            if (unlinked.resolve_meet(&next)? - target).length() > tol {
                return Err(format!(
                    "{}: stored vertex meet changes stage topology; candidate refused.",
                    old.name
                ));
            }
            tier.meets.push(next);
        }
    }
    let result = Document::from_authoring(a)?;
    if !result.is_valid() {
        return Err("Stored meetpoint relationships are incompatible with this edit.".into());
    }
    let expected: Vec<_> = source.solid.vertices().into_iter().map(map).collect();
    let actual = result.solid.vertices();
    if expected
        .iter()
        .any(|p| actual.iter().all(|q| (*p - *q).length() > tol))
        || actual
            .iter()
            .any(|q| expected.iter().all(|p| (*p - *q).length() > tol))
    {
        return Err("Candidate does not preserve the exact mapped geometry, or exceeds the original rough. No approximation was applied.".into());
    }
    result.solid.validate_closed()?;
    Ok(result)
}

pub fn demo() -> Document {
    let mut d = Document::default();
    for (side, angle, offset) in [
        (Side::Pavilion, 90., 0.8),
        (Side::Pavilion, 42., 0.6),
        (Side::Crown, 36., 0.55),
        (Side::Crown, 0., 0.4),
    ] {
        d.commit(crate::geometry::CutSpec {
            side,
            angle,
            offset,
            index: 0,
            gear: 96,
            symmetry: 8,
        })
        .expect("Optimizer demo geometry");
    }
    d.title = "Optimizer Demo".into();
    d
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn converted_tiers_whose_facet_count_does_not_divide_the_gear_can_be_rescaled() {
        // Gear conversion of an import records each tier's facet count as its
        // symmetry, for example 9 facets on gear 96. That count describes the
        // tier's explicit teeth, so it must not block angle changes.
        let d = demo();
        let mut a = d.authoring();
        a.tiers[1].spec.symmetry = 9;
        let d = Document::from_authoring(a).unwrap();
        assert!(d.is_valid());
        let r = Ratios {
            pavilion: 0.9,
            crown: 1.1,
        };
        let c = candidate(&d, r).unwrap();
        assert!(c.is_valid());
        assert_eq!(c.tiers[1].spec.symmetry, 9);
        assert!((c.tiers[1].spec.angle - d.tiers[1].spec.angle).abs() > 0.1);
        let girdle = crate::proportions::girdle_percent(&d).unwrap();
        crate::proportions::resize_girdle(&d, girdle + 0.5).unwrap();
    }
    #[test]
    fn exact_independent_ratios_preserve_outline_girdle_indices_and_history() {
        let mut d = demo();
        let baseline = source_key(&d);
        let b = girdle_band(&d).unwrap();
        let r = Ratios {
            pavilion: 0.9,
            crown: 1.1,
        };
        let c = candidate(&d, r).unwrap();
        assert_eq!(c.rough_mm, d.rough_mm);
        assert_eq!(c.rough_frame, d.rough_frame);
        assert_eq!(c.instruction_order, d.instruction_order);
        for (old, new) in d.tiers.iter().zip(&c.tiers) {
            assert_eq!(old.facets, new.facets);
            let f = if old.spec.side == Side::Crown {
                r.crown
            } else {
                r.pavilion
            };
            if old.spec.angle > 0. && old.spec.angle < 90. {
                assert!(
                    (new.spec.angle.to_radians().tan() - old.spec.angle.to_radians().tan() * f)
                        .abs()
                        < 1e-12
                );
            }
        }
        let nb = girdle_band(&c).unwrap();
        assert!((b.bottom - nb.bottom).abs() < 1e-10 && (b.top - nb.top).abs() < 1e-10);
        assert_eq!(source_key(&d), baseline);
        d.apply_candidate(c);
        assert!(d.undo());
        assert_eq!(source_key(&d), baseline);
        assert!(d.redo());
    }
    #[test]
    fn unsupported_girdles_and_rough_overflow_are_refused() {
        assert!(girdle_band(&Document::default()).is_err());
        let d = demo();
        assert!(
            candidate(
                &d,
                Ratios {
                    pavilion: 2.,
                    crown: 2.
                }
            )
            .is_err()
        );
        let mut bad = d.authoring();
        bad.tiers[2].spec.index = 6;
        for f in &mut bad.tiers[2].facets {
            f.tooth = (f.tooth + 6) % 96;
        }
        let bad = Document::from_authoring(bad).unwrap();
        assert!(girdle_band(&bad).is_err());
    }
    #[test]
    fn grids_include_endpoints_identity_and_zoom_without_reversing_crown_axis() {
        let c = GridConfig::default();
        c.validate().unwrap();
        assert_eq!(
            c.ratios(12),
            Ratios {
                pavilion: 1.,
                crown: 1.
            }
        );
        assert_eq!(
            c.ratios(0),
            Ratios {
                pavilion: 0.8,
                crown: 1.2
            }
        );
        let z = c.narrow(6, 18);
        assert_eq!(z.pavilion, [0.9, 1.1]);
        assert_eq!(z.crown, [0.9, 1.1]);
        assert!(GridConfig { divisions: 2, ..c }.validate().is_err());
    }
    #[test]
    fn fraction_and_mm_meets_survive_exact_tangent_mapping() {
        for mm in [false, true] {
            let mut d = demo();
            let mut a = d.authoring();
            a.tiers.pop();
            a.instruction_order.pop();
            d = Document::from_authoring(a).unwrap();
            let stage = d.tiers.last().unwrap().id;
            let (p, q, va, vb) = d
                .edge_refs(stage)
                .into_iter()
                .find(|(p, q, _, _)| {
                    (p.z - q.z).abs() > 0.3 && p.z.min(q.z) < 0.4 && p.z.max(q.z) > 0.4
                })
                .unwrap();
            let t = (0.4 - p.z) / (q.z - p.z);
            let meet = Meet {
                stage,
                target: MeetTarget::Edge {
                    a: va,
                    b: vb,
                    position: if mm {
                        EdgePosition::Millimeters(t * (q - p).length() * MM_PER_UNIT)
                    } else {
                        EdgePosition::Fraction(t)
                    },
                },
            };
            d.commit_meets(
                crate::geometry::CutSpec {
                    side: Side::Crown,
                    angle: 0.,
                    offset: 0.4,
                    ..Default::default()
                },
                vec![meet.clone()],
                false,
            )
            .unwrap();
            let r = Ratios {
                pavilion: 0.9,
                crown: 1.1,
            };
            let b = girdle_band(&d).unwrap();
            let c = candidate(&d, r).unwrap();
            let next = &c.tiers.last().unwrap().meets[0];
            assert_eq!(next.stage, meet.stage);
            assert!(
                (c.resolve_meet(next).unwrap() - map_point(d.resolve_meet(&meet).unwrap(), b, r))
                    .length()
                    < 1e-8
            );
            assert_eq!(c.tiers.last().unwrap().meets.len(), 1);
        }
    }
}
