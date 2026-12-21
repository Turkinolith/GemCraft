//! Shared stone properties. Lighting and render quality are deliberately separate.
use crate::{
    dispersion,
    optics::{MATERIALS, OpticalSettings},
};
use serde::{Deserialize, Serialize};

pub const GEM_A: &str =
    "https://gem-a.com/wp-content/uploads/2023/11/Gemmology-Diploma-Specifications.pdf";
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GemMaterial {
    pub name: String,
    pub ior: f32,
    pub dispersion_bg: f32,
    pub color: [u8; 3],
    pub specific_gravity: Option<f64>,
    #[serde(default)]
    pub custom_sg: bool,
}
impl Default for GemMaterial {
    fn default() -> Self {
        Self::preset(6, [255; 3]).expect("Compiled corundum preset")
    }
}
/// Specific gravity from the stone's row in `optics::MATERIALS`, accepting
/// the trade names older files and saved materials used.
pub fn density(name: &str) -> Option<(f64, &'static str)> {
    let canonical = match name {
        "Sapphire (Corundum)" | "Ruby (Corundum)" | "Corundum" => "Corundum (ruby / sapphire)",
        "Amethyst (Quartz)" | "Citrine (Quartz)" | "Smokey (Quartz)" => "Quartz",
        "Emerald (Beryl)" | "Aquamarine (Beryl)" | "Beryl" => "Beryl (emerald)",
        "Pyrope (Garnet)" => "Pyrope",
        "Tsavorite (Garnet)" => "Tsavorite",
        "Hessonite (Garnet)" => "Hessonite",
        "Spessartine (Garnet)" => "Spessartine",
        "Demantoid (Garnet)" => "Demantoid",
        "Rhodolite (Garnet)" => "Rhodolite",
        "Cubic Zirconia (CZ)" => "Cubic Zirconia",
        other => other,
    };
    MATERIALS
        .iter()
        .find(|m| m.name == canonical)
        .and_then(|m| m.sg)
}
impl GemMaterial {
    pub fn preset(index: usize, color: [u8; 3]) -> Option<Self> {
        let p = MATERIALS.get(index)?;
        Some(Self {
            name: p.name.into(),
            ior: p.ri,
            dispersion_bg: dispersion::preset(p.name).unwrap_or(0.),
            color,
            specific_gravity: density(p.name).map(|v| v.0),
            custom_sg: false,
        })
    }
    pub fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty()
            || self.name.len() > 128
            || self.name.chars().any(char::is_control)
            || self
                .specific_gravity
                .is_some_and(|sg| !sg.is_finite() || !(0.5..=25.).contains(&sg))
        {
            return Err("Material requires a name and finite SG between 0.5 and 25, or an explicitly unavailable SG.".into());
        }
        let mut s = OpticalSettings::default();
        self.apply_optics(&mut s);
        s.validate()
    }
    pub fn apply_optics(&self, s: &mut OpticalSettings) {
        s.ior = self.ior;
        s.dispersion_bg = self.dispersion_bg;
        s.stone_color_srgb = self.color;
    }
    pub fn capture_optics(&mut self, s: &OpticalSettings) {
        self.ior = s.ior;
        self.dispersion_bg = s.dispersion_bg;
        self.color = s.stone_color_srgb;
    }
    pub fn preset_index(&self) -> Option<usize> {
        MATERIALS.iter().position(|m| m.name == self.name)
    }
    pub fn density_source(&self) -> Option<&'static str> {
        density(&self.name)
            .filter(|v| {
                !self.custom_sg
                    && self
                        .specific_gravity
                        .is_some_and(|sg| (sg - v.0).abs() < 1e-8)
            })
            .map(|v| v.1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalog_shares_optical_properties_density_and_preserves_lighting() {
        let diamond = GemMaterial::preset(7, [30, 60, 90]).unwrap();
        assert_eq!(diamond.specific_gravity, Some(3.52));
        assert_eq!(diamond.dispersion_bg, 0.044);
        let mut s = OpticalSettings {
            light_intensity: 17.,
            ..Default::default()
        };
        diamond.apply_optics(&mut s);
        assert_eq!(s.ior, 2.42);
        assert_eq!(s.light_intensity, 17.);
        assert_eq!(s.stone_color_srgb, [30, 60, 90]);
        for i in 0..MATERIALS.len() {
            GemMaterial::preset(i, [255; 3])
                .unwrap()
                .validate()
                .unwrap();
        }
        let custom = GemMaterial {
            specific_gravity: None,
            ..diamond.clone()
        };
        custom.validate().unwrap();
        assert!(
            GemMaterial {
                specific_gravity: Some(f64::NAN),
                ..diamond
            }
            .validate()
            .is_err()
        );
    }
}
