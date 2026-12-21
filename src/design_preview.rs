//! Fast CPU face-up preview of a cut stone for library browsing.
//! A few thousand rays per thumbnail; not a substitute for the GPU optical renderer.
use crate::{
    geometry::{Solid, Vec3},
    media::Frame,
    optics::{STONE_COLOR_PATH_MM, fresnel, refract, srgb_to_linear},
    parametric::MM_PER_UNIT,
};

/// Inputs that change how the stone looks, independent of its geometry.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub ior: f64,
    pub color_srgb: [u8; 3],
}

impl Default for Look {
    fn default() -> Self {
        Self {
            ior: 1.54,
            color_srgb: [255; 3],
        }
    }
}

const MAX_BOUNCES: usize = 14;
const MARGIN: f64 = 0.06;

/// Face-up, orthographic view straight down the table (-Z), as in a typical
/// design render: a bright surrounding dome with the viewer's dark head
/// shadow overhead. Pixels outside the outline are transparent.
pub fn face_up(solid: &Solid, look: Look, size: u32, samples: u32) -> Result<Frame, String> {
    if !(8..=1024).contains(&size) || !(1..=4).contains(&samples) {
        return Err("Preview size must be 8–1024 px with 1–4 samples per axis.".into());
    }
    if solid.faces.len() < 4 || !(1.0..=4.0).contains(&look.ior) {
        return Err("Preview needs a closed stone and a refractive index of 1–4.".into());
    }
    let vertices = solid.vertices();
    let (mut lo, mut hi) = (
        Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY),
        Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY),
    );
    for v in &vertices {
        lo = Vec3::new(lo.x.min(v.x), lo.y.min(v.y), lo.z.min(v.z));
        hi = Vec3::new(hi.x.max(v.x), hi.y.max(v.y), hi.z.max(v.z));
    }
    let span = (hi.x - lo.x).max(hi.y - lo.y);
    if !span.is_finite() || span <= 0.0 {
        return Err("Preview stone has no extent.".into());
    }
    let scale = span / (size as f64 * (1.0 - 2.0 * MARGIN));
    let center = ((lo.x + hi.x) * 0.5, (lo.y + hi.y) * 0.5);
    let absorption = look
        .color_srgb
        .map(|c| -(srgb_to_linear(c).max(1e-6) as f64).ln() / STONE_COLOR_PATH_MM as f64);
    let top = hi.z + 1.0;
    let mut rgba = vec![0u8; size as usize * size as usize * 4];
    let n = (samples * samples) as f64;
    for py in 0..size {
        for px in 0..size {
            let mut sum = [0.0; 3];
            let mut hits = 0u32;
            for sy in 0..samples {
                for sx in 0..samples {
                    let fx = px as f64 + (sx as f64 + 0.5) / samples as f64 - size as f64 * 0.5;
                    let fy = py as f64 + (sy as f64 + 0.5) / samples as f64 - size as f64 * 0.5;
                    // Image rows run top to bottom; +Y is up on the crown print-out view.
                    let origin = Vec3::new(center.0 + fx * scale, center.1 - fy * scale, top);
                    if let Some(c) = shade(solid, origin, look.ior, absorption) {
                        hits += 1;
                        for i in 0..3 {
                            sum[i] += c[i];
                        }
                    }
                }
            }
            if hits == 0 {
                continue;
            }
            let at = (py as usize * size as usize + px as usize) * 4;
            for i in 0..3 {
                rgba[at + i] = encode(sum[i] / hits as f64);
            }
            rgba[at + 3] = (hits as f64 / n * 255.0).round() as u8;
        }
    }
    let frame = Frame {
        width: size,
        height: size,
        rgba,
    };
    frame.validate()?;
    Ok(frame)
}

fn encode(linear: f64) -> u8 {
    // Gentle shoulder so bright dome reflections do not clip flat.
    let v = linear / (1.0 + 0.25 * linear);
    (v.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0).round() as u8
}

fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Radiance arriving from direction `d` (a ray leaving the stone).
fn environment(d: Vec3) -> f64 {
    if d.z <= 0.0 {
        return 0.03 + 0.05 * (1.0 + d.z).max(0.0);
    }
    let from_zenith = d.z.clamp(-1.0, 1.0).acos();
    let head = smoothstep(0.26, 0.46, from_zenith);
    let rise = smoothstep(0.0, 0.6, d.z);
    // Soft panels around the dome keep symmetric facets from reading identically.
    let azimuth = d.y.atan2(d.x);
    let panels = 0.78 + 0.22 * (3.0 * azimuth + 0.4).cos();
    0.03 + 0.9 * head * (0.2 + 0.8 * rise) * panels
}

fn reflect(d: Vec3, n: Vec3) -> Vec3 {
    d - n * (2.0 * d.dot(n))
}

/// Entry of a ray from outside a convex solid of outward half-spaces.
fn enter(solid: &Solid, o: Vec3, d: Vec3) -> Option<(f64, Vec3)> {
    let (mut near, mut far) = (f64::NEG_INFINITY, f64::INFINITY);
    let mut normal = None;
    for face in &solid.faces {
        let denom = d.dot(face.normal);
        let dist = (face.vertices[0] - o).dot(face.normal);
        if denom.abs() < 1e-12 {
            if dist < 0.0 {
                return None;
            }
        } else if denom < 0.0 {
            let t = dist / denom;
            if t > near {
                near = t;
                normal = Some(face.normal);
            }
        } else {
            far = far.min(dist / denom);
        }
        if near > far {
            return None;
        }
    }
    (near >= 0.0).then_some((near, normal?))
}

/// Nearest exit of a ray travelling inside the solid.
fn exit(solid: &Solid, o: Vec3, d: Vec3) -> Option<(f64, Vec3)> {
    let mut best: Option<(f64, Vec3)> = None;
    for face in &solid.faces {
        let denom = d.dot(face.normal);
        if denom <= 1e-12 {
            continue;
        }
        let t = ((face.vertices[0] - o).dot(face.normal) / denom).max(0.0);
        if best.is_none_or(|(b, _)| t < b) {
            best = Some((t, face.normal));
        }
    }
    best
}

fn shade(solid: &Solid, origin: Vec3, ior: f64, absorption: [f64; 3]) -> Option<[f64; 3]> {
    let down = Vec3::new(0.0, 0.0, -1.0);
    let (t, n) = enter(solid, origin, down)?;
    let cos = -down.dot(n);
    let surface = fresnel(cos, 1.0, ior);
    let mut out = [surface * environment(reflect(down, n)); 3];
    let mut weight = [1.0 - surface; 3];
    let mut p = origin + down * t;
    let mut d = refract(down, n, 1.0, ior)?;
    for _ in 0..MAX_BOUNCES {
        let (t, n) = exit(solid, p, d)?;
        let travelled = t * MM_PER_UNIT;
        for i in 0..3 {
            weight[i] *= (-absorption[i] * travelled).exp();
        }
        p = p + d * t;
        let cos_i = d.dot(n);
        let r = fresnel(cos_i, ior, 1.0);
        if let Some(leaving) = refract(d, n * -1.0, ior, 1.0) {
            let light = environment(leaving) * (1.0 - r);
            for i in 0..3 {
                out[i] += weight[i] * light;
            }
        }
        for w in &mut weight {
            *w *= r;
        }
        if weight.iter().all(|&w| w < 0.004) {
            break;
        }
        d = reflect(d, n);
    }
    Some(out)
}

/// Library-wide preview overrides: a stone colour and/or a material preset
/// (index into `optics::MATERIALS`) applied to every design's render.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Appearance {
    pub tint: Option<[u8; 3]>,
    pub material: Option<usize>,
}

impl Appearance {
    /// The design's material with these overrides; a preset keeps the design's colour.
    pub fn material_for(self, doc: &crate::parametric::Document) -> crate::material::GemMaterial {
        let own = doc.material();
        let mut material = self
            .material
            .and_then(|i| crate::material::GemMaterial::preset(i, own.color))
            .unwrap_or(own);
        if let Some(tint) = self.tint {
            material.color = tint;
        }
        material
    }

