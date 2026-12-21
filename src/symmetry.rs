//! On-demand pavilion/crown-to-girdle seam checks. No automatic authoring edits.
use crate::{
    geometry::{CutSpec, Side, Solid, Vec3},
    parametric::{Document, MM_PER_UNIT, Meet},
};
use std::{
    collections::BTreeSet,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
};

const MAX_TRIALS: usize = 256;
#[derive(Clone, Debug, PartialEq)]
pub struct PendingCut {
    pub spec: CutSpec,
    pub meets: Vec<Meet>,
    pub override_depth: bool,
}
pub struct Input {
    pub base: Document,
    pub pending: Option<PendingCut>,
    pub girdle_id: Option<u64>,
    pub side: Side,
    pub order: u32,
    pub tolerance_mm: f64,
}
#[derive(Clone, Debug)]
pub struct Measure {
    pub deviation_mm: f64,
    pub markers: Vec<(Vec3, f64)>,
    pub sample_count: usize,
}
#[derive(Clone, Debug)]
pub struct Change {
    pub tier_id: u64,
    pub name: String,
    pub old_teeth: Vec<u32>,
    pub new_teeth: Vec<u32>,
    pub old_depth_mm: f64,
    pub new_depth_mm: f64,
    pub angle: f64,
}
#[derive(Clone, Debug)]
pub struct Proposal {
    pub changes: Vec<Change>,
    pub repaired: Document,
    pub solid: Solid,
    pub measure: Measure,
    pub shift: i32,
    pub depth_change_mm: f64,
}
#[derive(Debug)]
pub struct Report {
    pub original: Measure,
    pub proposals: Vec<Proposal>,
    pub trials: usize,
    pub limited: bool,
    pub original_solid: Solid,
    pub girdle_name: String,
}

