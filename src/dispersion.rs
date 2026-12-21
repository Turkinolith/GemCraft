//! Gemological B–G dispersion, anchored at the sodium D line.
//! RGB appearance inputs are band approximations, not measured spectral data.
pub const D_NM: f64 = 589.3;
pub const B_NM: f64 = 686.7;
pub const G_NM: f64 = 430.8;
pub const MAX_BANDS: usize = 24;

/// Two-term Cauchy fit n(lambda) = A + B/lambda², wavelengths in micrometers.
pub fn coefficients(nd: f64, bg: f64) -> [f64; 2] {
    let inverse = |nm: f64| (1000. / nm).powi(2);
    let b = bg / (inverse(G_NM) - inverse(B_NM));
    [nd - b * inverse(D_NM), b]
}
pub fn index(nd: f64, bg: f64, nm: f64) -> f64 {
    let [a, b] = coefficients(nd, bg);
    a + b * (1000. / nm).powi(2)
}
pub fn maximum(nd: f32) -> f32 {
    let red_loss = f64::from(nd) - index(f64::from(nd), 1., 780.);
    // n(780) must remain at least one. Cap normal-dispersion approximations.
    ((f64::from(nd) - 1.) / red_loss).clamp(0., 0.4) as f32
}
pub fn validate(nd: f32, bg: f32, bands: u32) -> Result<(), String> {
    if !bg.is_finite()
        || !(0.0..=0.4).contains(&bg)
        || ![6, 12, 24].contains(&bands)
        || index(f64::from(nd), f64::from(bg), 780.) < 1. - 1e-6
        || index(f64::from(nd), f64::from(bg), 380.) > 4.
    {
        return Err("Dispersion requires 0–0.400 B–G, 6/12/24 bands and physical visible-light refractive indices (1–4).".into());
    }
    Ok(())
}
/// The stone's B–G dispersion from its row in `optics::MATERIALS`.
pub fn preset(name: &str) -> Option<f32> {
    crate::optics::MATERIALS
        .iter()
        .find(|m| m.name == name)
        .and_then(|m| m.dispersion_bg)
}
/// Fixed deterministic quadrature, with overlapping positive RGB response bands.
/// Each channel integrates to one, so a neutral nondispersive signal stays neutral.
/// This is an RGB-band reconstruction, not a CIE spectral colorimetric renderer.
pub fn bands(count: u32) -> Vec<[f32; 4]> {
    let mut bands = Vec::with_capacity(count as usize);
    let mut sum = [0f64; 3];
    for i in 0..count {
        let nm = 400. + 300. * (f64::from(i) + 0.5) / f64::from(count);
        let response = [(615., 38.), (545., 32.), (455., 28.)]
            .map(|(center, width)| (-0.5 * ((nm - center) / width).powi(2)).exp());
        for c in 0..3 {
            sum[c] += response[c];
        }
        bands.push([
            nm as f32,
            response[0] as f32,
            response[1] as f32,
            response[2] as f32,
        ]);
    }
    for b in &mut bands {
        for c in 0..3 {
            b[c + 1] /= sum[c] as f32;
        }
    }
    bands
}
/// Neutral small source for inspecting fire, using the existing lighting-map path.
pub fn inspection_light() -> std::sync::Arc<crate::assets::LightingMap> {
    let mut rgb = Vec::with_capacity(256 * 256 * 3);
    for y in 0..256 {
        for x in 0..256 {
            let r = ((x as f64 - 127.5).powi(2) + (y as f64 - 127.5).powi(2)).sqrt();
            let v = ((9. - r).clamp(0., 1.) * 128.).round() as u8;
            rgb.extend([v; 3]);
        }
    }
    std::sync::Arc::new(
        crate::assets::LightingMap::from_rgb("Small source for fire".into(), rgb)
            .expect("Fixed valid map"),
    )
}

/// Number of spotlights in [`fire_light`].
pub const FIRE_SPOTS: usize = 320;
/// Lamp direction for [`fire_light`]: the map is centred on the zenith.
pub const FIRE_LAMP_ELEVATION_DEGREES: f32 = 90.0;
/// Brightness for [`fire_light`]: spots read as bright flashes, the room as a dim grey.
pub const FIRE_INTENSITY: f32 = 6.0;