    /// Settings for the fast CPU preview.
    pub fn look(self, doc: &crate::parametric::Document) -> Look {
        let material = self.material_for(doc);
        let ior = material.ior as f64;
        Look {
            ior: if (1.0..=4.0).contains(&ior) {
                ior
            } else {
                1.54
            },
            color_srgb: material.color,
        }
    }
}

/// Overhead studio dome with the viewer's head shadow, as a lighting map for
/// the GPU tracer (its hemisphere is centred on a zenith light).
pub fn studio_dome() -> std::sync::Arc<crate::assets::LightingMap> {
    static DOME: std::sync::OnceLock<std::sync::Arc<crate::assets::LightingMap>> =
        std::sync::OnceLock::new();
    DOME.get_or_init(|| {
        let mut rgb = Vec::with_capacity(256 * 256 * 3);
        for y in 0..256 {
            for x in 0..256 {
                let dx = (x as f64 / 255.0 - 0.5) * 2.0;
                let dy = (0.5 - y as f64 / 255.0) * 2.0;
                let z = (1.0 - dx * dx - dy * dy).max(0.0).sqrt();
                let v = environment(Vec3::new(dx, dy, z)).min(1.0);
                let byte = (v.powf(1.0 / 2.2) * 255.0).round() as u8;
                rgb.extend([byte; 3]);
            }
        }
        std::sync::Arc::new(
            crate::assets::LightingMap::from_rgb("Library studio dome".into(), rgb)
                .expect("256 x 256 dome"),
        )
    })
    .clone()
}

/// Where the bench lamp sits by default: above the bench, beyond the stone,
/// facing a cutter on the -Y side (the gem render's default camera).
pub const BENCH_LAMP_AZIMUTH_DEGREES: f32 = -20.05;
pub const BENCH_LAMP_ELEVATION_DEGREES: f32 = 58.0;
const BENCH_VIEWER_YAW: f64 = 0.35;

fn bench_direction(azimuth_degrees: f64, elevation_degrees: f64) -> Vec3 {
    let (a, e) = (azimuth_degrees.to_radians(), elevation_degrees.to_radians());
    Vec3::new(e.cos() * a.sin(), e.cos() * a.cos(), e.sin())
}

/// Light around a stone on a jeweller's bench, as a cutter sees it, in the
/// stone frame (Z up): one broad daylight lamp, a dim room, and the cutter's
/// head and shoulders blocking the light from their side. The bench mat
/// itself is drawn by the renderer.
pub fn bench_environment(d: Vec3) -> f64 {
    if d.z <= 0.0 {
        return 0.0;
    }
    let angle = |a: Vec3, b: Vec3| a.dot(b).clamp(-1.0, 1.0).acos();
    let lamp = bench_direction(
        BENCH_LAMP_AZIMUTH_DEGREES as f64,
        BENCH_LAMP_ELEVATION_DEGREES as f64,
    );
    let viewer = Vec3::new(BENCH_VIEWER_YAW.sin(), -BENCH_VIEWER_YAW.cos(), 0.0);
    let head = (viewer * 62f64.to_radians().cos() + Vec3::new(0.0, 0.0, 62f64.to_radians().sin()))
        .normalized();
    let from_lamp = angle(d, lamp);
    let lamp_light = 1.0 - smoothstep(0.30, 0.40, from_lamp);
    let lamp_glow = 0.10 * (-(from_lamp / 0.75).powi(2)).exp();
    // Dim walls and ceiling, a little brighter overhead.
    let mut v = 0.035 + 0.06 * d.z + lamp_light + lamp_glow;
    // The cutter's head, then shoulders and body lower down on their side.
    v *= smoothstep(0.17, 0.25, angle(d, head));
    let horizontal = Vec3::new(d.x, d.y, 0.0);
    if horizontal.length() > 1e-6 {
        let side = angle(horizontal.normalized(), viewer);
        let body = (1.0 - smoothstep(0.45, 0.75, side)) * (1.0 - smoothstep(0.75, 0.95, d.z));
        v *= 1.0 - 0.7 * body;
    }
    v
}

