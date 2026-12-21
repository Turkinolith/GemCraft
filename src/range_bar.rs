//! Two-ended percent range control. Crown increases upward, pavilion to the right.
use eframe::egui::{self, Pos2, Rect, Stroke};
#[derive(Clone, Copy)]
enum Part {
    Low,
    High,
    Band,
}
#[derive(Clone, Copy)]
struct Drag {
    part: Part,
    origin: f64,
    range: [f64; 2],
}
#[derive(Default)]
pub struct RangeBar {
    drag: Option<Drag>,
    pub rect: Option<Rect>,
    pub track: Option<Rect>,
}
impl RangeBar {
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        range: &mut [f64; 2],
        vertical: bool,
        length: f32,
    ) -> bool {
        let size = if vertical {
            egui::vec2(66., length)
        } else {
            egui::vec2(length, 38.)
        };
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
        self.rect = Some(rect);
        let track = if vertical {
            Rect::from_min_max(
                rect.min + egui::vec2(26., 20.),
                rect.max - egui::vec2(26., 20.),
            )
        } else {
            Rect::from_min_max(
                rect.min + egui::vec2(26., 17.),
                rect.max - egui::vec2(26., 9.),
            )
        };
        self.track = Some(track);
        if !ui.is_enabled() {
            self.drag = None;
        }
        let value = |p: Pos2| {
            let t = if vertical {
                (track.bottom() - p.y) / track.height()
            } else {
                (p.x - track.left()) / track.width()
            };
            0.5 + 1.5 * t as f64
        };
        let mut changed = false;
        if ui.is_enabled()
            && response.is_pointer_button_down_on()
            && self.drag.is_none()
            && let Some(origin) = ui.input(|i| i.pointer.press_origin())
        {
            let v = value(origin);
            let near = 1.5 * 9.
                / if vertical {
                    track.height()
                } else {
                    track.width()
                } as f64;
            let low = (v - range[0]).abs();
            let high = (v - range[1]).abs();
            let part = if low.min(high) < near || v < range[0] || v > range[1] {
                if low < high { Part::Low } else { Part::High }
            } else {
                Part::Band
            };
            let mut start = *range;
            if v < range[0] || v > range[1] {
                start = adjust(
                    start,
                    part,
                    v - if matches!(part, Part::Low) {
                        range[0]
                    } else {
                        range[1]
                    },
                );
                changed = start != *range;
                *range = start;
            }
            self.drag = Some(Drag {
                part,
                origin: v,
                range: start,
            });
        }
        if let Some(d) = self.drag
            && let Some(p) = response.interact_pointer_pos()
        {
            let delta = value(p) - d.origin;
            if delta.abs() > 1e-10 {
                let next = adjust(d.range, d.part, delta);
                changed |= next != *range;
                *range = next;
            }
        }
        if !ui.input(|i| i.pointer.primary_down()) || !ui.is_enabled() {
            self.drag = None;
        }
        let coordinate = |v: f64| {
            let t = ((v - 0.5) / 1.5) as f32;
            if vertical {
                egui::pos2(track.center().x, track.bottom() - t * track.height())
            } else {
                egui::pos2(track.left() + t * track.width(), track.center().y)
            }
        };
        let (a, b) = (coordinate(range[0]), coordinate(range[1]));
        let p = ui.painter_at(rect);
        p.rect_filled(track, 3., ui.visuals().extreme_bg_color);
        let band = if vertical {
            Rect::from_min_max(
                egui::pos2(track.left(), b.y),
                egui::pos2(track.right(), a.y),
            )
        } else {
            Rect::from_min_max(
                egui::pos2(a.x, track.top()),
                egui::pos2(b.x, track.bottom()),
            )
        };
        p.rect_filled(band, 2., egui::Color32::from_rgb(49, 119, 111));
        for c in [a, b] {
            let handle = Rect::from_center_size(
                c,
                if vertical {
                    egui::vec2(24., 6.)
                } else {
                    egui::vec2(6., 24.)
                },
            );
            p.rect_filled(handle, 2., ui.visuals().widgets.inactive.bg_fill);
            p.rect_stroke(
                handle,
                2.,
                Stroke::new(1., ui.visuals().text_color()),
                egui::StrokeKind::Inside,
            );
        }
        let font = egui::FontId::monospace(10.);
        let (low_pos, high_pos, low_align, high_align) = if vertical {
            (
                rect.center_bottom(),
                rect.center_top(),
                egui::Align2::CENTER_BOTTOM,
                egui::Align2::CENTER_TOP,
            )
        } else {
            (
                rect.left_top(),
                rect.right_top(),
                egui::Align2::LEFT_TOP,
                egui::Align2::RIGHT_TOP,
            )
        };
        p.text(
            low_pos,
            low_align,
            format!("{:.1}%", range[0] * 100.),
            font.clone(),
            ui.visuals().text_color(),
        );
        p.text(
            high_pos,
            high_align,
            format!("{:.1}%", range[1] * 100.),
            font,
            ui.visuals().text_color(),
        );
        response.on_hover_text("Drag either end to set its limit. Drag the filled band to move the whole range. Limits: 50-200%; minimum span: 1%.");
        changed
    }
}
fn adjust(mut range: [f64; 2], part: Part, delta: f64) -> [f64; 2] {
    let rounded = |v: f64| (v * 1000.).round() / 1000.;
    match part {
        Part::Low => range[0] = rounded(range[0] + delta).clamp(0.5, range[1] - 0.01),
        Part::High => range[1] = rounded(range[1] + delta).clamp(range[0] + 0.01, 2.),
        Part::Band => {
            let d = rounded(delta).clamp(0.5 - range[0], 2. - range[1]);
            range[0] += d;
            range[1] += d;
        }
    }
    range
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn endpoints_cannot_cross_and_band_keeps_span() {
        assert_eq!(adjust([0.8, 1.2], Part::Low, 1.), [1.19, 1.2]);
        assert_eq!(adjust([0.8, 1.2], Part::High, -1.), [0.8, 0.81]);
        for delta in [-10., -0.1, 0.1, 10.] {
            let r = adjust([0.8, 1.2], Part::Band, delta);
            assert!((r[1] - r[0] - 0.4).abs() < 1e-12);
            assert!(r[0] >= 0.5 && r[1] <= 2.);
        }
    }
}
