//! Explain optimizer geometry restrictions and find reviewed, angle-preserving edits.
use crate::{
    geometry::{CutSpec, Side, Vec3},
    optimizer,
    parametric::{Document, MM_PER_UNIT},
};
use std::{
    collections::BTreeSet,
    sync::atomic::{AtomicBool, Ordering},
};

#[derive(Clone, Debug)]
pub struct Diagnosis {
    pub reason: String,
    pub details: Vec<String>,
    pub tiers: Vec<u64>,
    pub can_search: bool,
    /// Physical lower/upper seam endpoint Z ranges, in geometry units.
    pub rims: [Option<[f64; 2]>; 2],
}
#[derive(Clone, Debug)]
pub struct Edit {
    pub tier_id: u64,
    pub name: String,
    pub spec: CutSpec,
    pub teeth: Vec<u32>,
    pub old_teeth: Vec<u32>,
    pub old_depth_mm: f64,
    pub shift: i32,
}
#[derive(Debug)]
pub struct SearchResult {
    pub edits: Vec<Edit>,
    pub trials: usize,
    pub limited: bool,
}
pub fn diagnose(doc: &Document) -> Option<Diagnosis> {
    let reason = optimizer::girdle_band(doc).err()?;
    let tol = doc.view_extent() * 1e-7;
    let mut d = Diagnosis {
        reason,
        details: vec![],
        tiers: vec![],
        can_search: false,
        rims: [None, None],
    };
    if !doc.is_valid() {
        for t in doc.tiers.iter().filter(|t| t.error.is_some()).take(8) {
            d.details.push(format!(
                "Repair or delete {}: {}",
                t.name,
                t.error.as_deref().unwrap_or("invalid tier")
            ));
            if !t.has_source_geometry() {
                d.tiers.push(t.id);
            }
        }
        return Some(d);
    }
    if doc.has_source_geometry() {
        d.details.push("Open the import/gear review and explicitly convert preserved source directions to editable integer teeth before using this optimizer.".into());
        return Some(d);
    }
    if doc.solid.faces.len() > 512 || doc.tiers.len() > 128 {
        d.details.push(format!("This design has {} visible faces and {} tiers; the current mapper supports at most 512 faces / 128 tiers. Reducing quality does not change this geometry limit.",doc.solid.faces.len(),doc.tiers.len()));
        return Some(d);
    }
    if doc.tiers.is_empty() {
        d.details.push("The optimizer checks committed cuts, not a pending cutting-plane preview. Complete and commit a 90° girdle, then finish both sides with crown and pavilion tiers.".into());
        return Some(d);
    }
    let vertical: Vec<_> = doc
        .solid
        .faces
        .iter()
        .filter(|f| f.normal.z.abs() < 1e-8)
        .collect();
    if vertical.len() < 3 {
        d.details.push(format!("Only {} vertical side faces survive. Commit a 90° girdle tier around the stone, leaving a finite band between crown and pavilion, then finish both sides.",vertical.len()));
        return Some(d);
    }
    let mut neighbors = BTreeSet::new();
    for f in &vertical {
        for i in 0..f.vertices.len() {
            let a = f.vertices[i];
            let b = f.vertices[(i + 1) % f.vertices.len()];
            for face in doc
                .solid
                .faces
                .iter()
                .filter(|other| other.normal.z.abs() > 1e-8)
            {
                if face.vertices.iter().any(|v| (*v - a).length() < tol)
                    && face.vertices.iter().any(|v| (*v - b).length() < tol)
                {
                    let side = usize::from(face.normal.z > 0.);
                    for z in [a.z, b.z] {
                        d.rims[side] =
                            Some(d.rims[side].map_or([z, z], |v| [v[0].min(z), v[1].max(z)]));
                    }
                    if let Some(t) = face.tier {
                        neighbors.insert(t);
                    } else {
                        d.details.push(format!("The {} rim still touches an uncut rough surface. Finish that side before optimizing.",if side==1{"upper"}else{"lower"}));
                    }
                }
            }
        }
    }
    let mut uneven = false;
    for (i, name) in [(1, "Upper (crown)"), (0, "Lower (pavilion)")] {
        if let Some([lo, hi]) = d.rims[i] {
            let spread = (hi - lo) * MM_PER_UNIT;
            d.details.push(format!(
                "{name} rim: Z {:.4} to {:.4} mm; height variation {:.4} mm.",
                lo * MM_PER_UNIT,
                hi * MM_PER_UNIT,
                spread
            ));
            uneven |= hi - lo > tol;
        } else {
            d.details.push(format!("{name} rim is missing or pinches out. Leave a nonzero girdle band when editing the adjoining tiers."));
        }
    }
    for i in neighbors {
        let t = &doc.tiers[i];
        d.tiers.push(t.id);
        let indices = t
            .facets
            .iter()
            .take(16)
            .map(|f| {
                if f.tooth == 0 {
                    doc.gear.to_string()
                } else {
                    f.tooth.to_string()
                }
            })
            .collect::<Vec<_>>()
            .join(", ");
        d.details.push(format!(
            "Rim-forming tier {}: {:.2}°, depth {:.4} mm, indices {}{}.",
            t.name,
            t.spec.angle,
            t.spec.offset * MM_PER_UNIT,
            indices,
            if t.facets.len() > 16 { "…" } else { "" }
        ));
    }
    if uneven {
        d.reason="The girdle rims have different heights around the stone. The current ratio optimizer requires a level rim on each side.".into();
        d.details.push("One possible preparation is to align adjoining crown/pavilion indices with the vertical girdle faces, or match depths between same-angle rim tiers. Find compatible edits below tests exact candidates; a symmetric-looking stone can still have a wavy rim.".into());
    }
    d.details.sort();
    d.details.dedup();
    d.can_search = uneven && d.rims.iter().all(Option::is_some) && !d.tiers.is_empty();
    Some(d)
}

