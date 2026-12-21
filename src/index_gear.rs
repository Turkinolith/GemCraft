//! A moving gear rim beneath a stationary selection pointer.
use eframe::egui::{self, Color32, Event, PointerButton, Pos2, Rect, Stroke};

const HEIGHT: f32 = 54.0;
const WIDTH: f32 = 240.0;
const GOLD: Color32 = Color32::from_rgb(245, 184, 99);

#[derive(Clone, Copy)]
struct Drag {
    start: Pos2,
    phase: f64,
    current_phase: f64,
    distance: f32,
    guide_target: Option<Option<u32>>,
}

#[derive(Default)]
pub struct IndexGear {
    pub rect: Option<Rect>,
    drag: Option<Drag>,
    last_frame: Option<u64>,
}

fn tooth_pitch(rect: Rect, gear: u32) -> f32 {
    (rect.width() / gear.clamp(1, 20) as f32).max(12.0)
}

fn tooth(phase: f64, gear: u32) -> u32 {
    phase.round().rem_euclid(gear as f64) as u32
}

fn guide_hit(
    pos: Pos2,
    rect: Rect,
    index: u32,
    gear: u32,
    guides: Option<&gemcraft::index_marks::IndexGuides>,
) -> Option<&gemcraft::index_marks::IndexMark> {
    if pos.y < rect.top() + 33. || !rect.contains(pos) {
        return None;
    }
    let pitch = tooth_pitch(rect, gear);
    guides?
        .marks
        .iter()
        .filter(|m| m.gap_turns * gear as f64 * pitch as f64 >= 80.)
        .filter_map(|m| {
            let x = rect.center().x
                + gemcraft::index_marks::relative_teeth(m, index, gear) as f32 * pitch;
            let distance = (x - pos.x).abs();
            (distance <= 10.).then_some((m, distance))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(m, _)| m)
}
impl IndexGear {
    pub fn drag_dial(&self) -> Option<gemcraft::index_marks::DragDial> {
        self.drag
            .filter(|d| d.distance > 4.)
            .map(|d| gemcraft::index_marks::DragDial {
                phase: d.current_phase,
                start_phase: d.phase,
            })
    }
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        index: u32,
        gear: u32,
        guides: Option<&gemcraft::index_marks::IndexGuides>,
    ) -> Option<u32> {
        let (rect, response) =
            ui.allocate_exact_size(egui::vec2(WIDTH, HEIGHT), egui::Sense::click_and_drag());
        self.rect = Some(rect);
        let events = ui.input(|i| i.events.clone()).into_iter().filter(|event| {
            !matches!(event,Event::PointerButton{pos,pressed:true,..} if ui.ctx().layer_id_at(*pos)!=Some(ui.layer_id()))
        }).collect::<Vec<_>>();
        let changed = self.input_guided(
            rect,
            &events,
            ui.is_enabled(),
            ui.ctx().cumulative_frame_nr(),
            (index, gear),
            guides,
        );
        let selected = changed.unwrap_or(index) % gear;
        let display_phase = self.drag.map_or(selected as f64, |d| d.current_phase);
        let fraction = display_phase - display_phase.round();
        let painter = ui.painter_at(rect);
        let pitch = tooth_pitch(rect, gear);
        painter.rect_filled(
            rect.shrink2(egui::vec2(0.0, 2.0)),
            5.0,
            Color32::from_rgb(12, 18, 24),
        );
        // Subtle cylindrical shading and bowed engraving give the strip a gear-rim appearance.
        for strip in 0..40 {
            let t = strip as f32 / 39.0;
            let brightness = (18.0 + 16.0 * (1.0 - (2.0 * t - 1.0).abs())) as u8;
            let r = Rect::from_min_max(
                Pos2::new(
                    rect.left() + 2.0 + t * (rect.width() - 4.0),
                    rect.top() + 3.0,
                ),
                Pos2::new(
                    (rect.left() + 2.0 + (t + 1.0 / 39.0) * (rect.width() - 4.0))
                        .min(rect.right() - 2.0),
                    rect.bottom() - 4.0,
                ),
            );
            painter.rect_filled(
                r,
                0.0,
                Color32::from_rgb(brightness, brightness + 6, brightness + 10),
            );
        }
        let count = (rect.width() / pitch / 2.0).ceil() as i32 + 1;
        for offset in -count..=count {
            let x = rect.center().x + (offset as f32 - fraction as f32) * pitch;
            if x < rect.left() + 4.0 || x > rect.right() - 4.0 {
                continue;
            }
            let value = (selected as i64 + offset as i64).rem_euclid(gear as i64) as u32;
            let shown = if value == 0 { gear } else { value };
            let major = value == 0 || shown.is_multiple_of(if gear <= 20 { 1 } else { 8 });
            let medium = shown.is_multiple_of(4);
            let edge = ((x - rect.center().x) / (rect.width() / 2.0)).abs();
            let sag = 2.0 * edge * edge;
            let intensity = (215.0 - 105.0 * edge * edge) as u8;
            let ink = if offset == 0 {
                GOLD
            } else {
                Color32::from_rgb(intensity, intensity, intensity.saturating_sub(20))
            };
            let bottom = rect.top() + 27.0 + sag;
            let length = if major {
                11.0
            } else if medium {
                8.0
            } else {
                5.0
            };
            painter.line_segment(
                [Pos2::new(x, bottom - length), Pos2::new(x, bottom)],
                Stroke::new(if major { 1.4 } else { 1.0 }, ink),
            );
            if major && offset != 0 {
                painter.text(
                    Pos2::new(x, rect.top() + 8.0 + sag),
                    egui::Align2::CENTER_CENTER,
                    shown.to_string(),
                    egui::FontId::monospace(11.0),
                    ink,
                );
            }
        }
        if let Some(guides) = guides {
            for mark in &guides.marks {
                let x = rect.center().x
                    + gemcraft::index_marks::relative_phase(mark, display_phase, gear) as f32
                        * pitch;
                if x < rect.left() + 5. || x > rect.right() - 5. {
                    continue;
                }
                let color = crate::viewport::guide_color(mark.kind);
                let y = rect.top() + 35.;
                if mark.tooth.is_some() {
                    painter.line_segment(
                        [Pos2::new(x, y - 3.), Pos2::new(x, y + 2.)],
                        Stroke::new(1.8, color),
                    );
                } else {
                    for sign in [-1., 1.] {
                        painter.line_segment(
                            [
                                Pos2::new(x - 2.5, y - 2.5 * sign),
                                Pos2::new(x + 2.5, y + 2.5 * sign),
                            ],
                            Stroke::new(1., color),
                        );
                    }
                }
                if mark.gap_turns * gear as f64 * pitch as f64 >= 80. {
                    painter.text(
                        Pos2::new(x, rect.top() + 46.),
                        egui::Align2::CENTER_CENTER,
                        mark.kind.label(),
                        egui::FontId::monospace(10.),
                        color,
                    );
                }
            }
        }
        // This pointer and exact-number readout stay fixed while the engraved teeth move.
        let center = rect.center().x;
        let shown = if selected == 0 { gear } else { selected };
        painter.rect_filled(
            Rect::from_center_size(Pos2::new(center, rect.top() + 8.0), egui::vec2(39.0, 15.0)),
            3.0,
            Color32::from_rgb(52, 42, 29),
        );
        painter.text(
            Pos2::new(center, rect.top() + 8.0),
            egui::Align2::CENTER_CENTER,
            shown.to_string(),
            egui::FontId::monospace(12.0),
            GOLD,
        );
        painter.line_segment(
            [
                Pos2::new(center, rect.top() + 17.0),
                Pos2::new(center, rect.top() + 28.0),
            ],
            Stroke::new(1.4, GOLD),
        );
        painter.add(egui::Shape::convex_polygon(
            vec![
                Pos2::new(center, rect.top() + 27.0),
                Pos2::new(center - 4.5, rect.top() + 33.0),
                Pos2::new(center + 4.5, rect.top() + 33.0),
            ],
            GOLD,
            Stroke::NONE,
        ));
        let mut hint="Drag the rim to select an integer tooth. Green marks are the latest tier's cuts; blue marks are quarter/three-quarter points; purple marks are halfway. Crosses lie between real teeth and cannot be selected as cuts.".to_string();
        if let Some(guides) = guides {
            hint.push_str(&format!("\nReference: {}.", guides.tier_name));
            if let Some(pos) = response.hover_pos()
                && let Some(mark) = guide_hit(pos, rect, selected, gear, Some(guides))
            {
                hint.push_str(&match mark.tooth {
                    Some(tooth) => format!(
                        "\n{} guide: tooth {}.",
                        mark.kind.label(),
                        if tooth == 0 { gear } else { tooth }
                    ),
                    None => format!(
                        "\n{} guide falls between teeth; choose a real tooth explicitly.",
                        mark.kind.label()
                    ),
                });
            }
        }
        response
            .on_hover_cursor(if self.drag.is_some() {
                egui::CursorIcon::Grabbing
            } else {
                egui::CursorIcon::Grab
            })
            .on_hover_text(hint);
        changed
    }

    #[cfg(test)]
    fn input(
        &mut self,
        rect: Rect,
        events: &[Event],
        enabled: bool,
        frame: u64,
        index: u32,
        gear: u32,
    ) -> Option<u32> {
        self.input_guided(rect, events, enabled, frame, (index, gear), None)
    }
    fn input_guided(
        &mut self,
        rect: Rect,
        events: &[Event],
        enabled: bool,
        frame: u64,
        selection: (u32, u32),
        guides: Option<&gemcraft::index_marks::IndexGuides>,
    ) -> Option<u32> {
        let (index, gear) = selection;
        if !enabled || gear == 0 {
            self.drag = None;
            return None;
        }
        if self.last_frame == Some(frame) {
            return None;
        }
        self.last_frame = Some(frame);
        let pitch = tooth_pitch(rect, gear);
        let mut changed = None;
        for event in events {
            match *event {
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: true,
                    ..
                } if rect.contains(pos) => {
                    self.drag = Some(Drag {
                        start: pos,
                        phase: (index % gear) as f64,
                        current_phase: (index % gear) as f64,
                        distance: 0.0,
                        guide_target: guide_hit(pos, rect, index % gear, gear, guides)
                            .map(|m| m.tooth),
                    });
                }
                Event::PointerMoved(pos) => {
                    if let Some(drag) = self.drag.as_mut() {
                        drag.distance = drag.distance.max((pos - drag.start).length());
                        drag.current_phase =
                            drag.phase - (pos.x - drag.start.x) as f64 / pitch as f64;
                        changed = Some(tooth(drag.current_phase, gear));
                    }
                }
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: false,
                    ..
                } => {
                    if let Some(drag) = self.drag.take() {
                        let distance = drag.distance.max((pos - drag.start).length());
                        if distance <= 4.0
                            && let Some(target) = drag.guide_target
                        {
                            changed = target;
                            continue;
                        }
                        let phase = if distance > 4.0 {
                            drag.phase - (pos.x - drag.start.x) as f64 / pitch as f64
                        } else {
                            drag.phase + (pos.x - rect.center().x) as f64 / pitch as f64
                        };
                        changed = Some(tooth(phase, gear));
                    }
                }
                Event::WindowFocused(false) => self.drag = None,
                _ => {}
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rect() -> Rect {
        Rect::from_min_size(Pos2::ZERO, egui::vec2(WIDTH, HEIGHT))
    }
    #[test]
    fn visual_phase_moves_between_integer_teeth_and_stays_unwrapped() {
        let mut g = IndexGear::default();
        g.input(rect(), &[button(120., true)], true, 0, 0, 96);
        assert_eq!(
            g.input(
                rect(),
                &[Event::PointerMoved(Pos2::new(125., 18.))],
                true,
                1,
                0,
                96
            ),
            Some(0)
        );
        let a = g.drag_dial().unwrap();
        assert_eq!(
            g.input(
                rect(),
                &[Event::PointerMoved(Pos2::new(125.5, 18.))],
                true,
                2,
                0,
                96
            ),
            Some(0)
        );
        let b = g.drag_dial().unwrap();
        assert_ne!(a.phase, b.phase);
        assert_eq!(a.selected(96), b.selected(96));
        g.input(rect(), &[button(125.5, false)], true, 3, 0, 96);
        assert!(g.drag_dial().is_none());
        g.input(rect(), &[button(120., true)], true, 4, 95, 96);
        assert_eq!(
            g.input(
                rect(),
                &[Event::PointerMoved(Pos2::new(106., 18.))],
                true,
                5,
                95,
                96
            ),
            Some(0)
        );
        assert!(g.drag_dial().unwrap().phase > 96.);
        g.input(rect(), &[Event::WindowFocused(false)], true, 6, 0, 96);
        assert!(g.drag_dial().is_none());
    }
    #[test]
    fn integer_wheel_keeps_dragging_outside_and_stops_on_release_or_blur() {
        let mut g = IndexGear::default();
        assert_eq!(
            g.input(
                rect(),
                &[button(120., true), Event::PointerGone],
                true,
                0,
                0,
                96
            ),
            None
        );
        assert_eq!(
            g.input(
                rect(),
                &[Event::PointerMoved(Pos2::new(-120., -20.))],
                true,
                1,
                0,
                96
            ),
            Some(20)
        );
        assert_eq!(
            g.input(rect(), &[button(-132., false)], true, 2, 20, 96),
            Some(21)
        );
        assert_eq!(
            g.input(
                rect(),
                &[Event::PointerMoved(Pos2::new(-144., -20.))],
                true,
                3,
                21,
                96
            ),
            None
        );
        assert_eq!(
            g.input(
                rect(),
                &[
                    button(120., true),
                    Event::WindowFocused(false),
                    Event::PointerMoved(Pos2::new(-120., -20.))
                ],
                true,
                4,
                21,
                96
            ),
            None
        );
    }
    fn button(x: f32, pressed: bool) -> Event {
        Event::PointerButton {
            pos: Pos2::new(x, 18.0),
            button: PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }
    #[test]
    fn dragging_the_rim_moves_the_teeth_with_the_hand() {
        let mut gear = IndexGear::default();
        let events = [
            button(120.0, true),
            Event::PointerMoved(Pos2::new(156.0, 18.0)),
            button(156.0, false),
        ];
        assert_eq!(gear.input(rect(), &events, true, 0, 72, 96), Some(69));
        let events = [button(120.0, true), button(84.0, false)];
        assert_eq!(gear.input(rect(), &events, true, 1, 72, 96), Some(75));
    }
    #[test]
    fn a_click_can_center_an_unnumbered_tooth() {
        let mut gear = IndexGear::default();
        assert_eq!(
            gear.input(
                rect(),
                &[button(144.0, true), button(144.0, false)],
                true,
                0,
                72,
                96
            ),
            Some(74)
        );
    }
    #[test]
    fn gear_wrap_is_continuous_in_both_directions() {
        let mut gear = IndexGear::default();
        assert_eq!(
            gear.input(
                rect(),
                &[button(120.0, true), button(132.0, false)],
                true,
                0,
                0,
                96
            ),
            Some(95)
        );
        assert_eq!(
            gear.input(
                rect(),
                &[button(120.0, true), button(108.0, false)],
                true,
                1,
                95,
                96
            ),
            Some(0)
        );
    }
    #[test]
    fn split_and_batched_input_select_the_same_tooth() {
        let events = [
            button(100.0, true),
            Event::PointerMoved(Pos2::new(110.0, 18.0)),
            button(136.0, false),
        ];
        let mut a = IndexGear::default();
        let expected = a.input(rect(), &events, true, 0, 12, 77);
        let mut b = IndexGear::default();
        let mut selected = 12;
        for (i, event) in events.iter().enumerate() {
            if let Some(v) = b.input(
                rect(),
                std::slice::from_ref(event),
                true,
                i as u64,
                selected,
                77,
            ) {
                selected = v;
            }
        }
        assert_eq!(expected, Some(selected));
        assert_eq!(selected, 9);
        assert_eq!(b.input(rect(), &events, true, 2, selected, 77), None);
    }
    #[test]
    fn disabled_or_external_gestures_do_not_change_the_gear() {
        let events = [button(-10.0, true), button(100.0, false)];
        let mut scale = IndexGear::default();
        assert_eq!(scale.input(rect(), &events, true, 0, 72, 96), None);
        assert_eq!(
            scale.input(
                rect(),
                &[button(120.0, true), button(156.0, false)],
                false,
                1,
                72,
                96
            ),
            None
        );
    }
    #[test]
    fn dragging_from_an_unavailable_guide_still_moves_by_whole_teeth() {
        let mut doc = gemcraft::parametric::Document::default();
        doc.commit(gemcraft::geometry::CutSpec {
            gear: 77,
            symmetry: 7,
            offset: 0.8,
            ..Default::default()
        })
        .unwrap();
        let guides = gemcraft::index_marks::last_tier_guides(&doc, 77).unwrap();
        let mut rim = IndexGear::default();
        let pos = Pos2::new(186., 46.);
        let moved = pos + egui::vec2(24., 0.);
        let events = [
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
            Event::PointerMoved(moved),
            Event::PointerButton {
                pos: moved,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ];
        assert_eq!(
            rim.input_guided(rect(), &events, true, 0, (0, 77), Some(&guides)),
            Some(75)
        );
    }
}
