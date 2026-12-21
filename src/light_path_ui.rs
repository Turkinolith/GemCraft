use crate::{
    camera::{Camera, OrbitGesture},
    controls::RaisedUi,
    viewport::{self, ViewScene},
};
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Stroke};
use gemcraft::{
    geometry::Vec3,
    light_path::{RayPath, RaySeed, critical_angle, trace},
    optics::OpticalSettings,
    parametric::Document,
};

const MAX_RAYS: usize = 16;
const INTERNAL: Color32 = Color32::from_rgb(245, 184, 99);
const ESCAPE: Color32 = Color32::from_rgb(102, 223, 204);
const INCIDENT: Color32 = Color32::from_rgb(133, 178, 255);

pub struct LightPathView {
    pub open: bool,
    armed: bool,
    show_cone: bool,
    camera: Camera,
    gesture: OrbitGesture,
    rays: Vec<RayPath>,
    selected: usize,
    interaction: usize,
    geometry_key: Vec<u8>,
    optics_key: Vec<u8>,
    message: String,
    pub canvas: Option<Rect>,
}
impl Default for LightPathView {
    fn default() -> Self {
        Self {
            open: false,
            armed: false,
            show_cone: false,
            camera: top_camera(1.0),
            gesture: OrbitGesture::default(),
            rays: vec![],
            selected: 0,
            interaction: 0,
            geometry_key: vec![],
            optics_key: vec![],
            message: "Fire Ray, then click the stone. Ctrl-click fires directly.".into(),
            canvas: None,
        }
    }
}
fn top_camera(extent: f64) -> Camera {
    Camera {
        yaw: 0.0,
        elevation: std::f64::consts::FRAC_PI_2,
        zoom: 1.0,
        extent,
    }
}