/// A proposed preparation must keep the existing girdle's horizontal footprint.
fn same_outline(a: &Document, b: &Document) -> bool {
    let tol = a.view_extent() * 1e-6;
    let old: Vec<_> = a
        .solid
        .faces
        .iter()
        .filter(|f| f.normal.z.abs() < 1e-8)
        .collect();
    let new: Vec<_> = b
        .solid
        .faces
        .iter()
        .filter(|f| f.normal.z.abs() < 1e-8)
        .collect();
    old.len() == new.len()
        && old.iter().all(|f| {
            new.iter().any(|g| {
                if f.tier != g.tier
                    || !f.normal.near(g.normal)
                    || (f.normal.dot(f.vertices[0]) - g.normal.dot(g.vertices[0])).abs() > tol
                {
                    return false;
                }
                let tangent = Vec3::new(-f.normal.y, f.normal.x, 0.);
                let range = |vs: &[Vec3]| {
                    vs.iter()
                        .map(|v| tangent.dot(*v))
                        .fold([f64::INFINITY, f64::NEG_INFINITY], |r, v| {
                            [r[0].min(v), r[1].max(v)]
                        })
                };
                let x = range(&f.vertices);
                let y = range(&g.vertices);
                (x[0] - y[0]).abs() < tol && (x[1] - y[1]).abs() < tol
            })
        })
}
pub fn compatible(doc: &Document, edit: &Edit) -> Result<Document, String> {
    let t = doc
        .tiers
        .iter()
        .find(|t| t.id == edit.tier_id)
        .ok_or("Tier no longer exists.")?;
    if t.spec.angle != edit.spec.angle
        || t.spec.side != edit.spec.side
        || t.spec.gear != edit.spec.gear
    {
        return Err("Preparation may only change integer indices and depth.".into());
    }
    let candidate = doc.edit_rotated_candidate(
        t.id,
        edit.spec,
        &edit.teeth,
        t.meets.clone(),
        t.override_depth,
    )?;
    if !candidate.is_valid() {
        return Err("Edit invalidates a dependent tier.".into());
    }
    candidate.solid.validate_closed()?;
    optimizer::girdle_band(&candidate)?;
    if !same_outline(doc, &candidate) {
        return Err("Edit changes the girdle outline.".into());
    }
    for i in 0..doc.tiers.len() {
        let old = doc.solid.faces.iter().filter(|f| f.tier == Some(i)).count();
        let new = candidate
            .solid
            .faces
            .iter()
            .filter(|f| f.tier == Some(i))
            .count();
        if old > 0 && new != old {
            return Err("Edit hides or removes an existing facet.".into());
        }
    }
    Ok(candidate)
}
pub fn search(
    doc: &Document,
    cancel: &AtomicBool,
    mut progress: impl FnMut(usize),
) -> Result<SearchResult, String> {
    let diagnosis = diagnose(doc).ok_or("The design is already compatible with the optimizer.")?;
    if !diagnosis.can_search {
        return Err("No bounded rim preparation is available for this restriction. Follow the listed tier/gear guidance.".into());
    }
    let mut result = SearchResult {
        edits: vec![],
        trials: 0,
        limited: false,
    };
    let girdle: Vec<_> = doc
        .solid
        .faces
        .iter()
        .filter(|f| f.normal.z.abs() < 1e-8)
        .collect();
    for id in diagnosis.tiers.iter().take(8) {
        let t = doc
            .tiers
            .iter()
            .find(|t| t.id == *id)
            .ok_or("Tier missing.")?;
        if t.spec.angle <= 0. || t.spec.angle >= 90. {
            continue;
        }
        let mut shifts = BTreeSet::from([0i32]);
        for f in &girdle {
            let tooth = f.normal.x.atan2(f.normal.y) * f64::from(doc.gear) / std::f64::consts::TAU;
            if (tooth - tooth.round()).abs() > 1e-6 {
                continue;
            }
            for facet in &t.facets {
                let mut shift =
                    (tooth.round() as i32 - facet.tooth as i32).rem_euclid(doc.gear as i32);
                if shift > doc.gear as i32 / 2 {
                    shift -= doc.gear as i32;
                }
                shifts.insert(shift);
            }
        }
        let mut shifts: Vec<_> = shifts.into_iter().collect();
        shifts.sort_by_key(|s| (s.abs(), *s));
        'shift: for shift in shifts {
            let teeth: Vec<_> = t
                .facets
                .iter()
                .map(|f| (f.tooth as i32 + shift).rem_euclid(doc.gear as i32) as u32)
                .collect();
            let mut depths = vec![t.spec.offset];
            for other in doc.tiers.iter().filter(|o| {
                diagnosis.tiers.contains(&o.id)
                    && o.spec.side == t.spec.side
                    && (o.spec.angle - t.spec.angle).abs() < 1e-7
            }) {
                depths.push(other.spec.offset);
            }
            let side = usize::from(t.spec.side == Side::Crown);
            if let Some([lo, hi]) = diagnosis.rims[side] {
                for tooth in &teeth {
                    let spec = CutSpec {
                        index: *tooth,
                        symmetry: 1,
                        ..t.spec
                    };
                    let n = spec.planes(0)?[0].normal;
                    let xy = Vec3::new(n.x, n.y, 0.);
                    let length = xy.length();
                    if length < 1e-8 {
                        continue;
                    }
                    for f in &girdle {
                        if (xy / length - f.normal).length() < 1e-7 {
                            let radial = f.normal.dot(f.vertices[0]);
                            for z in [lo, (lo + hi) / 2., hi] {
                                depths.push(radial * length + n.z * z);
                            }
                        }
                    }
                }
            }
            let mut unique: Vec<f64> = vec![];
            for depth in depths {
                if !unique.iter().any(|v| (*v - depth).abs() < 1e-9) {
                    unique.push(depth);
                }
            }
            for depth in unique.into_iter().take(8) {
                if cancel.load(Ordering::Acquire) {
                    return Err("Preparation search cancelled. Design unchanged.".into());
                }
                if shift == 0 && (depth - t.spec.offset).abs() < 1e-9 {
                    continue;
                }
                if result.trials >= 256 {
                    result.limited = true;
                    return Ok(result);
                }
                result.trials += 1;
                progress(result.trials);
                let edit = Edit {
                    tier_id: t.id,
                    name: t.name.clone(),
                    spec: CutSpec {
                        offset: depth,
                        index: teeth[0],
                        ..t.spec
                    },
                    teeth: teeth.clone(),
                    old_teeth: t.facets.iter().map(|f| f.tooth).collect(),
                    old_depth_mm: t.spec.offset * MM_PER_UNIT,
                    shift,
                };
                if compatible(doc, &edit).is_ok() {
                    result.edits.push(edit);
                    break 'shift;
                }
            }
        }
        if result.edits.len() >= 3 {
            break;
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rotated_crown() -> Document {
        let mut a = optimizer::demo().authoring();
        a.tiers[2].spec.index = 6;
        for f in &mut a.tiers[2].facets {
            f.tooth = (f.tooth + 6) % 96;
        }
        Document::from_authoring(a).unwrap().working_copy()
    }
    #[test]
    fn wavy_rim_diagnosis_finds_a_verified_integer_rotation_without_mutation() {
        let d = rotated_crown();
        let before = optimizer::source_key(&d);
        let diag = diagnose(&d).unwrap();
        assert!(d.is_valid());
        assert!(diag.can_search);
        assert!(diag.tiers.contains(&d.tiers[2].id));
        assert!(diag.rims[1].unwrap()[1] - diag.rims[1].unwrap()[0] > 1e-3);
        let result = search(&d, &AtomicBool::new(false), |_| {}).unwrap();
        assert!(!result.edits.is_empty(), "{} trials, no fix", result.trials);
        assert!(result.trials <= 256);
        for e in result.edits {
            let c = compatible(&d, &e).unwrap();
            assert!(same_outline(&d, &c));
            assert!(optimizer::girdle_band(&c).is_ok());
            assert_eq!(c.material(), d.material());
            assert_eq!(c.gear, d.gear);
            for (a, b) in d.tiers.iter().zip(&c.tiers) {
                assert_eq!(a.spec.angle, b.spec.angle);
                assert_eq!(
                    a.facets.iter().map(|f| f.id).collect::<Vec<_>>(),
                    b.facets.iter().map(|f| f.id).collect::<Vec<_>>()
                );
                assert_eq!(a.meets, b.meets);
            }
        }
        assert_eq!(optimizer::source_key(&d), before);
        assert!(!d.can_undo());
    }
    #[test]
    fn already_compatible_and_unfinished_designs_get_appropriate_guidance() {
        assert!(diagnose(&optimizer::demo()).is_none());
        let d = Document::default();
        let diag = diagnose(&d).unwrap();
        assert!(!diag.can_search);
        assert!(diag.details.iter().any(|s| s.contains("finish both sides")));
        assert!(search(&d, &AtomicBool::new(false), |_| {}).is_err());
    }
    #[test]
    fn cancellation_does_not_change_the_design_or_history() {
        let d = rotated_crown();
        let before = optimizer::source_key(&d);
        assert!(
            search(&d, &AtomicBool::new(true), |_| {})
                .unwrap_err()
                .contains("cancelled")
        );
        assert_eq!(optimizer::source_key(&d), before);
        assert!(!d.can_undo());
    }
    #[test]
    fn unequal_fourfold_crown_tiers_get_a_specific_depth_repair() {
        let mut d = Document::default();
        for (side, angle, offset, index, symmetry) in [
            (Side::Pavilion, 90., 0.8, 0, 8),
            (Side::Pavilion, 42., 0.6, 0, 8),
            (Side::Crown, 36., 0.55, 0, 4),
            (Side::Crown, 36., 0.57, 12, 4),
            (Side::Crown, 0., 0.4, 0, 1),
        ] {
            d.commit(CutSpec {
                side,
                angle,
                offset,
                index,
                symmetry,
                gear: 96,
            })
            .unwrap();
        }
        let before = optimizer::source_key(&d);
        let r = search(&d, &AtomicBool::new(false), |_| {}).unwrap();
        assert!(!r.edits.is_empty());
        assert!(
            r.edits.iter().any(
                |e| e.shift == 0 && (e.spec.offset * MM_PER_UNIT - e.old_depth_mm).abs() > 1e-5
            )
        );
        for e in r.edits {
            let c = compatible(&d, &e).unwrap();
            assert!(optimizer::girdle_band(&c).is_ok());
        }
        assert_eq!(optimizer::source_key(&d), before);
    }
    #[test]
    fn compatible_asymmetry_is_not_reported_as_an_invalid_cut() {
        let mut d = optimizer::demo();
        d.commit(CutSpec {
            side: Side::Crown,
            angle: 20.,
            offset: 0.4,
            index: 5,
            symmetry: 1,
            gear: 96,
        })
        .unwrap();
        assert!(d.solid.faces.iter().any(|f| f.tier == Some(4)));
        assert!(diagnose(&d).is_none());
    }
    #[test]
    fn no_single_tier_solution_does_not_offer_an_unverified_guess() {
        let mut a = rotated_crown().authoring();
        a.tiers[1].spec.index = 6;
        for f in &mut a.tiers[1].facets {
            f.tooth = (f.tooth + 6) % 96;
        }
        let d = Document::from_authoring(a).unwrap();
        let before = optimizer::source_key(&d);
        let r = search(&d, &AtomicBool::new(false), |_| {}).unwrap();
        assert!(r.edits.is_empty());
        assert!(r.trials > 0 && r.trials <= 256);
        assert_eq!(optimizer::source_key(&d), before);
    }
    #[test]
    fn preparation_preserves_an_explicit_dependent_table_meet() {
        use crate::parametric::{EdgePosition, Meet, MeetTarget};
        let d = rotated_crown();
        let parent = d.tiers[2].id;
        let (p, q, a, b) = d
            .edge_refs(parent)
            .into_iter()
            .find(|(p, q, _, _)| p.z.min(q.z) < 0.4 && p.z.max(q.z) > 0.4)
            .expect("crown edge crosses table height");
        let meet = Meet {
            stage: parent,
            target: MeetTarget::Edge {
                a,
                b,
                position: EdgePosition::Fraction((0.4 - p.z) / (q.z - p.z)),
            },
        };
        let table = &d.tiers[3];
        let teeth = table.facets.iter().map(|f| f.tooth).collect::<Vec<_>>();
        let linked = d
            .edit_candidate(table.id, table.spec, &teeth, vec![meet.clone()], false)
            .unwrap();
        assert!(linked.is_valid());
        let before = optimizer::source_key(&linked);
        let r = search(&linked, &AtomicBool::new(false), |_| {}).unwrap();
        assert!(!r.edits.is_empty());
        for edit in r.edits {
            let candidate = compatible(&linked, &edit).unwrap();
            assert_eq!(candidate.tiers[3].meets, vec![meet.clone()]);
            let target = candidate.resolve_meet(&meet).unwrap();
            let plane = candidate.tiers[3].planes[0];
            assert!((plane.normal.dot(target) - plane.offset).abs() < 1e-9);
            assert!(candidate.is_valid());
        }
        assert_eq!(optimizer::source_key(&linked), before);
    }
}