/// [`bench_environment`] as a lighting map centred on the lamp, so the gem
/// render's light direction is the lamp (light azimuth and elevation above).
pub fn bench_light() -> std::sync::Arc<crate::assets::LightingMap> {
    static BENCH: std::sync::OnceLock<std::sync::Arc<crate::assets::LightingMap>> =
        std::sync::OnceLock::new();
    BENCH
        .get_or_init(|| {
            let z = bench_direction(
                BENCH_LAMP_AZIMUTH_DEGREES as f64,
                BENCH_LAMP_ELEVATION_DEGREES as f64,
            );
            let x = Vec3::new(0.0, 0.0, 1.0).cross(z).normalized();
            let y = z.cross(x);
            let mut rgb = Vec::with_capacity(256 * 256 * 3);
            for row in 0..256 {
                for col in 0..256 {
                    let dx = (col as f64 / 255.0 - 0.5) * 2.0;
                    let dy = (0.5 - row as f64 / 255.0) * 2.0;
                    let dz = (1.0 - dx * dx - dy * dy).max(0.0).sqrt();
                    let d = x * dx + y * dy + z * dz;
                    let v = bench_environment(d).min(1.0);
                    let byte = (v.powf(1.0 / 2.2) * 255.0).round() as u8;
                    rgb.extend([byte; 3]);
                }
            }
            std::sync::Arc::new(
                crate::assets::LightingMap::from_rgb("Jeweller's bench".into(), rgb)
                    .expect("256 x 256 bench map"),
            )
        })
        .clone()
}

