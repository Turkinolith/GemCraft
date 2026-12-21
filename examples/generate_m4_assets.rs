//! Reproducible GemCraft-owned lighting examples; no reference app resources.
use gemcraft::{
    assets::{Library, Lighting, LightingMap},
    media::Frame,
    optics::OpticalSettings,
};
use std::{path::Path, sync::Arc};
fn main() {
    let out = Path::new("assets/examples");
    let mut image = Frame {
        width: 256,
        height: 256,
        rgba: Vec::with_capacity(256 * 256 * 4),
    };
    for y in 0..256 {
        for x in 0..256 {
            let dx = (x as f64 - 127.5) / 127.5;
            let dy = (y as f64 - 127.5) / 127.5;
            let base = if dx * dx + dy * dy <= 1. {
                let panel = (-((dx + 0.35).powi(2) + (dy + 0.25).powi(2)) / 0.07).exp();
                (35. + 200. * panel).round() as u8
            } else {
                0
            };
            image.rgba.extend([base, base, base, 255]);
        }
    }
    let bytes = image.png().unwrap();
    std::fs::write(out.join("Studio light map.png"), &bytes).unwrap();
    let map = LightingMap::from_png("Offset soft panel".into(), &bytes).unwrap();
    let s = OpticalSettings {
        environment: Some(Arc::new(map)),
        ..Default::default()
    };
    let mut l = Library::default();
    l.lighting
        .push(Lighting::from_settings("Offset soft panel".into(), &s));
    std::fs::write(out.join("Example lighting.json"), l.encode().unwrap()).unwrap();
}