impl LightPathView {
    fn clear(&mut self) {
        self.rays.clear();
        self.selected = 0;
        self.interaction = 0;
        self.armed = false;
        self.message = "Rays cleared.".into();
    }
    fn sync(&mut self, doc: &Document, settings: &OpticalSettings) {
        let mut key = Vec::new();
        key.extend((doc.invalid_count() as u64).to_le_bytes());
        for f in &doc.solid.faces {
            key.extend((f.vertices.len() as u64).to_le_bytes());
            for v in std::iter::once(&f.normal).chain(f.vertices.iter()) {
                for n in [v.x, v.y, v.z] {
                    key.extend(n.to_le_bytes());
                }
            }
        }
        if key != self.geometry_key {
            let had_rays = !self.rays.is_empty();
            self.clear();
            self.geometry_key = key;
            self.camera.extent = doc.view_extent();
            self.message = if had_rays {
                "Design changed; diagnostic rays cleared. Fire a new ray."
            } else {
                "Fire Ray, then click the stone. Ctrl-click fires directly."
            }
            .into();
        }
        let mut key = Vec::new();
        key.extend(settings.ior.to_le_bytes());
        key.extend(settings.stone_color_srgb);
        key.extend(settings.max_bounces.to_le_bytes());
        if key != self.optics_key {
            self.optics_key = key;
            let result: Result<Vec<_>, _> = self
                .rays
                .iter()
                .map(|r| trace(&doc.solid, r.seed, settings))
                .collect();
            match result {
                Ok(rays) => self.rays = rays,
                Err(e) => {
                    self.clear();
                    self.message = e;
                }
            }
            self.clamp_selection();
        }
    }
    fn clamp_selection(&mut self) {
        self.selected = self.selected.min(self.rays.len().saturating_sub(1));
        self.interaction = self.interaction.min(
            self.rays
                .get(self.selected)
                .map_or(0, |r| r.interactions.len().saturating_sub(1)),
        );
    }
    fn fire(&mut self, doc: &Document, settings: &OpticalSettings, rect: Rect, pos: Pos2) {
        self.armed = false;
        self.gesture = OrbitGesture::default();
        if self.rays.len() >= MAX_RAYS {
            self.message = "16-ray limit reached. Clear rays before adding more.".into();
            return;
        }
        let (right, up, eye) = self.camera.axes();
        let scale =
            rect.width().min(rect.height()) as f64 * 0.27 * self.camera.zoom / self.camera.extent;
        let seed = RaySeed {
            origin: eye * (self.camera.extent * 4.0)
                + right * (f64::from(pos.x - rect.center().x) / scale)
                + up * (f64::from(rect.center().y - pos.y) / scale),
            direction: -eye,
        };
        match trace(&doc.solid, seed, settings) {
            Ok(path) => {
                let interaction = path.interactions.iter().position(|i| i.inside).unwrap_or(0);
                self.rays.push(path);
                self.selected = self.rays.len() - 1;
                self.interaction = interaction;
                self.message="Rays run from the eye. Reverse the arrows to follow illumination toward the eye.".into();
            }
            Err(e) => self.message = e,
        }
    }
    pub fn window(&mut self, ctx: &egui::Context, doc: &Document, settings: &OpticalSettings) {
        if !self.open {
            return;
        }
        self.sync(doc, settings);
        let mut open = true;
        egui::Window::new("Light Path Viewer").id(egui::Id::new("light_path_viewer")).open(&mut open)
            .default_size([920.0,530.0]).min_size([620.0,360.0]).max_size((ctx.content_rect().size()-egui::vec2(30.0,40.0)).max(egui::vec2(620.0,360.0)))
            .show(ctx,|ui|{
                if doc.invalid_count()>0 {self.clear();ui.colored_label(INTERNAL,"Repair invalid tiers before tracing the committed stone.");return;}
                if !ctx.egui_wants_keyboard_input() && ctx.input_mut(|i|i.consume_key(egui::Modifiers::CTRL,egui::Key::D)) {self.clear();}
                ui.horizontal_wrapped(|ui|{
                    if ui.raised_selectable_label(self.armed,if self.armed {"Click the stone…"}else{"Fire Ray"}).clicked() {self.armed = !self.armed;}
                    if ui.add_enabled(!self.rays.is_empty(),crate::controls::RaisedButton::new("Clear Rays")).clicked(){self.clear();}
                    ui.separator();
                    if ui.raised_button("Top View").clicked(){self.camera=top_camera(self.camera.extent);}
                    if ui.raised_button("Front View").clicked(){self.camera=Camera{yaw:0.0,elevation:0.0,zoom:1.0,extent:self.camera.extent};}
                    if ui.raised_button("Side View").clicked(){self.camera=Camera{yaw:std::f64::consts::FRAC_PI_2,elevation:0.0,zoom:1.0,extent:self.camera.extent};}
                    ui.checkbox(&mut self.show_cone,"Show transmission angle");
                });
                ui.label(RichText::new(format!("Refractive index {:.3} · Critical angle {:.2}° · {} / 16 rays",settings.ior,critical_angle(f64::from(settings.ior)),self.rays.len())).small());
                ui.small("Single-wavelength diagnostic at 589.3 nanometers; wavelength splitting is shown in the optical renderer.");
                ui.separator();
                ui.horizontal_top(|ui|{
                    let h=(ui.available_height()-34.0).max(220.0);
                    let (rect,response)=ui.allocate_exact_size(egui::vec2((ui.available_width()-252.0).max(220.0),h),egui::Sense::click_and_drag());
                    self.canvas=Some(rect);
                    let ctrl=ui.input(|i|i.modifiers.ctrl);
                    if (self.armed||ctrl) && response.clicked() {
                        if let Some(pos)=response.interact_pointer_pos(){self.fire(doc,settings,rect,pos);}
                    }else if !self.armed && !ctrl {self.gesture.update_ui(&mut self.camera,rect,ui);}else{self.gesture=OrbitGesture::default();}
                    if response.double_clicked(){self.camera=top_camera(self.camera.extent);}
                    if response.hovered(){let scroll=ui.input(|i|i.smooth_scroll_delta.y);if scroll!=0.0{self.camera.zoom_by(scroll);}}
                    if self.armed {response.on_hover_cursor(egui::CursorIcon::Crosshair);}
                    self.paint(ui,rect,doc,settings);
                    ui.allocate_ui_with_layout(egui::vec2(240.0,h),egui::Layout::top_down(egui::Align::Min),|ui|{
                        egui::ScrollArea::vertical().id_salt("ray_details").max_height(h).show(ui,|ui|self.details(ui,settings));
                    });
                });
                ui.separator();ui.label(RichText::new(&self.message).small());
                ui.small("Ctrl-click: add · Ctrl-D: clear · Drag: orbit · Wheel: zoom · Double-click: top");
            });
        self.open = open;
    }
    fn details(&mut self, ui: &mut egui::Ui, settings: &OpticalSettings) {
        ui.label(RichText::new("Diagnostic rays").strong());
        ui.horizontal_wrapped(|ui| {
            for i in 0..self.rays.len() {
                if ui
                    .raised_selectable_label(self.selected == i, format!("{}", i + 1))
                    .clicked()
                {
                    self.selected = i;
                    self.interaction = 0;
                }
            }
        });
        self.clamp_selection();
        let Some(ray) = self.rays.get(self.selected) else {
            ui.label("No rays yet. Arm Fire Ray, then click a facet.");
            return;
        };
        ui.separator();
        ui.label(format!(
            "{} interfaces · limit {}",
            ray.interactions.len(),
            settings.max_bounces
        ));
        ui.horizontal(|ui| {
            ui.label("Interaction");
            ui.add(
                egui::DragValue::new(&mut self.interaction)
                    .range(0..=ray.interactions.len() - 1)
                    .speed(0.1),
            );
        });
        let hit = &ray.interactions[self.interaction];
        ui.label(format!(
            "Facet {} · {}",
            hit.face + 1,
            if hit.inside {
                "inside to air"
            } else {
                "air to stone"
            }
        ));
        ui.label(format!("Incidence {:.2}°", hit.incidence_degrees));
        ui.label(format!("Reflection {:.3}%", hit.reflectance * 100.0));
        ui.label(format!(
            "Transmission {:.3}%",
            (1.0 - hit.reflectance) * 100.0
        ));
        if hit.tir {
            ui.colored_label(INTERNAL, "Total internal reflection");
        }
        if self.show_cone && !hit.inside {
            ui.small("Choose an internal interaction to see its transmission cone.");
        }
        if settings.ior == 1.0 {
            ui.small("Refractive index 1: no critical-angle restriction below grazing incidence.");
        }
        ui.separator();
        ui.label("Power budget · R / G / B");
        for (name, v) in [
            ("Escaped", ray.escaped),
            ("Absorbed", ray.absorbed),
            ("Unresolved", ray.residual),
        ] {
            ui.small(format!(
                "{name}: {:.3}% / {:.3}% / {:.3}%",
                v[0] * 100.0,
                v[1] * 100.0,
                v[2] * 100.0
            ));
        }
        if ray.limit_reached {
            let residual = ray.residual.iter().copied().fold(0.0_f64, f64::max);
            ui.colored_label(
                if residual >= 1e-6 {
                    INTERNAL
                } else {
                    Color32::GRAY
                },
                format!(
                    "Limit reached; unresolved power ≤ {:.2e}% per channel.",
                    residual * 100.0
                ),
            );
        }
        ui.small("Weights are optical power fractions, not a brightness or cut-quality score.");
        ui.separator();
        ui.colored_label(INCIDENT, "Blue: from observer");
        ui.colored_label(INTERNAL, "Amber: internal reflection");
        ui.colored_label(ESCAPE, "Teal: escaped contribution");
        ui.small("Segments below 1e-6 power are hidden unless selected. All weights remain in the budget. Paths stay fixed in the stone while you orbit.");
    }
    fn paint(&self, ui: &mut egui::Ui, rect: Rect, doc: &Document, settings: &OpticalSettings) {
        viewport::paint(
            ui,
            rect,
            ViewScene {
                camera: self.camera,
                solid: &doc.solid,
                pending: None,
                selected: None,
                filled: false,
                wire: true,
                hidden: true,
                ghost: None,
                gear: doc.gear,
                cut: None,
                index_guides: None,
                index_drag: None,
            },
        );
        let painter = ui.painter_at(rect);
        for (r, ray) in self.rays.iter().enumerate() {
            let selected = r == self.selected;
            for (i, hit) in ray.interactions.iter().enumerate() {
                let power = hit.incoming_weight.iter().copied().fold(0.0_f64, f64::max);
                if power < 1e-6 && !(selected && i == self.interaction) {
                    continue;
                }
                let color = if !selected {
                    Color32::from_gray(85)
                } else if hit.inside {
                    INTERNAL
                } else {
                    INCIDENT
                };
                arrow(
                    &painter,
                    self.camera,
                    rect,
                    hit.start,
                    hit.position,
                    if selected && i != self.interaction {
                        color.gamma_multiply(power.sqrt().clamp(0.2, 1.0) as f32)
                    } else {
                        color
                    },
                    if selected { 1.6 } else { 0.7 },
                );
                if selected {
                    if let Some(direction) = hit
                        .escape_direction
                        .filter(|_| hit.escape_weight.iter().any(|w| *w > 1e-6))
                    {
                        let strength = hit
                            .escape_weight
                            .iter()
                            .copied()
                            .fold(0.0_f64, f64::max)
                            .sqrt()
                            .clamp(0.15, 1.0) as f32;
                        arrow(
                            &painter,
                            self.camera,
                            rect,
                            hit.position,
                            hit.position + direction * (self.camera.extent * 1.7),
                            ESCAPE.gamma_multiply(strength),
                            1.1,
                        );
                    }
                    if i == self.interaction {
                        painter.circle_filled(
                            viewport::project(self.camera, rect, hit.position),
                            4.0,
                            Color32::WHITE,
                        );
                        if self.show_cone && hit.inside && settings.ior > 1.00001 {
                            let axis = -hit.normal;
                            let tangent = axis
                                .cross(if axis.z.abs() < 0.9 {
                                    Vec3::new(0.0, 0.0, 1.0)
                                } else {
                                    Vec3::new(1.0, 0.0, 0.0)
                                })
                                .normalized();
                            let other = axis.cross(tangent);
                            let angle = critical_angle(f64::from(settings.ior)).to_radians();
                            let length = self.camera.extent * 0.25;
                            // Bound the visual radius at low RI, without changing the angle.
                            let length = length.min(self.camera.extent * 0.4 / angle.tan());
                            let center = hit.position + axis * length;
                            let points: Vec<_> = (0..=32)
                                .map(|j| {
                                    let a = j as f64 * std::f64::consts::TAU / 32.0;
                                    viewport::project(
                                        self.camera,
                                        rect,
                                        center
                                            + (tangent * a.cos() + other * a.sin())
                                                * (length * angle.tan()),
                                    )
                                })
                                .collect();
                            painter.add(egui::Shape::line(
                                points.clone(),
                                Stroke::new(1.0, Color32::from_rgb(199, 153, 255)),
                            ));
                            let apex = viewport::project(self.camera, rect, hit.position);
                            for j in (0..32).step_by(8) {
                                painter.line_segment(
                                    [apex, points[j]],
                                    Stroke::new(0.8, Color32::from_rgb(199, 153, 255)),
                                );
                            }
                        }
                    }
                }
            }
        }
    }
    pub fn diagnostics(&self) -> serde_json::Value {
        serde_json::json!({"open":self.open,"armed":self.armed,"show_transmission_angle":self.show_cone,"rays":self.rays.len(),"selected_ray":self.selected,"selected_interaction":self.interaction,"camera":self.camera,"canvas":self.canvas.map(|r|[r.min.x,r.min.y,r.max.x,r.max.y]),"message":self.message,"paths":self.rays.iter().map(|r|serde_json::json!({"interactions":r.interactions.len(),"tir_count":r.interactions.iter().filter(|i|i.tir).count(),"escaped":r.escaped,"absorbed":r.absorbed,"residual":r.residual,"limit_reached":r.limit_reached})).collect::<Vec<_>>()})
    }
}
fn arrow(
    p: &egui::Painter,
    camera: Camera,
    rect: Rect,
    start: Vec3,
    end: Vec3,
    color: Color32,
    width: f32,
) {
    let a = viewport::project(camera, rect, start);
    let b = viewport::project(camera, rect, end);
    p.line_segment([a, b], Stroke::new(width, color));
    let delta = b - a;
    if delta.length() > 10.0 {
        let tip = a + delta * 0.7;
        let d = delta.normalized();
        let side = egui::vec2(-d.y, d.x);
        p.line_segment([tip, tip - d * 5.0 + side * 2.5], Stroke::new(width, color));
        p.line_segment([tip, tip - d * 5.0 - side * 2.5], Stroke::new(width, color));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn optical_edits_retrace_without_moving_seeds_but_geometry_edits_clear_stale_paths() {
        let mut view = LightPathView::default();
        let mut doc = Document::default();
        let mut settings = OpticalSettings::default();
        view.sync(&doc, &settings);
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(500., 400.));
        view.fire(&doc, &settings, rect, rect.center());
        assert_eq!(view.rays.len(), 1);
        let seed = view.rays[0].seed;
        let reflectance = view.rays[0].interactions[0].reflectance;
        settings.ior = 2.42;
        settings.stone_color_srgb = [32, 255, 255];
        view.sync(&doc, &settings);
        assert_eq!(view.rays[0].seed.origin, seed.origin);
        assert_ne!(view.rays[0].interactions[0].reflectance, reflectance);
        assert!(view.rays[0].absorbed[0] > view.rays[0].absorbed[1]);
        doc.commit(gemcraft::geometry::CutSpec {
            angle: 45.,
            offset: 0.8,
            ..Default::default()
        })
        .unwrap();
        view.sync(&doc, &settings);
        assert!(view.rays.is_empty());
        assert!(view.message.contains("Design changed"));
    }
    #[test]
    fn bounded_rays_misses_and_reopen_have_explicit_nonmutating_behavior() {
        let mut view = LightPathView::default();
        let doc = Document::default();
        let settings = OpticalSettings::default();
        view.sync(&doc, &settings);
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(500., 400.));
        view.fire(&doc, &settings, rect, rect.left_top());
        assert!(view.rays.is_empty());
        assert!(view.message.contains("misses"));
        for _ in 0..17 {
            view.fire(&doc, &settings, rect, rect.center());
        }
        assert_eq!(view.rays.len(), 16);
        assert!(view.message.contains("limit"));
        view.open = false;
        view.open = true;
        view.sync(&doc, &settings);
        assert_eq!(view.rays.len(), 16);
        view.clear();
        assert!(view.rays.is_empty());
        assert!(!view.armed);
    }
}
