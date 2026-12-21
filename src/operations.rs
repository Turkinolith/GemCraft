//! Explicit document operations. Candidates are reviewed before one atomic undo step.
use crate::{
    geometry::{Side, Vec3},
    parametric::{
        Document, EdgePosition, MM_PER_UNIT, Meet, MeetTarget, frame_normal, frame_point,
    },
};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Transform {
    Uniform(f64),
    Axes([f64; 3]),
    AxesNearest([f64; 3]),
    RotateTeeth(i32),
    FlipCrownPavilion,
}
impl Transform {
    fn frame(self, gear: u32) -> Result<[Vec3; 3], String> {
        use crate::parametric::identity_frame;
        let mut frame = identity_frame();
        match self {
            Self::Uniform(f) => {
                if !f.is_finite() || !(0.01..=100.).contains(&f) {
                    return Err("Scale factor must be between 0.01 and 100.".into());
                }
                for v in &mut frame {
                    *v = *v * f;
                }
            }
            Self::Axes(factors) | Self::AxesNearest(factors) => {
                if factors
                    .iter()
                    .any(|f| !f.is_finite() || !(0.01..=100.).contains(f))
                {
                    return Err("Each axis scale must be between 0.01 and 100.".into());
                }
                for (v, f) in frame.iter_mut().zip(factors) {
                    *v = *v * f;
                }
            }
            Self::RotateTeeth(teeth) => {
                let theta = -(teeth as f64) * std::f64::consts::TAU / gear as f64;
                let (s, c) = theta.sin_cos();
                frame[0] = Vec3::new(c, s, 0.);
                frame[1] = Vec3::new(-s, c, 0.);
            }
            // A half turn about Y, rather than a reflection: preserve handedness.
            Self::FlipCrownPavilion => {
                frame[0] = Vec3::new(-1., 0., 0.);
                frame[2] = Vec3::new(0., 0., -1.);
            }
        }
        Ok(frame)
    }
}

#[derive(Clone, Debug)]
pub struct TransformCandidate {
    pub document: Document,
    pub changes: Vec<String>,
    pub split_tiers: usize,
}

#[derive(Clone, Copy)]
struct TransformedCut {
    side: Side,
    angle: f64,
    tooth: u32,
    offset: f64,
    tooth_error: f64,
}

fn transformed_cut(
    t: &crate::parametric::Tier,
    tooth: u32,
    frame: [Vec3; 3],
    snap: bool,
) -> Result<TransformedCut, String> {
    let mut spec = t.spec;
    spec.index = tooth;
    spec.symmetry = 1;
    spec.offset = 0.;
    let n = frame_normal(frame, spec.planes(0)?[0].normal);
    let unit = n.normalized();
    let radial = unit.x.hypot(unit.y);
    let angle = radial.atan2(unit.z.abs()).to_degrees();
    let side = if unit.z.abs() < 1e-12 {
        t.spec.side
    } else if unit.z > 0. {
        Side::Crown
    } else {
        Side::Pavilion
    };
    let (index, error) = if radial < 1e-10 {
        (tooth, 0.)
    } else {
        let exact = unit.x.atan2(unit.y).rem_euclid(std::f64::consts::TAU) * spec.gear as f64
            / std::f64::consts::TAU;
        let nearest = exact.round();
        let error = exact - nearest;
        if error.abs() > 1e-7 && !snap {
            return Err(format!(
                "{}: transform needs index {:.6} on gear {} (between teeth). Choose another transform or explicitly edit the design first; no indices were rounded.",
                t.name, exact, spec.gear
            ));
        }
        (nearest as u32 % spec.gear, error)
    };
    Ok(TransformedCut {
        side,
        angle,
        tooth: index,
        offset: t.spec.offset / n.length(),
        tooth_error: error,
    })
}

