//! Raised action buttons retain egui's hit testing, sizing and keyboard behavior.
use eframe::egui::{self, Color32, IntoAtoms, Response, Stroke, Widget};

pub struct RaisedButton<'a>(egui::Button<'a>);
impl<'a> RaisedButton<'a> {
    pub fn new(atoms: impl IntoAtoms<'a>) -> Self {
        Self(egui::Button::new(atoms))
    }
    pub fn selectable(selected: bool, atoms: impl IntoAtoms<'a>) -> Self {
        Self(egui::Button::selectable(selected, atoms).frame_when_inactive(true))
    }
    pub fn fill(mut self, color: impl Into<Color32>) -> Self {
        self.0 = self.0.fill(color);
        self
    }
    pub fn min_size(mut self, size: egui::Vec2) -> Self {
        self.0 = self.0.min_size(size);
        self
    }
    pub fn small(mut self) -> Self {
        self.0 = self.0.small();
        self
    }
}
impl Widget for RaisedButton<'_> {
    fn ui(self, ui: &mut egui::Ui) -> Response {
        let shadow = ui.painter().add(egui::Shape::Noop);
        let response = self.0.ui(ui);
        if ui.is_rect_visible(response.rect) {
            let pressed = response.is_pointer_button_down_on();
            let enabled = response.enabled();
            let rect = response.rect.shrink(0.75);
            if enabled && !pressed {
                ui.painter().set(
                    shadow,
                    egui::Shape::rect_filled(
                        rect.translate(egui::vec2(0.0, 2.5)),
                        crate::theme::current().corner_radius as f32,
                        Color32::from_black_alpha(if crate::theme::current().dark {
                            115
                        } else {
                            45
                        }),
                    ),
                );
            }
            // A lit upper bevel and shaded lower bevel distinguish an action surface
            // from the panel. Pressing reverses the light, giving a recessed state.
            let light = Color32::from_white_alpha(if enabled {
                if pressed { 18 } else { 64 }
            } else {
                12
            });
            let dark = Color32::from_black_alpha(if enabled { 120 } else { 35 });
            let (upper, lower) = if pressed {
                (dark, light)
            } else {
                (light, dark)
            };
            if enabled {
                crate::theme::paint_gloss(ui.painter(), rect);
            }
            let inset = 3.5;
            ui.painter().line_segment(
                [
                    rect.left_top() + egui::vec2(inset, 1.0),
                    rect.right_top() + egui::vec2(-inset, 1.0),
                ],
                Stroke::new(1.0, upper),
            );
            ui.painter().line_segment(
                [
                    rect.left_top() + egui::vec2(1.0, inset),
                    rect.left_bottom() + egui::vec2(1.0, -inset),
                ],
                Stroke::new(1.0, upper),
            );
            ui.painter().line_segment(
                [
                    rect.left_bottom() + egui::vec2(inset, -0.5),
                    rect.right_bottom() + egui::vec2(-inset, -0.5),
                ],
                Stroke::new(1.5, lower),
            );
            ui.painter().line_segment(
                [
                    rect.right_top() + egui::vec2(-0.5, inset),
                    rect.right_bottom() + egui::vec2(-0.5, -inset),
                ],
                Stroke::new(1.0, lower),
            );
        }
        response
    }
}
pub trait RaisedUi {
    fn raised_button<'a>(&mut self, atoms: impl IntoAtoms<'a>) -> Response;
    fn raised_small_button<'a>(&mut self, atoms: impl IntoAtoms<'a>) -> Response;
    fn raised_selectable_label<'a>(
        &mut self,
        selected: bool,
        atoms: impl IntoAtoms<'a>,
    ) -> Response;
}

/// Draw the settings symbol as vector geometry; no font-dependent gear glyph.
pub fn settings_button(ui: &mut egui::Ui) -> Response {
    let response = ui
        .add(RaisedButton::new("").min_size(egui::vec2(28.0, 26.0)))
        .on_hover_text("Render settings");
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), "Render settings")
    });
    let center = response.rect.center();
    let mut points = Vec::with_capacity(32);
    for i in 0..32 {
        let a = i as f32 * std::f32::consts::TAU / 32.0;
        let radius = if i % 4 == 1 || i % 4 == 2 { 8.0 } else { 6.1 };
        points.push(center + egui::vec2(a.cos(), a.sin()) * radius);
    }
    let stroke = Stroke::new(1.3, ui.visuals().text_color());
    ui.painter().add(egui::Shape::closed_line(points, stroke));
    ui.painter().circle_stroke(center, 2.4, stroke);
    response
}
impl RaisedUi for egui::Ui {
    fn raised_button<'a>(&mut self, atoms: impl IntoAtoms<'a>) -> Response {
        self.add(RaisedButton::new(atoms))
    }
    fn raised_small_button<'a>(&mut self, atoms: impl IntoAtoms<'a>) -> Response {
        self.add(RaisedButton::new(atoms).small())
    }
    fn raised_selectable_label<'a>(
        &mut self,
        selected: bool,
        atoms: impl IntoAtoms<'a>,
    ) -> Response {
        self.add(RaisedButton::selectable(selected, atoms))
    }
}

/// Where a numbered workflow step stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Done,
    Current,
    Waiting,
    /// The step does not apply to this design (shown as done, labelled so).
    Skipped,
}

/// A numbered workflow heading: a badge (teal done, amber current, grey
/// waiting), the title, and a short status word, so the order of a multi-step
/// tool reads at a glance.
pub fn step_heading(ui: &mut egui::Ui, number: usize, state: Step, title: &str) -> Response {
    let (fill, text, status) = match state {
        Step::Done => (
            crate::viewport::accent(),
            Color32::from_rgb(8, 30, 28),
            "Done",
        ),
        Step::Skipped => (
            crate::viewport::accent().gamma_multiply(0.55),
            Color32::from_rgb(8, 30, 28),
            "Not needed",
        ),
        Step::Current => (
            crate::viewport::amber(),
            Color32::from_rgb(40, 24, 0),
            "Now",
        ),
        Step::Waiting => (Color32::from_gray(70), Color32::from_gray(190), "Waiting"),
    };
    ui.horizontal(|ui| {
        let size = 22.0;
        let (rect, _) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
        ui.painter().circle_filled(rect.center(), size * 0.5, fill);
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            number.to_string(),
            egui::FontId::proportional(13.0),
            text,
        );
        let title = egui::RichText::new(format!("Step {number} · {title}")).strong();
        let title = if state == Step::Waiting {
            title.color(ui.visuals().weak_text_color())
        } else {
            title
        };
        ui.label(title);
        ui.label(egui::RichText::new(status).small().color(match state {
            Step::Current => crate::viewport::amber(),
            Step::Waiting => ui.visuals().weak_text_color(),
            _ => crate::viewport::accent(),
        }));
    })
    .response
}