fn rotate(p: Vec3, a: f64) -> Vec3 {
    Vec3::new(
        p.x * a.cos() - p.y * a.sin(),
        p.x * a.sin() + p.y * a.cos(),
        p.z,
    )
}
fn distance(p: Vec3, a: Vec3, b: Vec3) -> f64 {
    let v = b - a;
    let t = ((p - a).dot(v) / v.dot(v)).clamp(0.0, 1.0);
    (p - (a + v * t)).length()
}
fn assemble(base: &Document, pending: &Option<PendingCut>) -> Result<Document, String> {
    let mut source = base.working_copy();
    if let Some(p) = pending {
        source.commit_meets(p.spec, p.meets.clone(), p.override_depth)?;
    }
    if !source.is_valid() {
        return Err("Repair invalid tiers before running this geometric check.".into());
    }
    if source.solid.faces.len() > 512 || source.solid.vertices().len() > 512 {
        return Err("This first seam checker supports up to 512 visible faces/vertices.".into());
    }
    Ok(source)
}
fn seam(source: &Document, girdle: u64, side: Side) -> Result<Vec<[Vec3; 2]>, String> {
    let ordinal = source
        .tiers
        .iter()
        .position(|t| t.id == girdle)
        .ok_or("Girdle tier is missing")?;
    if (source.tiers[ordinal].spec.angle - 90.0).abs() > 1e-10 {
        return Err("Choose a vertical 90° girdle tier.".into());
    }
    let mut segments = vec![];
    for face in source
        .solid
        .faces
        .iter()
        .filter(|f| f.tier == Some(ordinal))
    {
        for i in 0..face.vertices.len() {
            let a = face.vertices[i];
            let b = face.vertices[(i + 1) % face.vertices.len()];
            let belongs = source
                .solid
                .faces
                .iter()
                .filter(|f| {
                    if side == Side::Pavilion {
                        f.normal.z < -1e-8
                    } else {
                        f.normal.z > 1e-8
                    }
                })
                .any(|f| {
                    f.tier.is_some()
                        && (0..f.vertices.len()).any(|j| {
                            let x = f.vertices[j];
                            let y = f.vertices[(j + 1) % f.vertices.len()];
                            (a.near(x) && b.near(y)) || (a.near(y) && b.near(x))
                        })
                });
            if belongs {
                segments.push([a, b]);
            }
        }
    }
    if segments.is_empty() {
        return Err(format!(
            "No {}-to-girdle seam survives at this stage.",
            side.name()
        ));
    }
    Ok(segments)
}
fn measure(segments: &[[Vec3; 2]], order: u32, cancel: &AtomicBool) -> Result<Measure, String> {
    let angle = std::f64::consts::TAU / order as f64;
    let mut markers = vec![];
    let mut maximum: f64 = 0.0;
    for [a, b] in segments {
        if cancel.load(Ordering::Relaxed) {
            return Err("Check cancelled.".into());
        }
        for fraction in [0.0, 0.25, 0.5, 0.75, 1.0] {
            let p = *a + (*b - *a) * fraction;
            let error = [angle, -angle]
                .into_iter()
                .map(|phi| {
                    let q = rotate(p, phi);
                    segments
                        .iter()
                        .map(|[x, y]| distance(q, *x, *y))
                        .fold(f64::INFINITY, f64::min)
                })
                .fold(0.0, f64::max)
                * MM_PER_UNIT;
            maximum = maximum.max(error);
            markers.push((p, error));
        }
    }
    let sample_count = markers.len();
    markers.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut unique = vec![];
    for marker in markers {
        if !unique.iter().any(|(p, _): &(Vec3, f64)| p.near(marker.0)) {
            unique.push(marker);
        }
    }
    unique.truncate(8);
    Ok(Measure {
        deviation_mm: maximum,
        markers: unique,
        sample_count,
    })
}
fn regular(t: &crate::parametric::Tier) -> Option<u32> {
    let count = t.facets.len() as u32;
    if count < 2 || !t.spec.gear.is_multiple_of(count) {
        return None;
    }
    let stride = t.spec.gear / count;
    let residue = t.facets[0].tooth % stride;
    t.facets
        .iter()
        .all(|f| f.tooth % stride == residue)
        .then_some(stride)
}
fn changes(before: &Document, after: &Document) -> Vec<Change> {
    before
        .tiers
        .iter()
        .zip(&after.tiers)
        .filter_map(|(old, new)| {
            let a: Vec<_> = old.facets.iter().map(|f| f.tooth).collect();
            let b: Vec<_> = new.facets.iter().map(|f| f.tooth).collect();
            (a != b || (old.spec.offset - new.spec.offset).abs() > 1e-10).then(|| Change {
                tier_id: old.id,
                name: old.name.clone(),
                old_teeth: a,
                new_teeth: b,
                old_depth_mm: old.spec.offset * MM_PER_UNIT,
                new_depth_mm: new.spec.offset * MM_PER_UNIT,
                angle: old.spec.angle,
            })
        })
        .collect()
}

