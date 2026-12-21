//! Small, deterministic f64 diagnostic rays through the same convex dielectric
//! model as the GPU. Weights describe power, not tone-mapped pixel brightness.
use crate::{
    geometry::{Solid, Vec3},
    optics::{OpticalSettings, fresnel, refract},
    parametric::MM_PER_UNIT,
};

#[derive(Clone, Copy, Debug)]
pub struct RaySeed {
    pub origin: Vec3,
    pub direction: Vec3,
}

#[derive(Clone, Debug)]
pub struct Interaction {
    pub face: usize,
    pub start: Vec3,
    pub position: Vec3,
    pub normal: Vec3,
    pub incoming: Vec3,
    pub inside: bool,
    pub incidence_degrees: f64,
    pub reflectance: f64,
    pub incoming_weight: [f64; 3],
    pub tir: bool,
    pub escape_direction: Option<Vec3>,
    pub escape_weight: [f64; 3],
}

#[derive(Clone, Debug)]
pub struct RayPath {
    pub seed: RaySeed,
    pub interactions: Vec<Interaction>,
    pub escaped: [f64; 3],
    pub absorbed: [f64; 3],
    pub residual: [f64; 3],
    pub limit_reached: bool,
}

pub fn critical_angle(ior: f64) -> f64 {
    (1.0 / ior).asin().to_degrees()
}

fn hit(
    planes: &[(Vec3, f64)],
    origin: Vec3,
    direction: Vec3,
    inside: bool,
) -> Option<(usize, f64)> {
    let (mut near, mut far) = (f64::NEG_INFINITY, f64::INFINITY);
    let (mut near_face, mut far_face) = (0, 0);
    for (i, &(normal, offset)) in planes.iter().enumerate() {
        let denominator = normal.dot(direction);
        let distance = offset - normal.dot(origin);
        if denominator.abs() < 1e-12 {
            if distance < -1e-9 {
                return None;
            }
        } else {
            let t = distance / denominator;
            if denominator < 0.0 && t > near {
                near = t;
                near_face = i;
            }
            if denominator > 0.0 && t < far {
                far = t;
                far_face = i;
            }
        }
        if near > far {
            return None;
        }
    }
    if far <= 0.0 {
        return None;
    }
    if inside {
        Some((far_face, far))
    } else {
        (near > 0.0).then_some((near_face, near))
    }
}

/// Input origin must be outside a valid convex stone. Positions are geometry
/// units; absorption uses their physical mm scale. The render's normal offset
/// (2e-6 of normalized extent) is retained to avoid self-intersections.
pub fn trace(solid: &Solid, seed: RaySeed, settings: &OpticalSettings) -> Result<RayPath, String> {
    settings.validate()?;
    if solid.faces.is_empty()
        || solid.faces.len() > 2048
        || !seed.origin.finite()
        || !seed.direction.finite()
        || !seed.direction.length().is_finite()
        || !seed.origin.length().is_finite()
        || seed.direction.length() < 1e-12
        || solid.faces.iter().any(|f| {
            f.vertices.len() < 3
                || !f.normal.finite()
                || (f.normal.length() - 1.0).abs() > 1e-6
                || f.vertices.iter().any(|v| !v.finite())
        })
    {
        return Err(
            "A finite ray and a closed convex stone of at most 2048 faces are required.".into(),
        );
    }
    solid.validate_closed()?;
    let extent = solid
        .vertices()
        .iter()
        .map(|v| v.length())
        .fold(0.0_f64, f64::max);
    if !extent.is_finite() || extent < 1e-12 {
        return Err("Stone scale is too small for diagnostic tracing.".into());
    }
    let planes: Vec<_> = solid
        .faces
        .iter()
        .map(|f| (f.normal, f.normal.dot(f.vertices[0]) / extent))
        .collect();
    let mut origin = seed.origin / extent;
    if planes.iter().all(|&(n, d)| n.dot(origin) <= d + 1e-9) {
        return Err("Fire diagnostic rays from outside the stone.".into());
    }
    let mut direction = seed.direction.normalized();
    let mut start = seed.origin;
    let mut inside = false;
    let mut weight = [1.0; 3];
    let mut escaped = [0.0; 3];
    let absorption = settings.absorption_per_mm();
    let mut interactions = Vec::new();
    for _ in 0..settings.max_bounces {
        let Some((face, t)) = hit(&planes, origin, direction, inside) else {
            if interactions.is_empty() {
                return Err("Ray misses the stone. Choose a point within its outline.".into());
            }
            return Err(
                "Ray lost the convex boundary; choose a point away from a facet edge.".into(),
            );
        };
        if inside {
            for c in 0..3 {
                weight[c] *= (-f64::from(absorption[c]) * t * extent * MM_PER_UNIT).exp();
            }
        }
        let position = origin + direction * t;
        let outward = planes[face].0;
        let normal = if inside { -outward } else { outward };
        let (eta_i, eta_t) = if inside {
            (f64::from(settings.ior), 1.0)
        } else {
            (1.0, f64::from(settings.ior))
        };
        let cosine = (-direction.dot(normal)).clamp(0.0, 1.0);
        let r = fresnel(cosine, eta_i, eta_t);
        let transmitted = refract(direction, normal, eta_i, eta_t);
        let reflected = (direction - normal * (2.0 * direction.dot(normal))).normalized();
        let escape_direction = if inside { transmitted } else { Some(reflected) };
        let escape_fraction = if inside { 1.0 - r } else { r };
        let escape_weight = weight.map(|w| w * escape_fraction);
        for c in 0..3 {
            escaped[c] += escape_weight[c];
        }
        interactions.push(Interaction {
            face,
            start,
            position: position * extent,
            normal: outward,
            incoming: direction,
            inside,
            incidence_degrees: cosine.acos().to_degrees(),
            reflectance: r,
            incoming_weight: weight,
            tir: inside && transmitted.is_none(),
            escape_direction,
            escape_weight,
        });
        start = position * extent;
        if inside {
            weight = weight.map(|w| w * r);
            direction = reflected;
            origin = position + normal * 2e-6;
        } else {
            weight = weight.map(|w| w * (1.0 - r));
            if let Some(d) = transmitted {
                direction = d;
            }
            origin = position - normal * 2e-6;
            inside = true;
        }
        if weight.iter().all(|w| *w == 0.0) {
            break;
        }
    }
    let absorbed = std::array::from_fn(|c| (1.0 - escaped[c] - weight[c]).max(0.0));
    Ok(RayPath {
        seed,
        limit_reached: interactions.len() == settings.max_bounces as usize
            && weight.iter().any(|w| *w > 0.0),
        interactions,
        escaped,
        absorbed,
        residual: weight,
    })
}
