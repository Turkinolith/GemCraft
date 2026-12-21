//! Reference math and render-only inputs for a polished isotropic dielectric.
//! Authoritative cutting geometry never depends on these appearance settings.
use crate::geometry::{Solid, Vec3};

/// Fixed studio geometry and display response; only light direction/color/intensity vary.
pub const STUDIO_LIGHT_RADIUS_DEGREES: f32 = 18.0;
pub const STONE_COLOR_PATH_MM: f32 = 10.0;
const GEM_A_RI: &str =
    "https://gem-a.com/wp-content/uploads/2023/11/Gemmology-Diploma-Specifications.pdf";

/// One record per stone: every picker, render and calculator that names a
/// stone reads its optical and physical constants from this row.
pub struct MaterialPreset {
    pub name: &'static str,
    pub ri: f32,
    pub source: &'static str,
    /// B–G dispersion ("fire"), representative values from JTR's gemology
    /// text (`JTR_OPTICS`, Table 4-2). None where no value is recorded; never
    /// inferred from RI.
    pub dispersion_bg: Option<f32>,
    /// Specific gravity and its source, or None where no single value applies.
    pub sg: Option<(f64, &'static str)>,
}
const GEM_A_SG: &str =
    "https://gem-a.com/wp-content/uploads/2023/11/Gemmology-Diploma-Specifications.pdf";
/// JTR Certified Gemologist, "Optical Properties of Gemstones", Table 4-2.
const JTR_OPTICS: &str =
    "https://jtr.org/us/en/books/certified-gemologist/optical-properties-of-gemstones";
const HOM_BENITOITE: &str = "https://www.handbookofmineralogy.org/pdfs/benitoite.pdf";
const HOM_DANBURITE: &str = "https://www.handbookofmineralogy.org/pdfs/danburite.pdf";
/// Representative scalar RIs. Range presets use rounded midpoints; no anisotropy claim.
pub const MATERIALS: &[MaterialPreset] = &[
    MaterialPreset {
        name: "Quartz",
        ri: 1.549,
        source: "https://www.gia.edu/amethyst",
        dispersion_bg: Some(0.013),
        sg: Some((2.65, GEM_A_SG)),
    },
    MaterialPreset {
        name: "Beryl (emerald)",
        ri: 1.580,
        source: "https://www.gia.edu/emerald",
        dispersion_bg: Some(0.014),
        sg: Some((2.76, GEM_A_SG)),
    },
    MaterialPreset {
        name: "Topaz",
        ri: 1.623,
        source: "https://www.gia.edu/topaz",
        dispersion_bg: Some(0.014),
        sg: Some((3.54, GEM_A_SG)),
    },
    MaterialPreset {
        name: "Tourmaline",
        ri: 1.634,
        source: "https://www.gia.edu/tourmaline",
        dispersion_bg: Some(0.017),
        sg: Some((3.06, GEM_A_SG)),
    },
    MaterialPreset {
        name: "Peridot",
        ri: 1.670,
        source: "https://www.gia.edu/peridot",
        dispersion_bg: Some(0.020),
        sg: Some((3.34, GEM_A_SG)),
    },
    MaterialPreset {
        name: "Spinel",
        ri: 1.718,
        source: "https://www.gia.edu/spinel",
        dispersion_bg: Some(0.020),
        sg: Some((3.60, GEM_A_SG)),
    },
    MaterialPreset {
        name: "Corundum (ruby / sapphire)",
        ri: 1.766,
        source: "https://www.gia.edu/sapphire",
        dispersion_bg: Some(0.018),
        sg: Some((4.00, GEM_A_SG)),
    },
    MaterialPreset {
        name: "Diamond",
        ri: 2.420,
        source: "https://www.gia.edu/diamond",
        dispersion_bg: Some(0.044),
        sg: Some((3.52, GEM_A_SG)),
    },
    MaterialPreset {
        name: "Fluorite",
        ri: 1.435,
        source: GEM_A_RI,
        dispersion_bg: Some(0.007),
        sg: Some((3.18, GEM_A_SG)),
    },
    MaterialPreset {
        name: "Opal",
        ri: 1.430,
        source: GEM_A_RI,
        dispersion_bg: None,
        sg: Some((2.15, GEM_A_SG)),
    },
    MaterialPreset {
        name: "Apatite",
        ri: 1.635,
        source: GEM_A_RI,
        dispersion_bg: Some(0.013),
        sg: Some((3.20, GEM_A_SG)),
    },
    MaterialPreset {
        name: "Dioptase",
        ri: 1.681,
        source: "https://www.handbookofmineralogy.org/pdfs/dioptase.pdf",
        dispersion_bg: None,
        sg: Some((
            3.32,
            "https://www.handbookofmineralogy.org/pdfs/dioptase.pdf",
        )),
    },
    MaterialPreset {
        name: "Tanzanite",
        ri: 1.695,
        source: GEM_A_RI,
        dispersion_bg: Some(0.030),
        sg: Some((3.24, GEM_A_SG)),
    },
    MaterialPreset {
        name: "Pyrope",
        ri: 1.750,
        source: GEM_A_RI,
        dispersion_bg: Some(0.022),
        sg: Some((3.78, GEM_A_SG)),
    },
    MaterialPreset {
        name: "Tsavorite",
        ri: 1.740,
        source: GEM_A_RI,
        dispersion_bg: Some(0.027),
        sg: Some((3.64, GEM_A_SG)),
    },
    MaterialPreset {
        name: "Hessonite",
        ri: 1.740,
        source: GEM_A_RI,
        // Grossular; JTR lists 0.027 for the species (as tsavorite).
        dispersion_bg: Some(0.027),
        sg: Some((3.61, GEM_A_SG)),
    },
    MaterialPreset {
        name: "Rhodolite",
        ri: 1.753,
        source: "https://jtr.org/us/en/books/certified-gemologist/optical-properties-of-gemstones",
        dispersion_bg: Some(0.026),
        sg: None,
    },
    MaterialPreset {
        name: "Zircon",
        ri: 1.885,
        source: GEM_A_RI,
        dispersion_bg: Some(0.039),
        sg: Some((4.65, GEM_A_SG)),
    },
    MaterialPreset {
        name: "Spessartine",
        ri: 1.805,
        source: GEM_A_RI,
        dispersion_bg: Some(0.027),
        sg: Some((4.19, GEM_A_SG)),
    },
    MaterialPreset {
        name: "Demantoid",
        ri: 1.890,
        source: GEM_A_RI,
        dispersion_bg: Some(0.057),
        sg: Some((3.84, GEM_A_SG)),
    },
    MaterialPreset {
        name: "Cubic Zirconia",
        ri: 2.170,
        source: GEM_A_RI,
        dispersion_bg: Some(0.066),
        sg: Some((5.80, GEM_A_SG)),
    },
    MaterialPreset {
        name: "Moissanite",
        ri: 2.670,
        source: GEM_A_RI,
        dispersion_bg: Some(0.104),
        sg: Some((3.22, GEM_A_SG)),
    },
    MaterialPreset {
        name: "Rutile",
        ri: 2.753,
        source: "https://www.handbookofmineralogy.org/pdfs/rutile.pdf",
        dispersion_bg: None,
        sg: Some((4.23, "https://www.handbookofmineralogy.org/pdfs/rutile.pdf")),
    },
    // Additions below keep earlier preset indices stable. RI and SG are
    // midpoints of the Gem-A constants sheet ranges unless noted.
    MaterialPreset {
        name: "Chrysoberyl (alexandrite)",
        ri: 1.750,
        source: GEM_A_RI,
        dispersion_bg: Some(0.015),
        sg: Some((3.73, GEM_A_SG)),
    },
    MaterialPreset {
        name: "Iolite (cordierite)",
        ri: 1.550,
        source: GEM_A_RI,
        dispersion_bg: Some(0.017),
        sg: Some((2.59, GEM_A_SG)),
    },
    MaterialPreset {
        name: "Spodumene (kunzite)",
        ri: 1.670,
        source: GEM_A_RI,
        dispersion_bg: Some(0.017),
        sg: Some((3.18, GEM_A_SG)),
    },
    MaterialPreset {
        name: "Andalusite",
        ri: 1.635,
        source: GEM_A_RI,
        dispersion_bg: Some(0.016),
        sg: Some((3.18, GEM_A_SG)),
    },
    MaterialPreset {
        name: "Sphene (titanite)",
        ri: 1.965,
        source: GEM_A_RI,
        dispersion_bg: Some(0.051),
        sg: Some((3.50, GEM_A_SG)),
    },
    MaterialPreset {
        name: "Almandine",
        ri: 1.785,
        source: GEM_A_RI,
        dispersion_bg: Some(0.024),
        sg: Some((4.00, GEM_A_SG)),
    },
    MaterialPreset {
        name: "Scapolite",
        ri: 1.560,
        source: GEM_A_RI,
        dispersion_bg: Some(0.017),
        sg: Some((2.62, GEM_A_SG)),
    },
    MaterialPreset {
        name: "Feldspar (moonstone, sunstone, labradorite)",
        ri: 1.545,
        source: GEM_A_RI,
        // JTR lists 0.012 for both orthoclase moonstone and labradorite.
        dispersion_bg: Some(0.012),
        sg: Some((2.66, GEM_A_SG)),
    },
    MaterialPreset {
        name: "Diopside",
        ri: 1.685,
        source: GEM_A_RI,
        dispersion_bg: None,
        sg: Some((3.29, GEM_A_SG)),
    },
    MaterialPreset {
        name: "Kyanite",
        ri: 1.720,
        source: GEM_A_RI,
        dispersion_bg: None,
        sg: Some((3.65, GEM_A_SG)),
    },
    MaterialPreset {
        name: "Sinhalite",
        ri: 1.690,
        source: GEM_A_RI,
        dispersion_bg: None,
        sg: Some((3.49, GEM_A_SG)),
    },
    MaterialPreset {
        name: "Natural glass",
        ri: 1.500,
        source: GEM_A_RI,
        dispersion_bg: None,
        sg: Some((2.40, GEM_A_SG)),
    },
    MaterialPreset {
        name: "YAG",
        ri: 1.833,
        source: JTR_OPTICS,
        dispersion_bg: Some(0.028),
        sg: Some((4.60, GEM_A_SG)),
    },
    // Handbook of Mineralogy: mean of the ω and ε ranges; measured density.
    MaterialPreset {
        name: "Benitoite",
        ri: 1.780,
        source: HOM_BENITOITE,
        dispersion_bg: None,
        sg: Some((3.65, HOM_BENITOITE)),
    },
    // Handbook of Mineralogy: midpoint of the α–γ and measured density ranges.
    MaterialPreset {
        name: "Danburite",
        ri: 1.633,
        source: HOM_DANBURITE,
        dispersion_bg: None,
        sg: Some((2.98, HOM_DANBURITE)),
    },
    MaterialPreset {
        name: "Diaspore (zultanite)",
        ri: 1.726,
        source: JTR_OPTICS,
        dispersion_bg: Some(0.020),
        sg: None,
    },
    MaterialPreset {
        name: "GGG",
        ri: 1.970,
        source: JTR_OPTICS,
        dispersion_bg: Some(0.045),
        sg: None,
    },
    MaterialPreset {
        name: "Strontium titanate",
        ri: 2.409,
        source: JTR_OPTICS,
        dispersion_bg: Some(0.190),
        sg: None,
    },
];
pub fn srgb_to_linear(value: u8) -> f32 {
    let v = value as f32 / 255.0;
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct OpticalSettings {
    pub background_color_srgb: [u8; 3],
    pub environment: Option<std::sync::Arc<crate::assets::LightingMap>>,
    pub ior: f32,
    /// n(430.8 nm) - n(686.7 nm); zero retains the scalar fast path.
    pub dispersion_bg: f32,
    pub dispersion_enabled: bool,
    pub spectral_bands: u32,
    /// User's stone color, interpreted as transmission through a fixed 10 mm path.
    pub stone_color_srgb: [u8; 3],
    pub light_azimuth: f32,
    pub light_elevation: f32,
    pub light_color: [f32; 3],
    pub light_intensity: f32,
    pub max_bounces: u32,
}
impl Default for OpticalSettings {
    fn default() -> Self {
        Self {
            background_color_srgb: [0; 3],
            environment: None,
            ior: 1.76,
            dispersion_bg: 0.,
            dispersion_enabled: true,
            spectral_bands: 12,
            stone_color_srgb: [255; 3],
            light_azimuth: 35.0,
            light_elevation: 55.0,
            light_color: [1.0; 3],
            light_intensity: 8.0,
            max_bounces: 64,
        }
    }
}
impl OpticalSettings {
    pub fn validate(&self) -> Result<(), String> {
        crate::dispersion::validate(self.ior, self.dispersion_bg, self.spectral_bands)?;
        if self
            .environment
            .as_ref()
            .is_some_and(|m| m.rgb.len() != 256 * 256 * 3)
        {
            return Err("Invalid lighting map size.".into());
        }
        let within = |v: f32, lo: f32, hi: f32| v.is_finite() && (lo..=hi).contains(&v);
        if !within(self.ior, 1.0, 3.0)
            || !within(self.light_azimuth, -180.0, 180.0)
            || !within(self.light_elevation, -90.0, 90.0)
            || self.light_color.iter().any(|&v| !within(v, 0.0, 1.0))
            || !within(self.light_intensity, 0.0, 100.0)
            || !(8..=256).contains(&self.max_bounces)
        {
            return Err("Optical settings are outside their supported finite ranges.".into());
        }
        Ok(())
    }
    pub fn absorption_per_mm(&self) -> [f32; 3] {
        self.stone_color_srgb
            .map(|c| -srgb_to_linear(c).max(1e-6).ln() / STONE_COLOR_PATH_MM)
    }
    pub fn light_direction(&self) -> Vec3 {
        let a = (self.light_azimuth as f64).to_radians();
        let e = (self.light_elevation as f64).to_radians();
        Vec3::new(e.cos() * a.sin(), e.cos() * a.cos(), e.sin())
    }
}

/// Unpolarized power reflectance. cos_i is nonnegative; eta_i/eta_t are absolute IORs.
pub fn fresnel(cos_i: f64, eta_i: f64, eta_t: f64) -> f64 {
    if eta_i == eta_t {
        return 0.0;
    }
    let c = cos_i.clamp(0.0, 1.0);
    let sin_t2 = (eta_i / eta_t).powi(2) * (1.0 - c * c);
    if sin_t2 >= 1.0 {
        return 1.0;
    }
    let ct = (1.0 - sin_t2).sqrt();
    let rs = (eta_i * c - eta_t * ct) / (eta_i * c + eta_t * ct);
    let rp = (eta_t * c - eta_i * ct) / (eta_t * c + eta_i * ct);
    0.5 * (rs * rs + rp * rp)
}

/// Ray travel direction; normal faces the incident medium. None denotes TIR.
pub fn refract(direction: Vec3, normal: Vec3, eta_i: f64, eta_t: f64) -> Option<Vec3> {
    let c = (-direction.dot(normal)).clamp(0.0, 1.0);
    let eta = eta_i / eta_t;
    let k = 1.0 - eta * eta * (1.0 - c * c);
    (k >= 0.0).then(|| (direction * eta + normal * (eta * c - k.sqrt())).normalized())
}

pub fn transmittance(coefficient_per_mm: f64, distance_mm: f64) -> f64 {
    (-coefficient_per_mm * distance_mm).exp()
}

/// Intersection of outward convex half-spaces n.p <= d; normalized unit ray.
/// Returns entry/exit distance, including a negative entry for an inside origin.
pub fn interval(solid: &Solid, origin: Vec3, direction: Vec3) -> Option<(f64, f64)> {
    let mut near = f64::NEG_INFINITY;
    let mut far = f64::INFINITY;
    for face in &solid.faces {
        let denom = direction.dot(face.normal);
        let distance = (face.vertices[0] - origin).dot(face.normal);
        if denom.abs() < 1e-12 {
            if distance < 0.0 {
                return None;
            }
        } else if denom < 0.0 {
            near = near.max(distance / denom);
        } else {
            far = far.min(distance / denom);
        }
        if near > far {
            return None;
        }
    }
    (far > 0.0).then_some((near, far))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stone_color_maps_to_physical_transmission_with_neutral_white_and_finite_black() {
        let mut settings = OpticalSettings::default();
        assert_eq!(settings.absorption_per_mm(), [0.0; 3]);
        settings.stone_color_srgb = [64, 128, 255];
        let a = settings.absorption_per_mm();
        assert!((a[0] - 0.297068).abs() < 0.00001);
        assert!((a[1] - 0.153313).abs() < 0.00001);
        for (coefficient, color) in a.into_iter().zip(settings.stone_color_srgb) {
            assert!(
                (transmittance(coefficient as f64, STONE_COLOR_PATH_MM as f64)
                    - srgb_to_linear(color) as f64)
                    .abs()
                    < 1e-7
            );
        }
        settings.stone_color_srgb = [0; 3];
        assert!(
            settings
                .absorption_per_mm()
                .iter()
                .all(|a| a.is_finite() && *a > 1.0)
        );
        settings.validate().unwrap();
    }
    #[test]
    fn material_catalog_has_primary_sources_and_valid_independent_refractive_indices() {
        assert_eq!(MATERIALS.len(), 41);
        for m in MATERIALS {
            assert!(
                [
                    "https://www.gia.edu/",
                    "https://gem-a.com/",
                    "https://www.handbookofmineralogy.org/",
                    "https://jtr.org/"
                ]
                .iter()
                .any(|s| m.source.starts_with(s))
            );
            let settings = OpticalSettings {
                ior: m.ri,
                stone_color_srgb: [40, 100, 200],
                ..Default::default()
            };
            settings.validate().unwrap();
            assert_eq!(
                settings.light_intensity,
                OpticalSettings::default().light_intensity
            );
        }
        assert_eq!(
            MATERIALS.iter().find(|m| m.name == "Diamond").unwrap().ri,
            2.420
        );
        assert_eq!(
            MATERIALS.iter().find(|m| m.name == "Spinel").unwrap().ri,
            1.718
        );
        let mut names = std::collections::HashSet::new();
        let approved = |url: &str| {
            [
                "https://www.gia.edu/",
                "https://gem-a.com/",
                "https://www.handbookofmineralogy.org/",
                "https://jtr.org/",
            ]
            .iter()
            .any(|s| url.starts_with(s))
        };
        for m in MATERIALS {
            assert!(names.insert(m.name), "Duplicate stone {}", m.name);
            if let Some(fire) = m.dispersion_bg {
                crate::dispersion::validate(m.ri, fire, 12)
                    .unwrap_or_else(|e| panic!("{}: {e}", m.name));
            }
            if let Some((sg, source)) = m.sg {
                assert!((1.0..=8.0).contains(&sg) && approved(source), "{}", m.name);
            }
        }
        let fire = |name: &str| {
            MATERIALS
                .iter()
                .find(|m| m.name == name)
                .unwrap()
                .dispersion_bg
        };
        assert_eq!(fire("Demantoid"), Some(0.057));
        assert_eq!(fire("Strontium titanate"), Some(0.190));
        assert_eq!(
            fire("Benitoite"),
            None,
            "No published B–G value in the sources"
        );
    }
    #[test]
    fn fresnel_normal_brewster_grazing_and_reciprocity() {
        assert!((fresnel(1.0, 1.0, 1.5) - 0.04).abs() < 1e-14);
        assert!((fresnel(1.0, 1.0, 2.42) - (1.42_f64 / 3.42).powi(2)).abs() < 1e-14);
        let brewster = 1.5_f64.atan();
        assert!((fresnel(brewster.cos(), 1.0, 1.5) - 0.07396449704142012).abs() < 1e-13);
        assert_eq!(fresnel(0.0, 1.0, 1.5), 1.0);
        assert_eq!(fresnel(0.0, 1.0, 1.0), 0.0);
        let transmitted = ((30_f64.to_radians().sin()) / 1.5).asin();
        assert!(
            (fresnel(30_f64.to_radians().cos(), 1.0, 1.5) - fresnel(transmitted.cos(), 1.5, 1.0))
                .abs()
                < 1e-14
        );
    }
    #[test]
    fn snell_and_total_internal_reflection_match_analytical_angles() {
        let n = Vec3::new(0.0, 0.0, 1.0);
        let d = Vec3::new(0.5, 0.0, -3_f64.sqrt() / 2.0);
        let t = refract(d, n, 1.0, 1.5).unwrap();
        assert!((t.x - 1.0 / 3.0).abs() < 1e-14);
        assert!((t.length() - 1.0).abs() < 1e-14);
        let reverse = refract(-t, -n, 1.5, 1.0).unwrap();
        assert!((reverse + d).length() < 1e-14);
        let critical = (1.0_f64 / 1.5).asin();
        for (angle, tir) in [(critical - 0.00001, false), (critical + 0.00001, true)] {
            let d = Vec3::new(angle.sin(), 0.0, -angle.cos());
            assert_eq!(refract(d, n, 1.5, 1.0).is_none(), tir);
            assert_eq!(fresnel(angle.cos(), 1.5, 1.0) == 1.0, tir);
        }
    }
    #[test]
    fn convex_intervals_and_beer_lambert_use_physical_path_length() {
        let cube = Solid::cube();
        assert_eq!(
            interval(&cube, Vec3::new(0.0, 0.0, 4.0), Vec3::new(0.0, 0.0, -1.0)),
            Some((3.0, 5.0))
        );
        assert_eq!(
            interval(&cube, Vec3::default(), Vec3::new(1.0, 0.0, 0.0)),
            Some((-1.0, 1.0))
        );
        assert!(interval(&cube, Vec3::new(2.0, 0.0, 4.0), Vec3::new(0.0, 0.0, -1.0)).is_none());
        assert!(interval(&cube, Vec3::new(0.0, 0.0, 4.0), Vec3::new(0.0, 0.0, 1.0)).is_none());
        let half_per_10mm = 2_f64.ln() / 10.0;
        assert!((transmittance(half_per_10mm, 10.0) - 0.5).abs() < 1e-14);
        assert!((transmittance(half_per_10mm, 20.0) - 0.25).abs() < 1e-14);
        assert_eq!(transmittance(0.0, 1234.0), 1.0);
    }
    #[test]
    fn settings_reject_nonfinite_and_out_of_range_inputs() {
        let mut s = OpticalSettings::default();
        s.validate().unwrap();
        s.ior = f32::NAN;
        assert!(s.validate().is_err());
        s = OpticalSettings::default();
        s.max_bounces = 0;
        assert!(s.validate().is_err());
    }
}