/// A ceiling of many tiny, bright spotlights over a dim room, like a jeweller's
/// display case. Fire needs small sources: a stone splits each spot's white
/// light into colours only a degree or two apart, and a larger source blurs
/// them back to white. Many spots at every height mean most facets catch one.
/// The viewer's head blocks the lights straight overhead.
///
/// The map is centred on the zenith (light elevation 90°). Spots follow a
/// golden-angle spiral over elevations 12–76°, evenly by solid angle, each
/// about 0.6° across.
pub fn fire_light() -> std::sync::Arc<crate::assets::LightingMap> {
    static FIRE: std::sync::OnceLock<std::sync::Arc<crate::assets::LightingMap>> =
        std::sync::OnceLock::new();
    FIRE.get_or_init(|| {
        const AMBIENT: f64 = 16.0;
        const RADIUS: f64 = 0.6;
        let mut value = vec![0.0f64; 256 * 256];
        for (i, v) in value.iter_mut().enumerate() {
            let (x, y) = ((i % 256) as f64, (i / 256) as f64);
            let (u, w) = (x / 255.0 * 2.0 - 1.0, 1.0 - y / 255.0 * 2.0);
            let r2 = u * u + w * w;
            // Outside the hemisphere stays black; the head shadows the zenith.
            *v = if r2 > 1.0 || r2 < 0.05 { 0.0 } else { AMBIENT };
        }
        let (lo, hi) = (12f64.to_radians().sin(), 76f64.to_radians().sin());
        for k in 0..FIRE_SPOTS {
            let t = (k as f64 + 0.5) / FIRE_SPOTS as f64;
            let elevation = (lo + (hi - lo) * t).asin();
            let azimuth = k as f64 * 2.399_963_229_728_653;
            // Centred on a pixel, so every spot is equally bright.
            let cx = ((elevation.cos() * azimuth.cos() * 0.5 + 0.5) * 255.0).round();
            let cy = ((0.5 - elevation.cos() * azimuth.sin() * 0.5) * 255.0).round();
            for y in (cy - 2.0).floor().max(0.0) as usize..=((cy + 2.0).ceil() as usize).min(255) {
                for x in
                    (cx - 2.0).floor().max(0.0) as usize..=((cx + 2.0).ceil() as usize).min(255)
                {
                    let d = ((x as f64 - cx).powi(2) + (y as f64 - cy).powi(2)).sqrt();
                    value[y * 256 + x] += 255.0 * (RADIUS + 0.5 - d).clamp(0.0, 1.0);
                }
            }
        }
        let rgb = value
            .iter()
            .flat_map(|v| [v.min(255.0).round() as u8; 3])
            .collect();
        std::sync::Arc::new(
            crate::assets::LightingMap::from_rgb("Spotlights for fire".into(), rgb)
                .expect("Fixed valid map"),
        )
    })
    .clone()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fire_light_has_many_small_bright_spots_over_a_dim_room() {
        let map = fire_light();
        assert_eq!(map.name, "Spotlights for fire");
        assert!(std::sync::Arc::ptr_eq(&map, &fire_light()), "built once");
        let pixels: Vec<&[u8]> = map.rgb.chunks(3).collect();
        let bright = pixels.iter().filter(|p| p[0] >= 200).count();
        // Each spot lights a pixel or two; the room is dim, never black.
        assert!((FIRE_SPOTS - 8..=FIRE_SPOTS).contains(&bright), "{bright}");
        let room = pixels.iter().filter(|p| p[0] > 0 && p[0] < 40).count();
        assert!(room > 256 * 256 / 2, "{room}");
        // The head blocks the zenith.
        assert_eq!(pixels[128 * 256 + 128][0], 0);
    }
    #[test]
    fn cauchy_anchor_and_gemological_interval_are_exact() {
        for (nd, bg) in [(1.549, 0.013), (2.42, 0.044), (2.67, 0.104)] {
            assert!((index(nd, bg, D_NM) - nd).abs() < 1e-12);
            assert!((index(nd, bg, G_NM) - index(nd, bg, B_NM) - bg).abs() < 1e-12);
            assert!(index(nd, bg, 450.) > index(nd, bg, 650.));
        }
        assert_eq!(index(1.5, 0., 450.), 1.5);
        assert!(validate(1., 0.044, 12).is_err());
        assert!(validate(2.42, f32::NAN, 12).is_err());
    }
    #[test]
    fn quadrature_is_positive_white_preserving_and_bounded() {
        for count in [6, 12, 24] {
            let b = bands(count);
            assert_eq!(b.len(), count as usize);
            for c in 1..4 {
                assert!((b.iter().map(|s| s[c]).sum::<f32>() - 1.).abs() < 1e-6);
            }
            assert!(
                b.iter()
                    .all(|s| s[0] > 400. && s[0] < 700. && s[1..].iter().all(|v| *v >= 0.))
            );
        }
        assert!(maximum(1.01) < 0.4);
        assert_eq!(maximum(2.42), 0.4);
    }
    #[test]
    fn prism_separates_wavelengths_and_critical_angle_is_wavelength_dependent() {
        use crate::{
            geometry::{Plane, Solid, Vec3},
            light_path::{RaySeed, trace},
            optics::{OpticalSettings, refract},
        };
        let a = 0.3f64.atan();
        let prism = Solid::cube()
            .clipped(Plane {
                normal: Vec3::new(0.3, 0., 1.).normalized(),
                offset: 0.5,
                tier: 1,
            })
            .unwrap();
        let mut deviations = vec![];
        for nm in [450., 650.] {
            let n = index(2.42, 0.044, nm);
            let path = trace(
                &prism,
                RaySeed {
                    origin: Vec3::new(0., 0., 4.),
                    direction: Vec3::new(0., 0., -1.),
                },
                &OpticalSettings {
                    ior: n as f32,
                    ..Default::default()
                },
            )
            .unwrap();
            let n = f64::from(n as f32);
            let escaped = path
                .interactions
                .iter()
                .find(|i| i.inside && i.escape_direction.is_some())
                .unwrap()
                .escape_direction
                .unwrap();
            let expected = (n * (a - (a.sin() / n).asin()).sin()).asin();
            assert!((escaped.x.abs().asin() - expected).abs() < 1e-8);
            deviations.push(expected);
        }
        assert!(deviations[0] > deviations[1]);
        let blue = index(2.42, 0.044, 450.);
        let red = index(2.42, 0.044, 650.);
        let theta = ((1. / blue).asin() + (1. / red).asin()) / 2.;
        let d = Vec3::new(theta.sin(), 0., theta.cos());
        let normal = Vec3::new(0., 0., -1.);
        assert!(refract(d, normal, blue, 1.).is_none());
        assert!(refract(d, normal, red, 1.).is_some());
    }
}