pub fn solve(input: Input, cancel: &AtomicBool, progress: &AtomicUsize) -> Result<Report, String> {
    if input.base.has_source_geometry() {
        return Err("Review imported directions and create editable integer-index tiers before running repair suggestions.".into());
    }
    if !(2..=32).contains(&input.order)
        || !input.tolerance_mm.is_finite()
        || !(0.000001..=1.0).contains(&input.tolerance_mm)
    {
        return Err("Use symmetry 2–32 and tolerance 0.000001–1 mm.".into());
    }
    let source = assemble(&input.base, &input.pending)?;
    let girdle = input
        .girdle_id
        .or_else(|| {
            source
                .tiers
                .iter()
                .rev()
                .find(|t| (t.spec.angle - 90.0).abs() < 1e-10)
                .map(|t| t.id)
        })
        .ok_or("Add or preview a vertical 90° girdle first.")?;
    let girdle_tier = source
        .tiers
        .iter()
        .find(|t| t.id == girdle)
        .ok_or("Girdle is missing")?;
    if !girdle_tier.spec.gear.is_multiple_of(input.order) {
        return Err(format!(
            "{}-fold spacing cannot use whole teeth on girdle gear {}. This tool does not change gears.",
            input.order, girdle_tier.spec.gear
        ));
    }
    let original = measure(&seam(&source, girdle, input.side)?, input.order, cancel)?;
    let mut report = Report {
        original,
        proposals: vec![],
        trials: 0,
        limited: false,
        original_solid: source.solid.clone(),
        girdle_name: girdle_tier.name.clone(),
    };
    if report.original.deviation_mm <= input.tolerance_mm {
        return Ok(report);
    }
    'tiers: for tier in &input.base.tiers {
        if tier.spec.side != input.side || tier.spec.angle <= 0.0 || tier.spec.angle >= 90.0 {
            continue;
        }
        let Some(stride) = regular(tier) else {
            continue;
        };
        let count = tier.facets.len() as u32;
        if count >= input.order
            || !input.order.is_multiple_of(count)
            || !tier.spec.gear.is_multiple_of(input.order)
        {
            continue;
        }
        let peers: Vec<_> = input
            .base
            .tiers
            .iter()
            .filter(|p| {
                p.id != tier.id
                    && p.spec.side == tier.spec.side
                    && p.spec.gear == tier.spec.gear
                    && (p.spec.angle - tier.spec.angle).abs() < 1e-10
                    && p.facets.len() == tier.facets.len()
                    && regular(p).is_some()
            })
            .collect();
        let step = tier.spec.gear / input.order;
        let mut shifts = BTreeSet::from([0]);
        let mut depths = vec![tier.spec.offset];
        for peer in &peers {
            for k in 0..stride / step {
                let target = peer.facets[0].tooth % step + k * step;
                let delta = (target as i32 - (tier.facets[0].tooth % stride) as i32)
                    .rem_euclid(stride as i32);
                shifts.insert(if delta > stride as i32 / 2 {
                    delta - stride as i32
                } else {
                    delta
                });
            }
            if tier.meets.is_empty() && !depths.iter().any(|d| (d - peer.spec.offset).abs() < 1e-10)
            {
                depths.push(peer.spec.offset);
            }
        }
        for shift in shifts {
            for depth in &depths {
                if shift == 0 && (*depth - tier.spec.offset).abs() < 1e-10 {
                    continue;
                }
                if cancel.load(Ordering::Relaxed) {
                    return Err("Check cancelled.".into());
                }
                if report.trials >= MAX_TRIALS {
                    report.limited = true;
                    break 'tiers;
                }
                report.trials += 1;
                progress.store(report.trials, Ordering::Relaxed);
                let teeth: Vec<_> = tier
                    .facets
                    .iter()
                    .map(|f| (f.tooth as i32 + shift).rem_euclid(tier.spec.gear as i32) as u32)
                    .collect();
                let mut spec = tier.spec;
                spec.index = teeth[0];
                spec.offset = *depth;
                let Ok(candidate) = input.base.edit_rotated_candidate(
                    tier.id,
                    spec,
                    &teeth,
                    tier.meets.clone(),
                    tier.override_depth,
                ) else {
                    continue;
                };
                if !candidate.is_valid() {
                    continue;
                }
                let Ok(shown) = assemble(&candidate, &input.pending) else {
                    continue;
                };
                let Ok(segments) = seam(&shown, girdle, input.side) else {
                    continue;
                };
                let evaluated = measure(&segments, input.order, cancel)?;
                if evaluated.deviation_mm + 1e-8 >= report.original.deviation_mm {
                    continue;
                }
                let differences = changes(&input.base, &candidate);
                if differences.is_empty() {
                    continue;
                }
                let delta = (candidate
                    .tiers
                    .iter()
                    .find(|t| t.id == tier.id)
                    .unwrap()
                    .spec
                    .offset
                    - tier.spec.offset)
                    * MM_PER_UNIT;
                report.proposals.push(Proposal {
                    changes: differences,
                    repaired: candidate,
                    solid: shown.solid,
                    measure: evaluated,
                    shift,
                    depth_change_mm: delta,
                });
                report.proposals.sort_by(|a, b| {
                    let solved = |p: &Proposal| p.measure.deviation_mm <= input.tolerance_mm;
                    solved(b)
                        .cmp(&solved(a))
                        .then_with(|| {
                            if !solved(a) {
                                a.measure.deviation_mm.total_cmp(&b.measure.deviation_mm)
                            } else {
                                std::cmp::Ordering::Equal
                            }
                        })
                        .then(a.shift.abs().cmp(&b.shift.abs()))
                        .then(a.depth_change_mm.abs().total_cmp(&b.depth_change_mm.abs()))
                        .then(b.changes[0].tier_id.cmp(&a.changes[0].tier_id))
                });
                report.proposals.truncate(8);
            }
        }
    }
    Ok(report)
}
