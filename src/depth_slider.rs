//! A full-range depth slider with relative, physical-unit fine dragging.
use eframe::egui::{self, Event, PointerButton, Pos2, Rect};

#[derive(Clone, Copy)]
struct Drag {
    x: f32,
    value: f64,
    fine: bool,
}
#[derive(Default)]
pub struct DepthSlider {
    drag: Option<Drag>,
    last_frame: Option<u64>,
    last_shift: bool,
    pub rect: Option<Rect>,
}
impl DepthSlider {
    pub fn show(&mut self, ui: &mut egui::Ui, value: f64, limit: f64) -> Option<f64> {
        let (rect, response) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), 24.0),
            egui::Sense::click_and_drag(),
        );
        self.rect = Some(rect);
        let track = rect.shrink2(egui::vec2(8.0, 0.0));
        let events = ui.input(|i| i.events.clone());
        let allow_start=events.iter().any(|e|matches!(e,Event::PointerButton{pos,pressed:true,button:PointerButton::Primary,..} if ui.ctx().layer_id_at(*pos)==Some(ui.layer_id())));
        let changed = self.input(
            track,
            &events,
            ui.is_enabled(),
            allow_start,
            ui.input(|i| i.modifiers.shift),
            ui.ctx().cumulative_frame_nr(),
            value,
            limit,
        );
        let shown = changed.unwrap_or(value).clamp(-limit, limit);
        let x = egui::lerp(track.x_range(), ((shown + limit) / (2.0 * limit)) as f32);
        let y = rect.center().y;
        let painter = ui.painter_at(rect);
        painter.rect_filled(
            Rect::from_min_max(
                egui::pos2(track.left(), y - 3.0),
                egui::pos2(track.right(), y + 3.0),
            ),
            3.0,
            ui.visuals().extreme_bg_color,
        );
        painter.rect_filled(
            Rect::from_min_max(egui::pos2(track.left(), y - 3.0), egui::pos2(x, y + 3.0)),
            3.0,
            egui::Color32::from_rgb(56, 116, 109),
        );
        let visuals = ui.style().interact(&response);
        painter.circle_filled(Pos2::new(x, y), 7.0, visuals.bg_fill);
        painter.circle_stroke(Pos2::new(x, y), 7.0, visuals.fg_stroke);
        response.on_hover_text("Click or drag to set depth. Hold Shift while dragging for 0.0001 mm per point of movement. Press or release Shift during a drag without jumping.");
        changed
    }
    #[allow(clippy::too_many_arguments)]
    fn input(
        &mut self,
        rect: Rect,
        events: &[Event],
        enabled: bool,
        allow_start: bool,
        shift: bool,
        frame: u64,
        value: f64,
        limit: f64,
    ) -> Option<f64> {
        if !enabled {
            self.drag = None;
            return None;
        }
        if self.last_frame == Some(frame) {
            return None;
        }
        self.last_frame = Some(frame);
        // egui's live state is authoritative when no transition is in this
        // batch. With transitions, replay from the previous batch in order.
        let has_transition = events
            .iter()
            .any(|e| matches!(e, Event::ModifiersChanged(_)));
        let mut fine = if has_transition {
            self.last_shift
        } else {
            shift
        };
        let mut result = None;
        let mut seen_transition = false;
        for event in events {
            match *event {
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers,
                } if allow_start && rect.expand2(egui::vec2(8.0, 0.0)).contains(pos) => {
                    // A false per-button snapshot must not erase an active
                    // Shift transition/live state. Allow a positive snapshot
                    // as a fallback only when no transition was delivered.
                    if !seen_transition {
                        fine |= modifiers.shift;
                    }
                    let v = if fine {
                        value
                    } else {
                        (-limit + 2.0 * limit * ((pos.x - rect.left()) / rect.width()) as f64)
                            .clamp(-limit, limit)
                    };
                    self.drag = Some(Drag {
                        x: pos.x,
                        value: v,
                        fine,
                    });
                    if !fine {
                        result = Some(v);
                    }
                }
                Event::PointerMoved(pos) => {
                    if let Some(d) = &mut self.drag {
                        let speed = if fine {
                            0.0001
                        } else {
                            2.0 * limit / rect.width() as f64
                        };
                        d.value = (d.value + (pos.x - d.x) as f64 * speed).clamp(-limit, limit);
                        d.x = pos.x;
                        d.fine = fine;
                        result = Some(d.value);
                    }
                }
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: false,
                    modifiers: _,
                } => {
                    if let Some(d) = self.drag.take() {
                        // Mouse-up finishes the last drag segment. Releasing
                        // Shift first must not reinterpret its remaining motion
                        // as a coarse move and jump the cutting plane.
                        let speed = if fine || d.fine {
                            0.0001
                        } else {
                            2.0 * limit / rect.width() as f64
                        };
                        result =
                            Some((d.value + (pos.x - d.x) as f64 * speed).clamp(-limit, limit));
                    }
                }
                Event::WindowFocused(false) => self.drag = None,
                Event::ModifiersChanged(modifiers) => {
                    fine = modifiers.shift;
                    seen_transition = true;
                }
                _ => {}
            }
        }
        self.last_shift = fine;
        result.map(|v| (v * 10000.0).round() / 10000.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rect() -> Rect {
        Rect::from_min_size(Pos2::ZERO, egui::vec2(200.0, 24.0))
    }
    #[test]
    fn fine_drag_preserves_submillimeter_motion_after_leaving_window() {
        let mut s = DepthSlider::default();
        s.input(
            rect(),
            &[button(100., true, true), Event::PointerGone],
            true,
            true,
            true,
            0,
            3.,
            10.,
        );
        assert_eq!(
            s.input(
                rect(),
                &[Event::PointerMoved(egui::pos2(-100., -30.))],
                true,
                false,
                true,
                1,
                3.,
                10.
            ),
            Some(2.98)
        );
        assert_eq!(
            s.input(
                rect(),
                &[button(-110., false, true)],
                true,
                false,
                true,
                2,
                2.98,
                10.
            ),
            Some(2.979)
        );
        assert_eq!(
            s.input(
                rect(),
                &[Event::PointerMoved(egui::pos2(-150., -30.))],
                true,
                false,
                true,
                3,
                2.979,
                10.
            ),
            None
        );
    }
    fn button(x: f32, pressed: bool, shift: bool) -> Event {
        Event::PointerButton {
            pos: egui::pos2(x, 12.0),
            button: PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers {
                shift,
                ..Default::default()
            },
        }
    }
    #[test]
    fn active_shift_is_not_overridden_by_stale_mouse_or_key_snapshots() {
        let mut s = DepthSlider::default();
        let press = [
            Event::ModifiersChanged(egui::Modifiers::SHIFT),
            button(180.0, true, false),
        ];
        assert!(
            s.input(rect(), &press, true, true, true, 0, 3.0, 10.0)
                .is_none(),
            "A stale button snapshot must not jump to the coarse track value"
        );
        let events = [
            Event::Key {
                key: egui::Key::A,
                physical_key: None,
                pressed: false,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            },
            Event::PointerMoved(egui::pos2(200.0, 12.0)),
        ];
        assert_eq!(
            s.input(rect(), &events, true, true, true, 1, 3.0, 10.0),
            Some(3.002)
        );
    }
    #[test]
    fn releasing_shift_before_mouse_up_does_not_add_a_coarse_tail() {
        let mut s = DepthSlider::default();
        s.input(
            rect(),
            &[button(180.0, true, true)],
            true,
            true,
            true,
            0,
            3.0,
            10.0,
        );
        assert_eq!(
            s.input(
                rect(),
                &[Event::PointerMoved(egui::pos2(190.0, 12.0))],
                true,
                true,
                true,
                1,
                3.0,
                10.0
            ),
            Some(3.001)
        );
        let end = [
            Event::ModifiersChanged(egui::Modifiers::NONE),
            button(191.0, false, false),
        ];
        assert_eq!(
            s.input(rect(), &end, true, true, false, 2, 3.001, 10.0),
            Some(3.0011)
        );
    }
    #[test]
    fn shift_press_keeps_depth_then_moves_in_physical_fine_increments() {
        let mut slider = DepthSlider::default();
        assert!(
            slider
                .input(
                    rect(),
                    &[button(180.0, true, true)],
                    true,
                    true,
                    true,
                    0,
                    3.0,
                    10.0
                )
                .is_none()
        );
        let v = slider
            .input(
                rect(),
                &[
                    Event::PointerMoved(egui::pos2(200.0, 12.0)),
                    button(200.0, false, true),
                ],
                true,
                true,
                true,
                1,
                3.0,
                10.0,
            )
            .unwrap();
        assert!((v - 3.002).abs() < 1e-10);
    }
    #[test]
    fn modifier_changes_are_relative_and_do_not_jump_to_the_pointer() {
        let mut s = DepthSlider::default();
        assert_eq!(
            s.input(
                rect(),
                &[button(100.0, true, false)],
                true,
                true,
                false,
                0,
                0.0,
                10.0
            ),
            Some(0.0)
        );
        assert_eq!(
            s.input(
                rect(),
                &[Event::PointerMoved(egui::pos2(120.0, 12.0))],
                true,
                true,
                false,
                1,
                0.0,
                10.0
            ),
            Some(2.0)
        );
        assert_eq!(
            s.input(
                rect(),
                &[
                    Event::ModifiersChanged(egui::Modifiers::SHIFT),
                    Event::PointerMoved(egui::pos2(140.0, 12.0))
                ],
                true,
                true,
                true,
                2,
                2.0,
                10.0
            ),
            Some(2.002)
        );
        assert_eq!(
            s.input(
                rect(),
                &[
                    Event::ModifiersChanged(egui::Modifiers::NONE),
                    Event::PointerMoved(egui::pos2(150.0, 12.0))
                ],
                true,
                true,
                false,
                3,
                2.002,
                10.0
            ),
            Some(3.002)
        );
    }
    #[test]
    fn quick_drag_clamps_and_layout_repasses_do_not_replay_it() {
        let mut s = DepthSlider::default();
        let events = [
            button(100.0, true, false),
            Event::PointerMoved(egui::pos2(500.0, 12.0)),
            button(500.0, false, false),
        ];
        assert_eq!(
            s.input(rect(), &events, true, true, false, 0, 0.0, 10.0),
            Some(10.0)
        );
        assert!(
            s.input(rect(), &events, true, true, false, 0, 10.0, 10.0)
                .is_none()
        );
        assert!(
            s.input(
                rect(),
                &[button(100.0, true, false)],
                false,
                true,
                false,
                1,
                0.0,
                10.0
            )
            .is_none()
        );
        assert!(
            s.input(
                rect(),
                &[button(100.0, true, false)],
                true,
                false,
                false,
                2,
                0.0,
                10.0
            )
            .is_none()
        );
    }
}
