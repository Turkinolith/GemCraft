//! Reviewed shape editing, independent of uniform size and optical optimization.
use crate::{
    geometry::{Side, Vec3},
    operations::TransformCandidate,
    optimizer::{self, GirdleBand, Ratios},
    parametric::{Document, MM_PER_UNIT},
};

pub fn width(source: &Document) -> f64 {
    let xs = source
        .solid
        .faces
        .iter()
        .flat_map(|f| f.vertices.iter())
        .map(|p| p.x);
    let lo = xs.clone().fold(f64::INFINITY, f64::min);
    let hi = xs.fold(f64::NEG_INFINITY, f64::max);
    hi - lo
}
pub fn girdle_percent(source: &Document) -> Result<f64, String> {
    let b = optimizer::girdle_band(source)?;
    Ok((b.top - b.bottom) / width(source) * 100.)
}
fn thickness_map(p: Vec3, b: GirdleBand, thickness: f64) -> Vec3 {
    let delta = thickness - (b.top - b.bottom);
    Vec3::new(
        p.x,
        p.y,
        if p.z >= b.top {
            p.z + delta / 2.
        } else if p.z <= b.bottom {
            p.z - delta / 2.
        } else {
            let center = (b.top + b.bottom) / 2.;
            center + (p.z - center) * thickness / (b.top - b.bottom)
        },
    )
}
fn changes(source: &Document, document: &Document) -> Vec<String> {
    source.tiers.iter().zip(&document.tiers).filter(|(a,b)|a.spec!=b.spec || a.meets!=b.meets).map(|(a,b)| {
        let moved=a.meets.iter().zip(&b.meets).filter(|(x,y)|x!=y).count();
        format!("{}: angle {:.2}° to {:.2}°; depth {:.6} to {:.6} mm; {} meet position(s) updated, references retained.",a.name,a.spec.angle,b.spec.angle,a.spec.offset*MM_PER_UNIT,b.spec.offset*MM_PER_UNIT,moved)
    }).collect()
}
pub fn resize_girdle(source: &Document, percent: f64) -> Result<TransformCandidate, String> {
    let b = optimizer::girdle_band(source)?;
    if !percent.is_finite() || !(0.2..=20.).contains(&percent) {
        return Err("Girdle thickness must be 0.2 to 20 percent of the stone's X width.".into());
    }
    let thickness = width(source) * percent / 100.;
    if ((b.top - b.bottom) - thickness).abs() < source.view_extent() * 1e-12 {
        return Ok(TransformCandidate {
            document: source.working_copy(),
            changes: vec!["Girdle thickness is unchanged.".into()],
            split_tiers: 0,
        });
    }
    let delta = thickness - (b.top - b.bottom);
    let mut a = source.authoring();
    for tier in &mut a.tiers {
        tier.meets.clear();
        tier.override_depth = false;
        let n = tier.spec.reference_normal()?;
        if n.z.abs() < 1e-8 {
            continue;
        }
        let shift = if tier.spec.side == Side::Crown {
            delta / 2.
        } else {
            -delta / 2.
        };
        tier.spec.offset += n.z * shift;
    }
    let document = optimizer::mapped_candidate(source, a, |p| thickness_map(p, b, thickness))?;
    let actual = optimizer::girdle_band(&document)?;
    let tol = source.view_extent() * 2e-7;
    if ((actual.top - actual.bottom) - thickness).abs() > tol {
        return Err("Candidate does not reproduce the requested girdle thickness exactly.".into());
    }
    let mut report = vec![format!(
        "Girdle {:.6} to {:.6} percent of X width; {:.6} to {:.6} mm. Outline, angles, teeth and original rough stay fixed. Crown and pavilion move equally about the girdle midpoint.",
        (b.top - b.bottom) / width(source) * 100.,
        percent,
        (b.top - b.bottom) * MM_PER_UNIT,
        thickness * MM_PER_UNIT
    )];
    report.extend(changes(source, &document));
    Ok(TransformCandidate {
        document,
        changes: report,
        split_tiers: 0,
    })
}
pub fn tangent_ratios(source: &Document, ratios: Ratios) -> Result<TransformCandidate, String> {
    let document = optimizer::candidate(source, ratios)?;
    let mut report = vec![format!(
        "Pavilion tangent ratio {:.6}; crown tangent ratio {:.6}. Angles/depths change together; outline, girdle and original rough stay fixed. No optical objective is scored.",
        ratios.pavilion, ratios.crown
    )];
    report.extend(changes(source, &document));
    Ok(TransformCandidate {
        document,
        changes: report,
        split_tiers: 0,
    })
}
