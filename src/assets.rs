//! Portable appearance libraries; SG and editable geometry are never asset settings.
use crate::{media, optics::OpticalSettings, persistence};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fmt, path::Path, sync::Arc};
#[derive(Clone, PartialEq, Serialize)]
pub struct LightingMap {
    pub name: String,
    pub rgb: Vec<u8>,
    #[serde(skip)]
    pub hash: u64,
    #[serde(skip)]
    pub mean_packed: u32,
}
impl fmt::Debug for LightingMap {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LightingMap")
            .field("name", &self.name)
            .field("hash", &self.hash)
            .finish()
    }
}
impl<'de> Deserialize<'de> for LightingMap {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Raw {
            name: String,
            rgb: Vec<u8>,
        }
        let raw = Raw::deserialize(d)?;
        Self::from_rgb(raw.name, raw.rgb).map_err(serde::de::Error::custom)
    }
}
impl LightingMap {
    pub fn from_rgb(name: String, rgb: Vec<u8>) -> Result<Self, String> {
        if name.len() > 128 || rgb.len() != 256 * 256 * 3 {
            return Err(
                "Lighting maps need a name up to 128 bytes and 256 x 256 RGB pixels.".into(),
            );
        }
        let hash = rgb.iter().fold(0xcbf29ce484222325u64, |h, b| {
            (h ^ u64::from(*b)).wrapping_mul(0x100000001b3)
        }) | 1;
        let mut sum = [0.; 3];
        let mut count = 0.;
        for (i, p) in rgb.as_chunks::<3>().0.iter().enumerate() {
            let x = (i % 256) as f32 - 127.5;
            let y = (i / 256) as f32 - 127.5;
            if x * x + y * y <= 127.5 * 127.5 {
                for c in 0..3 {
                    sum[c] += crate::optics::srgb_to_linear(p[c]);
                }
                count += 1.;
            }
        }
        let mean_packed = sum.iter().enumerate().fold(0, |v, (c, s)| {
            v | (((s / count * 255.).round() as u32) << (8 * c))
        });
        Ok(Self {
            name,
            rgb,
            hash,
            mean_packed,
        })
    }
    pub fn from_png(name: String, bytes: &[u8]) -> Result<Self, String> {
        let image = media::decode_png(bytes)?;
        if image.width != 256 || image.height != 256 {
            return Err("Use a 256 x 256 PNG lighting map.".into());
        }
        Self::from_rgb(
            name,
            image
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|p| p[..3].iter().copied())
                .collect(),
        )
    }
    pub fn buffer(&self) -> Vec<u8> {
        let white = crate::optics::srgb_to_linear(128);
        self.rgb
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|p| {
                crate::optical_gpu::floats([
                    crate::optics::srgb_to_linear(p[0]) / white,
                    crate::optics::srgb_to_linear(p[1]) / white,
                    crate::optics::srgb_to_linear(p[2]) / white,
                    0.,
                ])
            })
            .collect()
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Material {
    pub name: String,
    pub ri: f32,
    #[serde(default)]
    pub dispersion_bg: f32,
    #[serde(default)]
    pub specific_gravity: Option<f64>,
    #[serde(default)]
    pub custom_sg: bool,
    pub color: [u8; 3],
    #[serde(default)]
    pub source_fields: BTreeMap<String, String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Lighting {
    #[serde(default)]
    pub background_color_srgb: [u8; 3],
    pub name: String,
    pub azimuth: f32,
    pub elevation: f32,
    pub color: [f32; 3],
    pub intensity: f32,
    pub map: Option<Arc<LightingMap>>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Library {
    pub version: u32,
    pub materials: Vec<Material>,
    pub lighting: Vec<Lighting>,
}
impl Default for Library {
    fn default() -> Self {
        Self {
            version: 1,
            materials: vec![],
            lighting: vec![],
        }
    }
}
impl Material {
    pub fn shared(&self) -> crate::material::GemMaterial {
        crate::material::GemMaterial {
            name: self.name.clone(),
            ior: self.ri,
            dispersion_bg: self.dispersion_bg,
            color: self.color,
            specific_gravity: if self.custom_sg {
                self.specific_gravity
            } else {
                self.specific_gravity
                    .or_else(|| crate::material::density(&self.name).map(|v| v.0))
            },
            custom_sg: self.custom_sg
                || self.specific_gravity.is_some_and(|sg| {
                    crate::material::density(&self.name).is_none_or(|d| (sg - d.0).abs() > 1e-8)
                }),
        }
    }
    pub fn apply(&self, s: &mut OpticalSettings) {
        s.ior = self.ri;
        s.dispersion_bg = self.dispersion_bg;
        s.stone_color_srgb = self.color;
    }
}
impl Lighting {
    pub fn from_settings(name: String, s: &OpticalSettings) -> Self {
        Self {
            background_color_srgb: s.background_color_srgb,
            name,
            azimuth: s.light_azimuth,
            elevation: s.light_elevation,
            color: s.light_color,
            intensity: s.light_intensity,
            map: s.environment.clone(),
        }
    }
    pub fn apply(&self, s: &mut OpticalSettings) {
        s.background_color_srgb = self.background_color_srgb;
        s.light_azimuth = self.azimuth;
        s.light_elevation = self.elevation;
        s.light_color = self.color;
        s.light_intensity = self.intensity;
        s.environment = self.map.clone();
    }
}
impl Library {
    pub fn validate(&self) -> Result<(), String> {
        if self.version != 1 || self.materials.len() > 256 || self.lighting.len() > 64 {
            return Err("Asset library version/count is unsupported.".into());
        }
        let valid_name =
            |n: &str| !n.trim().is_empty() && n.len() <= 128 && !n.chars().any(char::is_control);
        for m in &self.materials {
            m.shared().validate()?;
            if !valid_name(&m.name) || m.source_fields.len() > 32 {
                return Err("Invalid material name or legacy fields.".into());
            }
            let s = OpticalSettings {
                ior: m.ri,
                dispersion_bg: m.dispersion_bg,
                stone_color_srgb: m.color,
                ..Default::default()
            };
            s.validate()?;
        }
        for light in &self.lighting {
            if !valid_name(&light.name) {
                return Err("Invalid lighting profile name.".into());
            }
            let mut s = OpticalSettings::default();
            light.apply(&mut s);
            s.validate()?;
        }
        Ok(())
    }
    pub fn encode(&self) -> Result<Vec<u8>, String> {
        self.validate()?;
        let bytes = serde_json::to_vec(self).map_err(|e| e.to_string())?;
        if bytes.len() > 32 * 1024 * 1024 {
            return Err("Asset library exceeds 32 MiB.".into());
        }
        Ok(bytes)
    }
    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > 32 * 1024 * 1024 {
            return Err("Asset library exceeds 32 MiB.".into());
        }
        let library: Self = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        library.validate()?;
        Ok(library)
    }
    pub fn write(&self, path: &Path, replace: bool) -> Result<(), String> {
        if path.exists() && !replace {
            return Err("Approve replacing the asset library first.".into());
        }
        persistence::atomic_write(path, &self.encode()?, true).map_err(|e| e.to_string())
    }
    pub fn legacy_xml(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > 1024 * 1024 {
            return Err("Material XML exceeds 1 MiB.".into());
        }
        let mut reader = quick_xml::Reader::from_reader(bytes);
        let mut library = Self::default();
        let mut root = false;
        loop {
            match reader.read_event().map_err(|e| e.to_string())? {
                quick_xml::events::Event::Start(e)
                    if e.name().as_ref() == b"GemCutStudio_materials" =>
                {
                    root = true
                }
                quick_xml::events::Event::Empty(e) | quick_xml::events::Event::Start(e)
                    if e.name().as_ref() == b"material" =>
                {
                    if !root {
                        return Err("Expected GemCutStudio_materials root.".into());
                    }
                    let mut fields = BTreeMap::new();
                    for a in e.attributes() {
                        let a = a.map_err(|e| e.to_string())?;
                        fields.insert(
                            String::from_utf8_lossy(a.key.as_ref()).into_owned(),
                            a.decoded_and_normalized_value(
                                quick_xml::XmlVersion::Implicit1_0,
                                reader.decoder(),
                            )
                            .map_err(|e| e.to_string())?
                            .into_owned(),
                        );
                    }
                    let name = fields.get("name").ok_or("Material has no name.")?.clone();
                    let ri = fields
                        .get("ri")
                        .ok_or("Material has no RI.")?
                        .parse()
                        .map_err(|_| "Invalid material RI.")?;
                    let value = fields.get("color").map(String::as_str).unwrap_or("#FFFFFF");
                    if value.len() != 7 || !value.starts_with('#') || !value.is_ascii() {
                        return Err("Material color must be #RRGGBB.".into());
                    }
                    let mut color = [0; 3];
                    for (i, v) in color.iter_mut().enumerate() {
                        *v = u8::from_str_radix(&value[1 + i * 2..3 + i * 2], 16)
                            .map_err(|_| "Invalid material color.")?;
                    }
                    library.materials.push(Material {
                        name,
                        ri,
                        specific_gravity: None,
                        custom_sg: false,
                        dispersion_bg: fields
                            .get("dispersion")
                            .map(|v| {
                                v.parse::<f32>()
                                    .map_err(|_| "Invalid material dispersion.".to_owned())
                            })
                            .transpose()?
                            .unwrap_or(0.),
                        color,
                        source_fields: fields,
                    });
                    if library.materials.len() > 256 {
                        return Err("Too many imported materials.".into());
                    }
                }
                quick_xml::events::Event::Eof => break,
                _ => {}
            }
        }
        if !root {
            return Err("Expected GemCutStudio_materials root.".into());
        }
        library.validate()?;
        Ok(library)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    /// A material XML file in the legacy import format, written for these tests.
    const LEGACY: &[u8] = br##"<GemCutStudio_materials>
  <material name="Quartz" ri="1.54" dispersion="0.000" color="#FFFFFF" clarity="100" density="1"/>
  <material name="Amethyst (Quartz)" ri="1.54" dispersion="0.000" color="#B48CD2" clarity="100" density="1"/>
  <material name="Peridot" ri="1.67" dispersion="0.020" color="#B4D23C" clarity="100" density="1"/>
  <material name="Garnet" ri="1.76" dispersion="0.027" color="#8C1E28" clarity="90" density="1"/>
  <material name="Diamond" ri="2.42" dispersion="0.044" color="#FFFFFF" clarity="100" density="1"/>
</GemCutStudio_materials>"##;
    #[test]
    fn material_library_shares_catalog_density_and_custom_sg_without_using_legacy_density() {
        let mut l = Library::legacy_xml(LEGACY).unwrap();
        let i = l
            .materials
            .iter()
            .position(|m| m.name == "Diamond")
            .unwrap();
        assert_eq!(l.materials[i].source_fields["density"], "1");
        assert_eq!(l.materials[i].shared().specific_gravity, Some(3.52));
        l.materials[i].specific_gravity = Some(3.6);
        l.materials[i].custom_sg = true;
        let decoded = Library::decode(&l.encode().unwrap()).unwrap();
        let m = decoded.materials[i].shared();
        assert_eq!(m.specific_gravity, Some(3.6));
        assert!(m.custom_sg);
        assert!(m.density_source().is_none());
    }
    #[test]
    fn dispersion_profiles_round_trip_and_old_json_stays_scalar() {
        let mut l = Library::legacy_xml(LEGACY).unwrap();
        let i = l
            .materials
            .iter()
            .position(|m| m.name == "Diamond")
            .unwrap();
        assert_eq!(l.materials[i].dispersion_bg, 0.044);
        let mut s = OpticalSettings::default();
        l.materials[i].apply(&mut s);
        assert_eq!(s.dispersion_bg, 0.044);
        let mut encoded: serde_json::Value = serde_json::from_slice(&l.encode().unwrap()).unwrap();
        assert_eq!(
            Library::decode(&l.encode().unwrap()).unwrap().materials[i].dispersion_bg,
            0.044
        );
        encoded["materials"][i]
            .as_object_mut()
            .unwrap()
            .remove("dispersion_bg");
        assert_eq!(
            Library::decode(&serde_json::to_vec(&encoded).unwrap())
                .unwrap()
                .materials[i]
                .dispersion_bg,
            0.
        );
        l.materials[i].dispersion_bg = f32::INFINITY;
        assert!(l.validate().is_err());
    }
    #[test]
    fn assets_round_trip_validate_and_apply_independent_channels() {
        let mut l = Library::legacy_xml(LEGACY).unwrap();
        assert_eq!(l.materials.len(), 5);
        let mut s = OpticalSettings::default();
        let light = s.light_intensity;
        s.background_color_srgb = [32, 64, 128];
        l.materials[3].apply(&mut s);
        assert_eq!(s.light_intensity, light);
        assert_eq!(s.background_color_srgb, [32, 64, 128]);
        let map =
            Arc::new(LightingMap::from_rgb("White".into(), vec![128; 256 * 256 * 3]).unwrap());
        s.environment = Some(map);
        l.lighting.push(Lighting::from_settings("Test".into(), &s));
        let decoded = Library::decode(&l.encode().unwrap()).unwrap();
        let mut target = OpticalSettings::default();
        let ri = target.ior;
        decoded.lighting[0].apply(&mut target);
        assert_eq!(target.ior, ri);
        assert_eq!(target.background_color_srgb, [32, 64, 128]);
        let mut legacy: serde_json::Value = serde_json::from_slice(&l.encode().unwrap()).unwrap();
        legacy["lighting"][0]
            .as_object_mut()
            .unwrap()
            .remove("background_color_srgb");
        assert_eq!(
            Library::decode(&serde_json::to_vec(&legacy).unwrap())
                .unwrap()
                .lighting[0]
                .background_color_srgb,
            [0; 3]
        );
        assert_eq!(target.environment.unwrap().buffer().len(), 256 * 256 * 16);
        assert!(Library::decode(b"{}").is_err());
        assert!(LightingMap::from_rgb("bad".into(), vec![]).is_err());
    }
    #[test]
    fn library_writes_require_consent_keep_backup_and_report_missing_parent() {
        let path =
            std::env::temp_dir().join(format!("gemcraft-assets-{}.json", std::process::id()));
        let l = Library::legacy_xml(LEGACY).unwrap();
        std::fs::write(&path, b"old").unwrap();
        assert!(l.write(&path, false).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"old");
        l.write(&path, true).unwrap();
        assert_eq!(
            std::fs::read(path.with_extension("json.bak")).unwrap(),
            b"old"
        );
        assert_eq!(
            Library::decode(&std::fs::read(&path).unwrap())
                .unwrap()
                .materials
                .len(),
            5
        );
        assert!(l.write(&path.join("missing/assets.json"), false).is_err());
        std::fs::remove_file(path.with_extension("json.bak")).unwrap();
        std::fs::remove_file(path).unwrap();
    }
}
