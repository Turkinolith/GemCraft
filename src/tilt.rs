//! Explicit unit-white diagnostic illumination, independent of studio lighting.
use crate::{
    geometry::Vec3, light_path::RayPath, optical_gpu::OpticalCamera, parametric::Document,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TiltConfig {
    pub range: u32,
    pub step: u32,
    pub resolution: u32,
    pub head_shadow: f32,
}
impl Default for TiltConfig {
    fn default() -> Self {
        Self {
            range: 30,
            step: 3,
            resolution: 128,
            head_shadow: 10.0,
        }
    }
}
impl TiltConfig {
    pub fn validate(self) -> Result<(), String> {
        if self.range > 90
            || !(1..=5).contains(&self.step)
            || !(32..=256).contains(&self.resolution)
            || !self.head_shadow.is_finite()
            || !(0.0..=30.0).contains(&self.head_shadow)
        {
            return Err("Analysis range, sampling or head-shadow angle is out of bounds.".into());
        }
        Ok(())
    }
    pub fn angles(self) -> Vec<i32> {
        let mut a = vec![0, self.range as i32, -(self.range as i32)];
        let mut n = self.step;
        while n < self.range {
            a.extend([n as i32, -(n as i32)]);
            n += self.step;
        }
        a.sort();
        a.dedup();
        a
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TiltAxis {
    X,
    Y,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiagnosticMode {
    Iso,
    Cosine,
    Window,
    HeadShadow,
    AngleRings,
}
impl DiagnosticMode {
    pub const ALL: [Self; 5] = [
        Self::Iso,
        Self::Cosine,
        Self::Window,
        Self::HeadShadow,
        Self::AngleRings,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Iso => "ISO",
            Self::Cosine => "Cosine",
            Self::Window => "Window",
            Self::HeadShadow => "Head shadow",
            Self::AngleRings => "Angle rings",
        }
    }
    pub fn code(self) -> u32 {
        match self {
            Self::Iso => 0,
            Self::Cosine => 1,
            Self::Window => 2,
            Self::HeadShadow => 3,
            Self::AngleRings => 4,
        }
    }
}
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Performance {
    pub values: [f64; 4],
    pub unresolved: f64,
    pub pixels: u32,
}
#[derive(Clone, Debug)]
pub struct TiltFrame {
    pub axis: TiltAxis,
    pub angle: i32,
    pub whole: Performance,
    pub table: Option<Performance>,
    pub size: u32,
    pub image: Vec<u8>,
}

pub fn camera(axis: TiltAxis, angle: i32, extent: f64) -> OpticalCamera {
    let a = (angle as f64).to_radians();
    let (right, up, eye) = match axis {
        TiltAxis::X => (
            Vec3::new(1., 0., 0.),
            Vec3::new(0., a.cos(), -a.sin()),
            Vec3::new(0., a.sin(), a.cos()),
        ),
        TiltAxis::Y => (
            Vec3::new(a.cos(), 0., -a.sin()),
            Vec3::new(0., 1., 0.),
            Vec3::new(a.sin(), 0., a.cos()),
        ),
    };
    OpticalCamera {
        right,
        up,
        eye,
        extent,
        zoom: 1.0,
    }
}
/// Only an authored horizontal upper facet is a table, never an uncut rough face.
pub fn table_height(doc: &Document) -> Option<f64> {
    doc.solid
        .faces
        .iter()
        .filter(|f| f.tier.is_some() && f.normal.z > 1. - 1e-7)
        .map(|f| f.vertices[0].z / doc.view_extent())
        .max_by(f64::total_cmp)
}
pub fn classify(direction: Vec3, eye: Vec3, half_angle: f64) -> [f64; 4] {
    let h = direction.dot(eye).clamp(-1., 1.);
    if h > 0.0 {
        [
            1.,
            h,
            0.,
            if half_angle > 0.0 && h >= half_angle.to_radians().cos() {
                1.
            } else {
                0.
            },
        ]
    } else {
        [0., 0., 1., 0.]
    }
}
pub fn reference(path: &RayPath, eye: Vec3, half_angle: f64) -> Performance {
    let mut values = [0.; 4];
    for i in &path.interactions {
        if let Some(d) = i.escape_direction {
            let v = classify(d, eye, half_angle);
            for c in 0..4 {
                values[c] += v[c] * i.escape_weight[0];
            }
        }
    }
    Performance {
        values,
        unresolved: path.residual[0],
        pixels: 1,
    }
}
pub fn stamp(
    doc: &Document,
    ior: f32,
    bounces: u32,
    config: TiltConfig,
    mode: DiagnosticMode,
) -> Vec<u8> {
    let mut key = Vec::new();
    key.extend((doc.invalid_count() as u64).to_le_bytes());
    for f in &doc.solid.faces {
        key.push(u8::from(f.tier.is_some()));
        key.extend((f.vertices.len() as u64).to_le_bytes());
        for v in std::iter::once(&f.normal).chain(&f.vertices) {
            for n in [v.x, v.y, v.z] {
                key.extend(n.to_le_bytes());
            }
        }
    }
    key.extend(ior.to_le_bytes());
    key.extend(bounces.to_le_bytes());
    key.extend(config.range.to_le_bytes());
    key.extend(config.step.to_le_bytes());
    key.extend(config.resolution.to_le_bytes());
    key.extend(config.head_shadow.to_le_bytes());
    key.extend(mode.code().to_le_bytes());
    key
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        geometry::Solid,
        light_path::{RaySeed, trace},
        optics::OpticalSettings,
    };
    #[test]
    fn angle_sampling_includes_zero_endpoints_and_zero_range_is_well_defined() {
        let c = TiltConfig::default();
        assert_eq!(c.angles().len(), 21);
        assert_eq!(TiltConfig { range: 0, ..c }.angles(), vec![0]);
        assert_eq!(
            TiltConfig {
                range: 7,
                step: 3,
                ..c
            }
            .angles(),
            vec![-7, -6, -3, 0, 3, 6, 7]
        );
        assert!(
            TiltConfig {
                resolution: 1024,
                ..c
            }
            .validate()
            .is_err()
        );
    }
    #[test]
    fn classification_and_parallel_slab_metrics_have_independent_closed_form() {
        let eye = Vec3::new(0., 0., 1.);
        assert_eq!(classify(eye, eye, 10.), [1., 1., 0., 1.]);
        assert_eq!(classify(-eye, eye, 10.), [0., 0., 1., 0.]);
        let p = trace(
            &Solid::cube(),
            RaySeed {
                origin: eye * 4.,
                direction: -eye,
            },
            &OpticalSettings {
                ior: 1.5,
                ..Default::default()
            },
        )
        .unwrap();
        let m = reference(&p, eye, 10.);
        let r = 0.04;
        assert!((m.values[0] - 2. * r / (1. + r)).abs() < 1e-12);
        assert!((m.values[2] - (1. - r) / (1. + r)).abs() < 1e-12);
        assert_eq!(m.values[0], m.values[1]);
        assert_eq!(m.values[0], m.values[3]);
    }
    #[test]
    fn tilt_bases_are_orthonormal_and_rough_is_not_a_table() {
        for axis in [TiltAxis::X, TiltAxis::Y] {
            for angle in [-90, -30, 0, 30, 90] {
                let c = camera(axis, angle, 1.);
                assert!((c.right.cross(c.up) - c.eye).length() < 1e-12);
                assert!(c.eye.dot(c.right).abs() < 1e-12);
            }
        }
        assert!(table_height(&Document::default()).is_none());
    }
}
