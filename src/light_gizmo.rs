//! A directional-source wireframe on an illustrative orbit, never part of ray tracing.
use crate::camera::Camera;
use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Vec2};
use gemcraft::{
    geometry::{Solid, Vec3},
    optics::{OpticalSettings, STUDIO_LIGHT_RADIUS_DEGREES, srgb_to_linear},
};

#[derive(Clone)]
struct Profile {
    segments: Vec<[Vec3; 2]>,
    diameter: f64,
    mapped: bool,
    dark: bool,
}
fn cap_point(x: f64, y: f64) -> Vec3 {
    let r = (x * x + y * y).sqrt().max(1.);
    let (x, y) = (x / r, y / r);
    Vec3::new(x, y, (1. - x * x - y * y).max(0.).sqrt())
}
impl Profile {
    fn from_settings(settings: &OpticalSettings) -> Self {
        let Some(map) = &settings.environment else {
            let a = f64::from(STUDIO_LIGHT_RADIUS_DEGREES).to_radians();
            let p = |i: usize| {
                let t = i as f64 * std::f64::consts::TAU / 96.;
                Vec3::new(a.sin() * t.cos(), a.sin() * t.sin(), a.cos())
            };
            return Self {
                segments: (0..96).map(|i| [p(i), p(i + 1)]).collect(),
                diameter: f64::from(STUDIO_LIGHT_RADIUS_DEGREES) * 2.,
                mapped: false,
                dark: false,
            };
        };
        let linear: Vec<_> = (0..=255).map(srgb_to_linear).map(f64::from).collect();
        let mut radiance = vec![0.; 256 * 256];
        let mut bins = [0.; 91];
        let mut peak: f64 = 0.;
        for (i, rgb) in map.rgb.as_chunks::<3>().0.iter().enumerate() {
            let x = (i % 256) as f64 / 127.5 - 1.;
            let y = 1. - (i / 256) as f64 / 127.5;
            if x * x + y * y >= 1. {
                continue;
            }
            let l = linear[rgb[0] as usize] * 0.2126 * f64::from(settings.light_color[0])
                + linear[rgb[1] as usize] * 0.7152 * f64::from(settings.light_color[1])
                + linear[rgb[2] as usize] * 0.0722 * f64::from(settings.light_color[2]);
            radiance[i] = l;
            peak = peak.max(l);
            let z = (1. - x * x - y * y).sqrt();
            // The map is an orthographic hemisphere: dOmega = du*dv / z.
            bins[z.acos().to_degrees().ceil().min(90.) as usize] += l / z;
        }
        let total: f64 = bins.iter().sum();
        let mut cumulative = 0.;
        let radius = bins
            .iter()
            .position(|v| {
                cumulative += v;
                cumulative >= total * 0.95
            })
            .unwrap_or(0);
        let mut segments = vec![];
        if peak > 0. {
            let level = peak * 0.1;
            let sample = |x: usize, y: usize| radiance[(y * 255 / 64) * 256 + x * 255 / 64] - level;
            // A bounded marching-squares contour of 10% peak map luminance.
            for y in 0..64 {
                for x in 0..64 {
                    let vertices = [(x, y), (x + 1, y), (x + 1, y + 1), (x, y + 1)];
                    let mut crossings = vec![];
                    for i in 0..4 {
                        let (a, b) = (vertices[i], vertices[(i + 1) % 4]);
                        let (va, vb) = (sample(a.0, a.1), sample(b.0, b.1));
                        if (va > 0.) != (vb > 0.) {
                            let t = va / (va - vb);
                            let px = a.0 as f64 + (b.0 as f64 - a.0 as f64) * t;
                            let py = a.1 as f64 + (b.1 as f64 - a.1 as f64) * t;
                            crossings.push(cap_point(px / 32. - 1., 1. - py / 32.));
                        }
                    }
                    for pair in crossings.as_chunks::<2>().0 {
                        segments.push([pair[0], pair[1]]);
                    }
                }
            }
        }
        Self {
            segments,
            diameter: radius as f64 * 2.,
            mapped: true,
            dark: total == 0.,
        }
    }
}
fn map_axes(direction: Vec3) -> (Vec3, Vec3) {
    let x = Vec3::new(0., 0., 1.).cross(direction);
    let x = if x.length() < 0.0001 {
        Vec3::new(1., 0., 0.)
    } else {
        x.normalized()
    };
    (x, direction.cross(x))
}
const LAMP_DISTANCE: f64 = 3.2;
const CLEARANCE: f32 = 12.;
fn cross(a: Vec2, b: Vec2) -> f32 {
    a.x * b.y - a.y * b.x
}
fn hull(mut points: Vec<Pos2>) -> Vec<Pos2> {
    points.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    points.dedup_by(|a, b| a.distance_sq(*b) < 1e-8);
    if points.len() < 3 {
        return points;
    }
    let mut lower: Vec<Pos2> = vec![];
    for &p in &points {
        while lower.len() > 1
            && cross(
                lower[lower.len() - 1] - lower[lower.len() - 2],
                p - lower[lower.len() - 1],
            ) <= 0.
        {
            lower.pop();
        }
        lower.push(p);
    }
    let mut upper: Vec<Pos2> = vec![];
    for &p in points.iter().rev() {
        while upper.len() > 1
            && cross(
                upper[upper.len() - 1] - upper[upper.len() - 2],
                p - upper[upper.len() - 1],
            ) <= 0.
        {
            upper.pop();
        }
        upper.push(p);
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    lower
}
/// Parametric interval inside the padded convex polygon, including its boundary.
fn inside_interval(line: [Pos2; 2], polygon: &[Pos2], padding: f32) -> Option<[f32; 2]> {
    if polygon.len() < 3 {
        return None;
    }
    let mut enter: f32 = 0.;
    let mut leave: f32 = 1.;
    for i in 0..polygon.len() {
        let edge = polygon[(i + 1) % polygon.len()] - polygon[i];
        let value = cross(edge, line[0] - polygon[i]) + padding * edge.length();
        let rate = cross(edge, line[1] - line[0]);
        if rate.abs() < 1e-7 {
            if value < 0. {
                return None;
            }
        } else if rate > 0. {
            enter = enter.max(-value / rate);
        } else {
            leave = leave.min(-value / rate);
        }
        if enter > leave {
            return None;
        }
    }
    Some([enter, leave])
}
struct Layout {
    rect: Rect,
    right: Vec3,
    up: Vec3,
    eye: Vec3,
    origin: Vec3,
    scale: f32,
    back: f64,
    silhouette: Vec<Pos2>,
    gem_bounds: Rect,
}
impl Layout {
    fn new(rect: Rect, camera: Camera, solid: &Solid) -> Self {
        let (right, up, eye) = camera.axes();
        let scale = 0.27 * rect.width().min(rect.height()) * camera.zoom as f32;
        let vertices = solid
            .vertices()
            .into_iter()
            .map(|p| p / camera.extent.max(1e-12))
            .collect::<Vec<_>>();
        let minimum = vertices.iter().fold(
            Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY),
            |a, p| Vec3::new(a.x.min(p.x), a.y.min(p.y), a.z.min(p.z)),
        );
        let maximum = vertices.iter().fold(
            Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY),
            |a, p| Vec3::new(a.x.max(p.x), a.y.max(p.y), a.z.max(p.z)),
        );
        let origin = if vertices.is_empty() {
            Vec3::default()
        } else {
            (minimum + maximum) * 0.5
        };
        let project =
            |p: Vec3| rect.center() + egui::vec2(p.dot(right) as f32, -p.dot(up) as f32) * scale;
        let silhouette = hull(vertices.iter().map(|p| project(*p)).collect());
        let gem_bounds = Rect::from_points(&silhouette).expand(CLEARANCE);
        let back = vertices
            .iter()
            .map(|p| p.dot(eye))
            .fold(f64::INFINITY, f64::min)
            - 0.15;
        Self {
            rect,
            right,
            up,
            eye,
            origin,
            scale,
            back,
            silhouette,
            gem_bounds,
        }
    }
    fn project(&self, p: Vec3) -> Pos2 {
        self.rect.center()
            + egui::vec2(p.dot(self.right) as f32, -p.dot(self.up) as f32) * self.scale
    }
    fn source(&self, d: Vec3) -> Vec3 {
        self.origin + d * LAMP_DISTANCE
    }
    fn occluded(&self, p: Pos2, padding: f32) -> bool {
        inside_interval([p, p], &self.silhouette, padding).is_some()
    }
    fn lines(&self, mut a: Vec3, mut b: Vec3) -> Vec<[Pos2; 2]> {
        let (za, zb) = (a.dot(self.eye), b.dot(self.eye));
        if za > self.back && zb > self.back {
            return vec![];
        }
        if za > self.back {
            a = a + (b - a) * ((self.back - za) / (zb - za));
        } else if zb > self.back {
            b = a + (b - a) * ((self.back - za) / (zb - za));
        }
        let line = [self.project(a), self.project(b)];
        let r = self.rect.shrink(3.);
        let frame = [
            r.left_top(),
            r.right_top(),
            r.right_bottom(),
            r.left_bottom(),
        ];
        let Some([start, end]) = inside_interval(line, &frame, 0.) else {
            return vec![];
        };
        let line = [line[0].lerp(line[1], start), line[0].lerp(line[1], end)];
        if let Some([start, end]) = inside_interval(line, &self.silhouette, CLEARANCE) {
            let mut visible = vec![];
            if start > 0. {
                visible.push([line[0], line[0].lerp(line[1], start)]);
            }
            if end < 1. {
                visible.push([line[0].lerp(line[1], end), line[1]]);
            }
            visible
        } else {
            vec![line]
        }
    }
}
struct Parts {
    lines: Vec<[Pos2; 2]>,
    handle: Option<Pos2>,
}
impl Parts {
    fn hit(&self, pos: Pos2, layout: &Layout) -> bool {
        layout.rect.contains(pos)
            && !layout.occluded(pos, CLEARANCE)
            && (self.handle.is_some_and(|p| p.distance(pos) < 10.)
                || self.lines.iter().any(|line| distance(pos, *line) < 6.))
    }
}
fn distance(point: Pos2, line: [Pos2; 2]) -> f32 {
    let d = line[1] - line[0];
    let t = ((point - line[0]).dot(d) / d.length_sq().max(1e-9)).clamp(0., 1.);
    point.distance(line[0] + d * t)
}
fn rotated(direction: Vec3, camera: Camera, delta: Vec2, radius: f32, sign: f64) -> Vec3 {
    let (right, up, _) = camera.axes();
    let rotation =
        (up * f64::from(delta.x) + right * f64::from(delta.y)) * (sign / f64::from(radius));
    let angle = rotation.length();
    if angle < 1e-12 || !angle.is_finite() {
        return direction;
    }
    let axis = rotation / angle;
    (direction * angle.cos()
        + axis.cross(direction) * angle.sin()
        + axis * (axis.dot(direction) * (1. - angle.cos())))
    .normalized()
}
fn set_direction(settings: &mut OpticalSettings, direction: Vec3) {
    if direction.x.hypot(direction.y) > 1e-8 {
        settings.light_azimuth =
            ((direction.x.atan2(direction.y).to_degrees() + 180.).rem_euclid(360.) - 180.) as f32;
    }
    settings.light_elevation = direction.z.clamp(-1., 1.).asin().to_degrees() as f32;
}
struct Drag {
    previous: Pos2,
    sign: f64,
    outside: bool,
    fine: bool,
}
pub struct LightGizmo {
    pub visible: bool,
    key: Option<(u64, [u32; 3])>,
    profile: Profile,
    drag: Option<Drag>,
    last_frame: Option<u64>,
    last_consumed: bool,
    pub handle: Option<Pos2>,
    pub grab_point: Option<Pos2>,
    shown: bool,
    pub rect: Option<Rect>,
}
impl Default for LightGizmo {
    fn default() -> Self {
        Self {
            visible: true,
            key: None,
            profile: Profile {
                segments: vec![],
                diameter: 36.,
                mapped: false,
                dark: false,
            },
            drag: None,
            last_frame: None,
            last_consumed: false,
            handle: None,
            grab_point: None,
            shown: false,
            rect: None,
        }
    }
}
impl LightGizmo {
    fn reconcile(&mut self, settings: &OpticalSettings) {
        let key = (
            settings.environment.as_ref().map_or(0, |m| m.hash),
            settings.light_color.map(f32::to_bits),
        );
        if self.key != Some(key) {
            self.profile = Profile::from_settings(settings);
            self.key = Some(key);
        }
    }
    fn parts(&self, layout: &Layout, direction: Vec3) -> Parts {
        let mut parts = Parts {
            lines: vec![],
            handle: None,
        };
        if direction.dot(layout.eye) >= 0. || layout.silhouette.len() < 3 {
            return parts;
        }
        let (x, y) = map_axes(direction);
        let world = |p: Vec3| layout.source(x * p.x + y * p.y + direction * p.z);
        for line in &self.profile.segments {
            parts
                .lines
                .extend(layout.lines(world(line[0]), world(line[1])));
        }
        parts.lines.retain(|line| line[0].distance(line[1]) > 0.5);
        let source = layout.source(direction);
        let p = layout.project(source);
        if source.dot(layout.eye) <= layout.back
            && layout.rect.shrink(10.).contains(p)
            && !layout.occluded(p, CLEARANCE + 10.)
        {
            parts.handle = Some(p);
        }
        parts
    }
    fn hit(&self, pos: Pos2, layout: &Layout, direction: Vec3) -> bool {
        self.parts(layout, direction).hit(pos, layout)
    }
    /// Return true for every frame owned by a lamp gesture, including mouse-up.
    pub fn interact(
        &mut self,
        ui: &egui::Ui,
        rect: Rect,
        camera: Camera,
        solid: &Solid,
        settings: &mut OpticalSettings,
        allowed: bool,
    ) -> bool {
        self.reconcile(settings);
        if !self.visible || !allowed || !ui.is_enabled() {
            self.drag = None;
            self.shown = false;
            self.handle = None;
            self.grab_point = None;
            self.rect = None;
            return false;
        }
        let frame = ui.ctx().cumulative_frame_nr();
        if self.last_frame == Some(frame) {
            return self.last_consumed;
        }
        self.last_frame = Some(frame);
        let mut consumed = self.drag.is_some();
        for event in ui.input(|i| i.events.clone()) {
            match event {
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers,
                    ..
                } => {
                    if ui.ctx().layer_id_at(pos) == Some(ui.layer_id())
                        && settings.light_direction().dot(camera.axes().2) < 0.
                        && self.hit(
                            pos,
                            &Layout::new(rect, camera, solid),
                            settings.light_direction(),
                        )
                    {
                        let (_, _, eye) = camera.axes();
                        self.drag = Some(Drag {
                            previous: pos,
                            sign: if settings.light_direction().dot(eye) < 0. {
                                -1.
                            } else {
                                1.
                            },
                            outside: false,
                            fine: modifiers.shift || ui.input(|i| i.modifiers.shift),
                        });
                        consumed = true;
                    }
                }
                egui::Event::PointerMoved(pos) => {
                    self.move_to(pos, rect, camera, settings, ui.input(|i| i.modifiers.shift))
                }
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    ..
                } => {
                    if self.drag.is_some() {
                        consumed = true;
                        self.move_to(pos, rect, camera, settings, ui.input(|i| i.modifiers.shift));
                        self.drag = None;
                    }
                }
                egui::Event::WindowFocused(false) => {
                    self.drag = None;
                }
                egui::Event::PointerGone => {
                    if let Some(drag) = &mut self.drag {
                        drag.outside = true;
                    }
                }
                egui::Event::ModifiersChanged(m) if m.shift => {
                    if let Some(drag) = &mut self.drag {
                        drag.fine = true;
                    }
                }
                _ => {}
            }
        }
        // Immediate child viewports bypass the app's raw-input hook. Recover an
        // outside release only during our own captured lamp gesture; never grab input.
        #[cfg(not(test))]
        if self.drag.as_ref().is_some_and(|d| d.outside)
            && crate::pointer_drag::primary_down() == Some(false)
        {
            self.drag = None;
            consumed = true;
        }
        if self.drag.is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }
        self.last_consumed = consumed;
        consumed
    }
    fn move_to(
        &mut self,
        pos: Pos2,
        rect: Rect,
        camera: Camera,
        settings: &mut OpticalSettings,
        fine: bool,
    ) {
        if let Some(drag) = &mut self.drag {
            drag.fine |= fine;
            let delta = pos - drag.previous;
            drag.previous = pos;
            if delta != Vec2::ZERO {
                set_direction(
                    settings,
                    rotated(
                        settings.light_direction(),
                        camera,
                        delta * if drag.fine { 0.1 } else { 1. },
                        (0.27
                            * rect.width().min(rect.height())
                            * camera.zoom as f32
                            * LAMP_DISTANCE as f32)
                            .max(12.),
                        drag.sign,
                    ),
                );
            }
        }
    }
    pub fn paint(
        &mut self,
        ui: &egui::Ui,
        rect: Rect,
        camera: Camera,
        solid: &Solid,
        settings: &OpticalSettings,
        allowed: bool,
    ) {
        if !self.visible || !allowed {
            self.shown = false;
            self.handle = None;
            self.grab_point = None;
            self.rect = None;
            return;
        }
        self.reconcile(settings);
        self.rect = Some(rect);
        let direction = settings.light_direction();
        if direction.dot(camera.axes().2) >= 0. {
            self.shown = false;
            self.handle = None;
            self.grab_point = None;
            return;
        }
        let layout = Layout::new(rect, camera, solid);
        let parts = self.parts(&layout, direction);
        self.handle = parts.handle;
        self.grab_point = parts.handle.or_else(|| {
            parts
                .lines
                .iter()
                .max_by(|a, b| a[0].distance(a[1]).total_cmp(&b[0].distance(b[1])))
                .map(|line| line[0].lerp(line[1], 0.5))
        });
        self.shown = parts.handle.is_some() || !parts.lines.is_empty();
        if !self.shown {
            return;
        }
        let active = settings.light_intensity > 0.
            && settings.light_color.iter().any(|c| *c > 0.)
            && !self.profile.dark;
        let color = if active {
            Color32::from(egui::Rgba::from_rgb(
                settings.light_color[0],
                settings.light_color[1],
                settings.light_color[2],
            ))
        } else {
            Color32::GRAY
        };
        // A warm keyline keeps a white source legible over bright gemstones.
        let line_color = if color == Color32::WHITE {
            Color32::from_rgb(255, 210, 115)
        } else {
            color
        };
        let painter = ui.painter_at(rect);
        let mut dash_phase = 0.;
        for line in &parts.lines {
            for part in dash_parts(*line, &mut dash_phase) {
                painter.line_segment(part, Stroke::new(2.5, Color32::BLACK.gamma_multiply(0.5)));
                painter.line_segment(part, Stroke::new(1.2, line_color.gamma_multiply(0.75)));
            }
        }
        if let Some(center) = parts.handle {
            painter.circle_filled(center, 7., Color32::BLACK.gamma_multiply(0.5));
            painter.circle_stroke(
                center,
                5.5,
                Stroke::new(1.3, line_color.gamma_multiply(0.85)),
            );
            for axis in [Vec2::X, Vec2::Y] {
                painter.line_segment(
                    [center - axis * 2.5, center + axis * 2.5],
                    Stroke::new(1., line_color),
                );
            }
        }
        let compact = rect.width() < 300. || rect.height() < 160.;
        let label = if compact {
            format!(
                "Light {}{:.0}°",
                if self.profile.mapped { "~" } else { "" },
                self.profile.diameter
            )
        } else {
            format!(
                "Light{} · {}{:.0}° across{}",
                " (background)",
                if self.profile.mapped { "~" } else { "" },
                self.profile.diameter,
                if active { "" } else { " · off" }
            )
        };
        let font = egui::FontId::proportional(if compact { 10. } else { 12. });
        let galley = painter.layout_no_wrap(label, font, line_color);
        let anchor = parts
            .handle
            .or_else(|| parts.lines.first().map(|line| line[0]))
            .unwrap();
        let size = galley.size();
        let positions = [
            anchor + egui::vec2(12., -size.y - 6.),
            anchor - egui::vec2(size.x + 12., size.y + 6.),
            anchor + egui::vec2(12., 9.),
            anchor + egui::vec2(-size.x - 12., 9.),
        ];
        if let Some(pos) = positions.into_iter().find(|pos| {
            let label = Rect::from_min_size(*pos, size).expand(3.);
            rect.shrink(3.).contains_rect(label) && !label.intersects(layout.gem_bounds)
        }) {
            painter.rect_filled(
                Rect::from_min_size(pos - egui::vec2(3., 2.), size + egui::vec2(6., 4.)),
                3.,
                Color32::BLACK.gamma_multiply(0.65),
            );
            painter.galley(pos, galley, line_color);
        }
        if let Some(pos) = ui.input(|i| i.pointer.hover_pos())
            && ui.is_enabled()
            && ui.ctx().layer_id_at(pos) == Some(ui.layer_id())
            && parts.hit(pos, &layout)
        {
            if self.drag.is_none() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
            }
            ui.interact(Rect::from_center_size(pos,egui::vec2(2.,2.)),ui.id().with("light_source_hint"),egui::Sense::hover())
                .on_hover_text("Drag the lamp to orbit the light; Shift+drag for fine adjustment. The orbit is illustrative: this source has direction and angular size, not a physical distance. The lamp appears only in the background and is hidden by the stone. Rotate the view to reveal it; hidden parts do not intercept gem drags. A mapped source shows a 10%-brightness outline and an approximate 95%-power spread. Light guide is excluded from saved images.");
        }
    }
    pub fn diagnostics(&self) -> serde_json::Value {
        serde_json::json!({"visible":self.visible,"shown":self.shown,"dragging":self.drag.is_some(),"outside_drag":self.drag.as_ref().is_some_and(|d|d.outside),"handle":self.handle.map(|p|[p.x,p.y]),"grab_point":self.grab_point.map(|p|[p.x,p.y]),"diameter_degrees":self.profile.diameter,"mapped":self.profile.mapped,"dark":self.profile.dark,"outline_segments":self.profile.segments.len()})
    }
}
fn dash_parts(line: [Pos2; 2], phase: &mut f32) -> Vec<[Pos2; 2]> {
    let length = line[0].distance(line[1]);
    let mut parts = vec![];
    let mut at = 0.;
    while length - at > 0.001 {
        let p = phase.rem_euclid(12.);
        let on = p < 6.;
        let span = ((if on { 6. } else { 12. }) - p).min(length - at);
        let end = at + span;
        if on {
            parts.push([
                line[0].lerp(line[1], at / length),
                line[0].lerp(line[1], end / length),
            ]);
        }
        *phase = (p + span).rem_euclid(12.);
        at = end;
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn background_parts_hide_front_lamps_and_respect_the_stone_silhouette() {
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 500.));
        let camera = Camera::default();
        let solid = gemcraft::optimizer::demo().solid;
        let layout = Layout::new(rect, camera, &solid);
        let (right, _, eye) = camera.axes();
        let mut guide = LightGizmo::default();
        guide.reconcile(&OpticalSettings::default());
        let front = right * 0.6 + eye * 0.8;
        let p = guide.parts(&layout, front);
        assert!(p.lines.is_empty() && p.handle.is_none());
        assert!(!guide.hit(layout.project(layout.source(front)), &layout, front));
        let rear = right * 0.6 - eye * 0.8;
        let p = guide.parts(&layout, rear);
        assert!(!p.lines.is_empty() && p.handle.is_some());
        for line in p.lines {
            for t in [0., 0.25, 0.5, 0.75, 1.] {
                assert!(!layout.occluded(line[0].lerp(line[1], t), CLEARANCE - 1.));
            }
        }
        assert!(!layout.occluded(p.handle.unwrap(), CLEARANCE + 9.));
        guide.reconcile(&OpticalSettings {
            environment: Some(gemcraft::dispersion::inspection_light()),
            ..Default::default()
        });
        let hidden = guide.parts(&layout, -eye);
        assert!(hidden.handle.is_none() && hidden.lines.is_empty());
        assert!(!guide.hit(layout.project(layout.source(-eye)), &layout, -eye));
    }
    #[test]
    fn background_lamp_leaves_the_frame_instead_of_clamping_over_the_gem() {
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(400., 300.));
        let camera = Camera {
            zoom: 3.,
            ..Default::default()
        };
        let solid = gemcraft::optimizer::demo().solid;
        let layout = Layout::new(rect, camera, &solid);
        let (right, _, eye) = camera.axes();
        let mut guide = LightGizmo::default();
        guide.reconcile(&OpticalSettings::default());
        let direction = right * 0.6 - eye * 0.8;
        let p = guide.parts(&layout, direction);
        assert!(p.lines.is_empty() && p.handle.is_none());
        assert!(!guide.hit(rect.right_center() - egui::vec2(5., 0.), &layout, direction));
    }
    #[test]
    fn far_outline_keeps_visible_gaps_across_short_contour_segments() {
        let mut phase = 0.;
        let visible: f32 = (0..96)
            .flat_map(|i| {
                dash_parts(
                    [egui::pos2(i as f32, 0.), egui::pos2(i as f32 + 1., 0.)],
                    &mut phase,
                )
            })
            .map(|s| s[0].distance(s[1]))
            .sum();
        assert!(
            (visible - 48.).abs() < 0.01,
            "A tessellated outline must retain gaps, got {visible} visible pixels out of 96"
        );
    }
    #[test]
    fn footprint_tracks_real_broad_small_and_black_sources() {
        let broad = Profile::from_settings(&OpticalSettings::default());
        assert_eq!(broad.diameter, 36.);
        let small = Profile::from_settings(&OpticalSettings {
            environment: Some(gemcraft::dispersion::inspection_light()),
            ..Default::default()
        });
        assert!(!small.dark && small.diameter >= 6. && small.diameter <= 10.);
        assert!(!small.segments.is_empty());
        let black = Profile::from_settings(&OpticalSettings {
            environment: Some(std::sync::Arc::new(
                gemcraft::assets::LightingMap::from_rgb("black".into(), vec![0; 256 * 256 * 3])
                    .unwrap(),
            )),
            ..Default::default()
        });
        assert!(black.dark && black.segments.is_empty());
        let mut rgb = vec![0; 256 * 256 * 3];
        for center in [64, 191] {
            for y in 121..134 {
                for x in center - 6..center + 7 {
                    rgb[(y * 256 + x) * 3..(y * 256 + x) * 3 + 3].fill(255);
                }
            }
        }
        let multi = Profile::from_settings(&OpticalSettings {
            environment: Some(std::sync::Arc::new(
                gemcraft::assets::LightingMap::from_rgb("two sources".into(), rgb).unwrap(),
            )),
            ..Default::default()
        });
        assert!(multi.diameter > 50.);
        assert!(multi.segments.iter().flatten().any(|p| p.x > 0.3));
        assert!(multi.segments.iter().flatten().any(|p| p.x < -0.3));
        let red_map = std::sync::Arc::new(
            gemcraft::assets::LightingMap::from_rgb("red".into(), [255, 0, 0].repeat(256 * 256))
                .unwrap(),
        );
        assert!(
            Profile::from_settings(&OpticalSettings {
                environment: Some(red_map.clone()),
                light_color: [0., 0., 1.],
                ..Default::default()
            })
            .dark
        );
        assert!(
            !Profile::from_settings(&OpticalSettings {
                environment: Some(red_map),
                light_color: [1., 0., 0.],
                ..Default::default()
            })
            .dark
        );
    }
    #[test]
    fn batched_release_is_owned_for_relayout_and_shift_drag_is_fine() {
        fn run(fine: bool) -> f64 {
            let ctx = egui::Context::default();
            let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(400., 300.));
            let camera = Camera::default();
            let mut s = OpticalSettings::default();
            let (right, _, eye) = camera.axes();
            set_direction(&mut s, right * 0.6 - eye * 0.8);
            let solid = Solid::cube();
            let before = s.light_direction();
            let mut g = LightGizmo::default();
            let mut first = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(rect),
                    ..Default::default()
                },
                |ui| g.paint(ui, rect, camera, &solid, &s, true),
            );
            first.textures_delta.clear();
            let start = g.handle.unwrap();
            let end = start + egui::vec2(20., 5.);
            let modifiers = if fine {
                egui::Modifiers::SHIFT
            } else {
                egui::Modifiers::NONE
            };
            let event = |pos, pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers,
            };
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(rect),
                    events: vec![
                        egui::Event::ModifiersChanged(modifiers),
                        egui::Event::PointerMoved(start),
                        event(start, true),
                        egui::Event::PointerMoved(start.lerp(end, 0.5)),
                        egui::Event::ModifiersChanged(egui::Modifiers::NONE),
                        egui::Event::PointerButton {
                            pos: end,
                            button: egui::PointerButton::Primary,
                            pressed: false,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                    ..Default::default()
                },
                |ui| {
                    assert!(g.interact(ui, rect, camera, &solid, &mut s, true));
                    let moved = s.light_direction();
                    assert!(g.interact(ui, rect, camera, &solid, &mut s, true));
                    assert_eq!(s.light_direction(), moved);
                    assert!(g.drag.is_none());
                },
            );
            out.textures_delta.clear();
            before.dot(s.light_direction()).clamp(-1., 1.).acos()
        }
        let coarse = run(false);
        let fine = run(true);
        assert!(coarse > 0.01 && (fine / coarse - 0.1).abs() < 0.005);
    }
    #[test]
    fn direction_round_trips_wrap_poles_and_repeated_rotations_stay_finite() {
        for (a, e) in [
            (-180., 0.),
            (179.99, 45.),
            (50., 89.99),
            (0., -90.),
            (12., 90.),
        ] {
            let mut s = OpticalSettings {
                light_azimuth: a,
                light_elevation: e,
                ..Default::default()
            };
            let d = s.light_direction();
            set_direction(&mut s, d);
            assert!((s.light_direction() - d).length() < 1e-6);
            for _ in 0..200 {
                let direction = s.light_direction();
                set_direction(
                    &mut s,
                    rotated(
                        direction,
                        Camera::default(),
                        egui::vec2(30., -20.),
                        120.,
                        1.,
                    ),
                );
            }
            assert!(s.validate().is_ok());
        }
    }
}