fn scale_absolute_meet(source: &Document, meet: &mut Meet, frame: [Vec3; 3]) -> Result<(), String> {
    if let MeetTarget::Edge {
        a,
        b,
        position: EdgePosition::Millimeters(mm),
    } = &mut meet.target
    {
        let point = |v| {
            source.resolve_meet(&Meet {
                stage: meet.stage,
                target: MeetTarget::Vertex(v),
            })
        };
        let (a, b) = (point(a.clone())?, point(b.clone())?);
        let edge = b - a;
        *mm *= frame_point(frame, edge).length() / edge.length();
    }
    Ok(())
}

pub fn transform(source: &Document, operation: Transform) -> Result<TransformCandidate, String> {
    let frame = operation.frame(source.gear)?;
    let snap = matches!(operation, Transform::AxesNearest(_));
    if source.has_source_geometry() {
        if let Transform::Uniform(factor) = operation {
            let mut a = source.authoring();
            for size in &mut a.rough_mm {
                *size *= factor;
            }
            for tier in &mut a.tiers {
                tier.spec.offset *= factor;
                for facet in &mut tier.facets {
                    if let Some(p) = &mut facet.source {
                        p.depth_mm *= factor;
                    }
                }
                for meet in &mut tier.meets {
                    if let crate::parametric::MeetTarget::Edge {
                        position: EdgePosition::Millimeters(mm),
                        ..
                    } = &mut meet.target
                    {
                        *mm *= factor;
                    }
                }
            }
            return Ok(TransformCandidate {
                document: Document::from_authoring(a)?,
                changes: vec![format!(
                    "Uniform size multiplier {factor}: preserved source directions and authored angles/teeth; physical distances scaled together."
                )],
                split_tiers: 0,
            });
        }
        return Err("Review source directions and explicitly create editable integer-index tiers before transforming this import.".into());
    }
    let mut work = source.working_copy();
    let mut expanded = BTreeMap::new();
    let mut original_group = BTreeMap::new();
    let mut split_tiers = 0;
    // A nonuniform transform can give the facets of one tier different angles
    // or depths. Split only those groups, using the existing explicit-reference
    // operation. If an equivalent target cannot be established, refuse the
    // candidate instead of guessing or dropping a relationship.
    for tier in source.tiers.iter().rev() {
        let cuts = tier
            .facets
            .iter()
            .map(|f| transformed_cut(tier, f.tooth, frame, snap))
            .collect::<Result<Vec<_>, _>>()?;
        let mut teeth = std::collections::BTreeSet::new();
        if snap && cuts.iter().any(|cut| !teeth.insert(cut.tooth)) {
            return Err(format!(
                "{}: nearest teeth merge multiple facets onto one index. Choose a smaller aspect change or a different gear.",
                tier.name
            ));
        }
        let first = cuts[0];
        let split = cuts.iter().any(|c| {
            c.side != first.side
                || (c.angle - first.angle).abs() > 1e-9
                || (c.offset - first.offset).abs() > 1e-9
        });
        let mut ids = vec![tier.id];
        if split {
            for facet in tier.facets.iter().skip(1).rev() {
                let new = work.split_facet(tier.id, facet.id)
                    .map_err(|e| format!("{} must be separated for this aspect change, but its relationships cannot be transferred: {e}", tier.name))?;
                ids.insert(1, new);
                split_tiers += 1;
            }
        }
        for id in &ids {
            original_group.insert(*id, tier.id);
        }
        expanded.insert(tier.id, ids);
    }
    let mut a = work.authoring();
    // Captured stages refer to the complete original group after expansion.
    for tier in &mut a.tiers {
        for meet in &mut tier.meets {
            if let Some(group) = original_group.get(&meet.stage) {
                meet.stage = *expanded[group].last().unwrap();
            }
        }
    }
    a.instruction_order = source
        .instruction_order
        .iter()
        .flat_map(|id| expanded[id].iter().copied())
        .collect();
    // Resolve distances against the complete pre-transform candidate stages.
    let pretransform = Document::from_authoring(a.clone())?;
    let mut changes = vec![];
    for tier in &mut a.tiers {
        let mut first = transformed_cut(tier, tier.facets[0].tooth, frame, snap)?;
        if !matches!(operation, Transform::Axes([x,y,z]) | Transform::AxesNearest([x,y,z]) if x != y || y != z)
        {
            first.angle = tier.spec.angle;
        }
        let original = pretransform.tiers.iter().find(|t| t.id == tier.id).unwrap();
        let before_indices = tier
            .facets
            .iter()
            .map(|f| {
                if f.tooth == 0 {
                    tier.spec.gear
                } else {
                    f.tooth
                }
            })
            .collect::<Vec<_>>();
        let old_angle = tier.spec.angle;
        let mut max_error = 0_f64;
        for facet in &mut tier.facets {
            let cut = transformed_cut(original, facet.tooth, frame, snap)?;
            facet.tooth = cut.tooth;
            max_error = max_error.max(cut.tooth_error.abs());
        }
        for meet in &mut tier.meets {
            scale_absolute_meet(&pretransform, meet, frame)?;
        }
        tier.spec.side = first.side;
        tier.spec.angle = first.angle;
        tier.spec.index = tier.facets[0].tooth;
        tier.spec.offset = first.offset;
        changes.push(format!(
            "{}: {:.4}° to {:.4}°; depth {:.4} mm; indices {:?} to {:?}",
            tier.name,
            old_angle,
            first.angle,
            first.offset * MM_PER_UNIT,
            before_indices,
            tier.facets
                .iter()
                .map(|f| if f.tooth == 0 {
                    tier.spec.gear
                } else {
                    f.tooth
                })
                .collect::<Vec<_>>()
        ));
        if max_error > 1e-7 {
            changes.last_mut().unwrap().push_str(&format!(
                "; nearest-tooth correction up to {:.4}° in azimuth",
                max_error * 360. / tier.spec.gear as f64
            ));
        }
    }
    for i in 0..3 {
        let column = frame_point(frame, a.rough_frame[i]);
        a.rough_mm[i] *= column.length();
        a.rough_frame[i] = column.normalized();
    }
    let document = Document::from_authoring(a)?;
    // Report regenerated depths, including persistent meetpoint solutions.
    for (change, tier) in changes.iter_mut().zip(&document.tiers) {
        if !tier.meets.is_empty() {
            change.push_str(&format!(
                "; solved depth {:.4} mm",
                tier.spec.offset * MM_PER_UNIT
            ));
        }
    }
    Ok(TransformCandidate {
        document,
        changes,
        split_tiers,
    })
}