/// Face-up orthographic path trace on the GPU: the design's material (RI,
/// dispersion and colour, with `appearance` overrides). With `studio`, it is
/// lit by the studio dome and only quality settings (dispersion, spectral
/// bands, bounces) come from `base`; otherwise `base` lighting is used as is,
/// so the stone looks as it does in the main optical view.
#[allow(clippy::too_many_arguments)]
pub fn optical_face_up(
    tracer: &crate::optical_gpu::Tracer,
    doc: &crate::parametric::Document,
    base: &crate::optics::OpticalSettings,
    appearance: Appearance,
    studio: bool,
    size: u32,
    samples: u32,
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<Frame, String> {
    let mut settings = if !studio {
        base.clone()
    } else {
        crate::optics::OpticalSettings {
            environment: Some(studio_dome()),
            light_azimuth: 0.0,
            light_elevation: 90.0,
            light_color: [1.0; 3],
            light_intensity: 1.5,
            background_color_srgb: [17, 23, 32],
            dispersion_enabled: base.dispersion_enabled,
            spectral_bands: base.spectral_bands,
            max_bounces: base.max_bounces,
            ..Default::default()
        }
    };
    appearance.material_for(doc).apply_optics(&mut settings);
    if settings.validate().is_err() {
        settings.ior = settings.ior.clamp(1.0, 3.0);
        settings.dispersion_bg = 0.0;
        settings.validate()?;
    }
    let extent = doc.view_extent();
    let reach = doc
        .solid
        .vertices()
        .iter()
        .map(|v| v.x.abs().max(v.y.abs()))
        .fold(0.0, f64::max);
    if !(reach > 0.0 && extent > 0.0) {
        return Err("Stone has no extent.".into());
    }
    // The orthographic frame spans 1 / (0.27 zoom) extents; leave a 6% margin.
    let zoom = extent / (0.27 * 2.0 * reach * (1.0 + 2.0 * MARGIN));
    let camera = crate::optical_gpu::OpticalCamera {
        right: Vec3::new(1.0, 0.0, 0.0),
        up: Vec3::new(0.0, 1.0, 0.0),
        eye: Vec3::new(0.0, 0.0, 1.0),
        extent,
        zoom,
    };
    crate::media::render(
        tracer, &doc.solid, camera, &settings, [size; 2], samples, cancel,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::Plane;

    fn round_brilliant_ish() -> Solid {
        let mut planes = vec![];
        for i in 0..8 {
            let a = i as f64 * std::f64::consts::TAU / 8.0;
            let (s, c) = a.sin_cos();
            let crown = 35f64.to_radians();
            let pav = 41f64.to_radians();
            planes.push(Plane {
                normal: Vec3::new(s * crown.sin(), c * crown.sin(), crown.cos()),
                offset: 0.72,
                tier: 0,
            });
            planes.push(Plane {
                normal: Vec3::new(s * pav.sin(), c * pav.sin(), -pav.cos()),
                offset: 0.62,
                tier: 1,
            });
            planes.push(Plane {
                normal: Vec3::new(s, c, 0.0),
                offset: 0.8,
                tier: 2,
            });
        }
        planes.push(Plane {
            normal: Vec3::new(0.0, 0.0, 1.0),
            offset: 0.35,
            tier: 3,
        });
        Solid::from_planes(&planes).unwrap()
    }

    #[test]
    fn face_up_preview_covers_the_outline_with_varied_brightness() {
        let solid = round_brilliant_ish();
        let frame = face_up(&solid, Look::default(), 64, 2).unwrap();
        let px = |x: usize, y: usize| &frame.rgba[(y * 64 + x) * 4..][..4];
        assert_eq!(px(0, 0)[3], 0, "corner lies outside the stone");
        assert_eq!(px(32, 32)[3], 255, "table centre is opaque");
        let lum: Vec<u8> = frame
            .rgba
            .chunks(4)
            .filter(|p| p[3] == 255)
            .map(|p| p[1])
            .collect();
        let (lo, hi) = (lum.iter().min().unwrap(), lum.iter().max().unwrap());
        assert!(hi - lo > 80, "expected facet contrast, got {lo}..{hi}");
        assert_eq!(
            frame.rgba,
            face_up(&solid, Look::default(), 64, 2).unwrap().rgba
        );
    }

    #[test]
    fn stone_colour_tints_transmitted_light() {
        let solid = round_brilliant_ish();
        let blue = face_up(
            &solid,
            Look {
                ior: 1.76,
                color_srgb: [60, 90, 230],
            },
            32,
            1,
        )
        .unwrap();
        let (r, b) = blue
            .rgba
            .chunks(4)
            .filter(|p| p[3] == 255)
            .fold((0u64, 0u64), |(r, b), p| (r + p[0] as u64, b + p[2] as u64));
        assert!(b > r * 2, "blue stone should read blue: r={r} b={b}");
    }

    #[test]
    fn appearance_overrides_material_and_colour_independently() {
        let doc = crate::persistence::load(std::path::Path::new(
            "assets/examples/Manual Square.gemcraft",
        ))
        .unwrap();
        let own = doc.material();
        assert_eq!(Appearance::default().material_for(&doc), own);
        let diamond = crate::optics::MATERIALS
            .iter()
            .position(|m| m.name == "Diamond")
            .unwrap();
        let as_diamond = Appearance {
            tint: None,
            material: Some(diamond),
        }
        .material_for(&doc);
        assert_eq!(as_diamond.ior, 2.42);
        assert_eq!(as_diamond.dispersion_bg, 0.044);
        assert_eq!(
            as_diamond.color, own.color,
            "A preset keeps the design colour"
        );
        let tinted = Appearance {
            tint: Some([1, 2, 3]),
            material: Some(diamond),
        };
        assert_eq!(tinted.material_for(&doc).color, [1, 2, 3]);
        assert_eq!(tinted.look(&doc).ior, 2.42_f32 as f64);
    }

    #[test]
    fn invalid_requests_are_rejected() {
        let solid = round_brilliant_ish();
        assert!(face_up(&solid, Look::default(), 4, 1).is_err());
        assert!(face_up(&solid, Look::default(), 64, 9).is_err());
        let look = Look {
            ior: f64::NAN,
            ..Look::default()
        };
        assert!(face_up(&solid, look, 64, 1).is_err());
    }
}