fn girdle_planes(doc: &Document) -> Vec<(Vec3, f64)> {
    doc.solid
        .faces
        .iter()
        .filter(|face| face.normal.z.abs() < 1e-8)
        .map(|face| (face.normal, face.normal.dot(face.vertices[0])))
        .collect()
}

fn same_girdle_planes(a: &[(Vec3, f64)], b: &[(Vec3, f64)], extent: f64) -> bool {
    a.len() == b.len()
        && a.iter().all(|(normal, depth)| {
            b.iter().any(|(other, offset)| {
                (*normal - *other).length() < 1e-8 && (depth - offset).abs() < extent * 1e-7
            })
        })
}

fn side_shift(tier: &crate::parametric::Tier, teeth: i32, gear: u32) -> Option<u32> {
    let scaled = i64::from(teeth) * i64::from(tier.spec.gear);
    let gear = i64::from(gear);
    (scaled % gear == 0).then(|| (scaled / gear).rem_euclid(i64::from(tier.spec.gear)) as u32)
}

/// Rotate the sloped facets of each side about the cutting axis. Stationary
/// girdle/table planes and the original rough remain in the construction.
pub fn rotate_sides(
    source: &Document,
    pavilion: i32,
    crown: i32,
    lock_outline: bool,
) -> Result<TransformCandidate, String> {
    if !source.is_valid() || source.has_source_geometry() {
        return Err(
            "Rotate sides requires a valid design with editable integer-index tiers.".into(),
        );
    }
    let mut authoring = source.authoring();
    let mut changes = Vec::new();
    for tier in &mut authoring.tiers {
        let old = tier.spec;
        if !(0. < old.angle && old.angle < 90.) {
            continue;
        }
        let teeth = match old.side {
            Side::Crown => crown,
            Side::Pavilion => pavilion,
        };
        let shift = side_shift(tier, teeth, source.gear).ok_or_else(|| {
            format!(
                "{}: a {teeth}-tooth shift on gear {} lands between teeth on this tier's gear {}.",
                tier.name, source.gear, old.gear
            )
        })?;
        if shift == 0 {
            continue;
        }
        let indices = |tier: &crate::parametric::Tier| {
            tier.facets
                .iter()
                .map(|f| if f.tooth == 0 { old.gear } else { f.tooth })
                .collect::<Vec<_>>()
        };
        let before = indices(tier);
        for facet in &mut tier.facets {
            facet.tooth = (facet.tooth + shift) % old.gear;
        }
        tier.spec.index = (old.index + shift) % old.gear;
        changes.push(format!(
            "{} (gear {}): indices {before:?} to {:?}.",
            tier.name,
            old.gear,
            indices(tier)
        ));
    }
    if changes.is_empty() {
        return Ok(TransformCandidate {
            document: source.working_copy(),
            changes: vec!["No sloped facets change index with these shifts.".into()],
            split_tiers: 0,
        });
    }

    let planes = girdle_planes(source);
    let band = crate::optimizer::girdle_band(source);
    if lock_outline {
        band.as_ref()
            .map_err(|error| format!("Symmetry lock needs a continuous, level girdle. {error}"))?;
        for (side, teeth) in [(Side::Pavilion, pavilion), (Side::Crown, crown)] {
            if !source
                .tiers
                .iter()
                .any(|t| t.spec.side == side && 0. < t.spec.angle && t.spec.angle < 90.)
            {
                continue;
            }
            let rotated = |steps| -> Result<bool, String> {
                let frame = Transform::RotateTeeth(steps).frame(source.gear)?;
                let turned: Vec<_> = planes
                    .iter()
                    .map(|(normal, depth)| (frame_point(frame, *normal), *depth))
                    .collect();
                Ok(same_girdle_planes(&planes, &turned, source.view_extent()))
            };
            if !rotated(teeth)? {
                let step = (1..=source.gear as i32)
                    .filter(|step| source.gear.is_multiple_of(*step as u32))
                    .filter(|step| {
                        source
                            .tiers
                            .iter()
                            .filter(|t| {
                                t.spec.side == side && 0. < t.spec.angle && t.spec.angle < 90.
                            })
                            .all(|t| side_shift(t, *step, source.gear).is_some())
                    })
                    .find(|step| rotated(*step) == Ok(true))
                    .unwrap_or(source.gear as i32);
                return Err(format!(
                    "{} shift does not match girdle symmetry. Use multiples of {step} teeth on gear {}, or release the symmetry lock.",
                    side.name(),
                    source.gear
                ));
            }
        }
    }

    let document = Document::from_authoring(authoring)?;
    let same_girdle = same_girdle_planes(&planes, &girdle_planes(&document), source.view_extent())
        && band
            .as_ref()
            .ok()
            .zip(crate::optimizer::girdle_band(&document).ok())
            .is_some_and(|(before, after)| {
                let tolerance = source.view_extent() * 1e-7;
                (before.top - after.top).abs() < tolerance
                    && (before.bottom - after.bottom).abs() < tolerance
            });
    if lock_outline && !same_girdle {
        return Err("This rotation would change the girdle or invalidate a tier after resolving meetpoints. Review a different shift or release the symmetry lock.".into());
    }
    if !same_girdle {
        changes.insert(0, "Review the girdle and meetpoints. The candidate could not preserve the same continuous, level girdle.".into());
    }
    for (before, after) in source.tiers.iter().zip(&document.tiers) {
        if (before.spec.offset - after.spec.offset).abs() > 1e-10 {
            changes.push(format!(
                "{}: linked depth {:.4} to {:.4} mm.",
                after.name,
                before.spec.offset * MM_PER_UNIT,
                after.spec.offset * MM_PER_UNIT
            ));
        }
    }
    Ok(TransformCandidate {
        document,
        changes,
        split_tiers: 0,
    })
}
