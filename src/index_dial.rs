//! Transient display dial. Mouse phase is continuous; authored teeth remain integers.
use crate::{
    camera::Camera,
    viewport::{accent, amber, project},
};
use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Vec2};
use gemcraft::{
    geometry::{CutSpec, Solid},
    guides::CuttingPlane,
    index_marks::{self, DragDial, IndexGuides},
};
#[derive(Clone, Debug)]
pub struct IndexDrag {
    pub motion: DragDial,
    pub indices: Vec<u32>,
}
#[cfg(test)]
pub fn demo() -> gemcraft::parametric::Document {
    use gemcraft::geometry::Side;
    let mut d = gemcraft::parametric::Document::default();
    for (side, angle, offset) in [
        (Side::Pavilion, 90., 0.78),
        (Side::Pavilion, 45., 0.52),
        (Side::Crown, 40., 0.62),
        (Side::Crown, 0., 0.45),
    ] {
        d.commit(CutSpec {
            side,
            angle,
            offset,
            symmetry: 4,
            ..Default::default()
        })
        .unwrap();
    }
    d
}
#[derive(Clone, Copy, Debug)]
pub struct DialGeometry {
    pub center: Pos2,
    pub radii: Vec2,
    pub pivot: Pos2,
    pub hand_tip: Pos2,
    pub rotation: f64,
    pub yaw: f64,
    pub flip: f32,
}
impl DialGeometry {
    pub fn new(
        camera: Camera,
        rect: Rect,
        lap: &CuttingPlane,
        gear: u32,
        motion: DragDial,
    ) -> Option<Self> {
        if gear == 0
            || !motion.phase.is_finite()
            || !motion.start_phase.is_finite()
            || rect.width() < 180.
            || rect.height() < 180.
        {
            return None;
        }
        let area = Rect::from_min_max(
            rect.left_top() + egui::vec2(42., 92.),
            rect.right_bottom() - egui::vec2(42., 42.),
        );
        let aspect = (camera.elevation.sin().abs() as f32).max(0.4);
        let radius = (rect.width().min(rect.height()) * 0.27 * camera.zoom as f32 * 1.62)
            .min(area.width() / 2. - 22.)
            .min((area.height() / 2. - 22.) / aspect)
            .max(25.);
        let mut g = Self {
            center: area.center(),
            radii: egui::vec2(radius, radius * aspect),
            pivot: project(camera, rect, lap.center),
            hand_tip: Pos2::ZERO,
            rotation: motion.rotation(gear),
            yaw: camera.yaw,
            flip: if camera.elevation < 0. { -1. } else { 1. },
        };
        g.hand_tip = g.at(motion.start_phase / gear as f64, 0.);
        Some(g)
    }
    pub fn at(self, turn: f64, outset: f32) -> Pos2 {
        let a = turn * std::f64::consts::TAU + self.yaw;
        self.center
            + egui::vec2(
                a.sin() as f32 * (self.radii.x + outset),
                -a.cos() as f32 * (self.radii.y + outset) * self.flip,
            )
    }
    pub fn tooth(self, tooth: u32, gear: u32, outset: f32) -> Pos2 {
        self.at(tooth as f64 / gear as f64 + self.rotation, outset)
    }
}
fn silhouette(camera: Camera, rect: Rect, solid: &Solid) -> Rect {
    solid
        .vertices()
        .into_iter()
        .map(|v| project(camera, rect, v))
        .fold(Rect::NOTHING, |r, p| r.union(Rect::from_min_max(p, p)))
        .expand(12.)
}
/// Choose a readable outside location first. If the stone fills the entire view,
/// use an opaque edge badge; no in-viewport placement can then be outside it.
pub fn place_label(view: Rect, stone: Rect, anchor: Pos2, size: Vec2, numbers: &[Rect]) -> Rect {
    let safe = Rect::from_min_max(
        view.left_top() + egui::vec2(14., 88.),
        view.right_bottom() - egui::vec2(14., 38.),
    );
    let clamp = |p: Pos2| {
        Rect::from_min_size(
            egui::pos2(
                p.x.clamp(safe.left(), (safe.right() - size.x).max(safe.left())),
                p.y.clamp(safe.top(), (safe.bottom() - size.y).max(safe.top())),
            ),
            size,
        )
    };
    let candidates = [
        anchor + egui::vec2(26., -size.y - 22.),
        anchor + egui::vec2(-size.x - 26., -size.y - 22.),
        anchor + egui::vec2(26., 24.),
        anchor + egui::vec2(-size.x - 26., 24.),
        safe.left_top(),
        egui::pos2(safe.right() - size.x, safe.top()),
        egui::pos2(safe.left(), safe.bottom() - size.y),
        egui::pos2(safe.right() - size.x, safe.bottom() - size.y),
        egui::pos2(stone.right() + 18., stone.center().y - size.y / 2.),
        egui::pos2(stone.left() - size.x - 18., stone.center().y - size.y / 2.),
    ];
    let candidates = candidates.map(clamp);
    let outside_exists = candidates.iter().any(|r| !r.intersects(stone));
    candidates
        .into_iter()
        .filter(|r| !outside_exists || !r.intersects(stone))
        .min_by(|a, b| {
            let score = |r: Rect| {
                let x = r.intersect(stone);
                let overlap = x.width().max(0.) * x.height().max(0.);
                overlap * 10000.
                    + numbers.iter().filter(|n| n.intersects(r)).count() as f32 * 1_000_000.
                    + r.center().distance(anchor)
            };
            score(*a).total_cmp(&score(*b))
        })
        .unwrap()
}
#[allow(clippy::too_many_arguments)]
pub fn paint(
    ui: &egui::Ui,
    rect: Rect,
    camera: Camera,
    solid: &Solid,
    lap: &CuttingPlane,
    spec: CutSpec,
    drag: &IndexDrag,
    guides: Option<&IndexGuides>,
) {
    let Some(g) = DialGeometry::new(camera, rect, lap, spec.gear, drag.motion) else {
        return;
    };
    let p = ui.painter_at(rect);
    let selected = spec.index % spec.gear;
    let guide = guides.and_then(|gs| index_marks::alignment(gs, selected));
    let subtitle = if spec.angle == 0. {
        "Flat cut · index does not change the plane".into()
    } else if let (Some(gs), Some(m)) = (guides, guide) {
        index_marks::alignment_label(gs, m)
    } else {
        format!(
            "{} cutting position{}",
            drag.indices.len().max(1),
            if drag.indices.len() == 1 { "" } else { "s" }
        )
    };
    let glow = guide.map(|m| crate::viewport::guide_color(m.kind));
    let ring: Vec<_> = (0..128).map(|i| g.at(i as f64 / 128., 0.)).collect();
    p.add(egui::Shape::closed_line(
        ring,
        Stroke::new(1., Color32::from_rgb(91, 106, 121)),
    ));
    let step = (1..=spec.gear)
        .find(|n| spec.gear.is_multiple_of(*n) && spec.gear / n <= 8)
        .unwrap();
    for tooth in 0..spec.gear {
        let active = tooth == selected;
        let partner = drag.indices.contains(&tooth);
        let length = if active {
            13.
        } else if partner {
            9.
        } else if tooth.is_multiple_of(step) {
            7.
        } else {
            3.5
        };
        let color = if active {
            amber()
        } else if partner {
            accent().gamma_multiply(0.65)
        } else {
            Color32::from_rgb(98, 111, 126)
        };
        p.line_segment(
            [
                g.tooth(tooth, spec.gear, -length),
                g.tooth(tooth, spec.gear, 2.),
            ],
            Stroke::new(
                if active {
                    2.5
                } else if partner {
                    1.8
                } else {
                    0.75
                },
                color,
            ),
        );
    }
    if let Some(gs) = guides {
        for mark in &gs.marks {
            let turn = mark.turn + g.rotation;
            let point = g.at(turn, 5.);
            let color = crate::viewport::guide_color(mark.kind).gamma_multiply(0.6);
            if mark.tooth.is_some() {
                p.line_segment([g.at(turn, 0.), g.at(turn, 5.)], Stroke::new(1.2, color));
            } else {
                for s in [-1., 1.] {
                    p.line_segment(
                        [
                            point + egui::vec2(-2., s * 2.),
                            point + egui::vec2(2., -s * 2.),
                        ],
                        Stroke::new(0.8, color),
                    );
                }
            }
        }
    }
    if let Some(color) = glow {
        let pulse = 0.86 + 0.14 * (ui.input(|i| i.time) * std::f64::consts::TAU).sin() as f32;
        let point = g.tooth(selected, spec.gear, 0.);
        for (radius, alpha) in [(19., 8), (14., 12), (10., 24), (6., 42)] {
            p.circle_filled(
                point,
                radius,
                Color32::from_rgba_unmultiplied(
                    color.r(),
                    color.g(),
                    color.b(),
                    (alpha as f32 * pulse) as u8,
                ),
            );
        }
        for (width, alpha) in [(15., 9), (9., 20), (4., 70)] {
            let arc = (0..17)
                .map(|i| {
                    g.at(
                        selected as f64 / spec.gear as f64
                            + g.rotation
                            + (i as f64 / 16. - 0.5) * 1.6 / spec.gear as f64,
                        0.,
                    )
                })
                .collect();
            p.add(egui::Shape::line(
                arc,
                Stroke::new(
                    width,
                    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha),
                ),
            ));
        }
        p.circle_filled(point, 3., color);
    }
    // One rigid straight segment, rooted at the actual selected cutting plane center.
    p.line_segment([g.pivot, g.hand_tip], Stroke::new(2.2, amber()));
    p.circle_filled(g.pivot, 4., amber());
    let radial = (g.hand_tip - g.center).normalized();
    let tangent = egui::vec2(-radial.y, radial.x);
    p.add(egui::Shape::convex_polygon(
        vec![
            g.hand_tip + radial * 6.,
            g.hand_tip - radial * 5. + tangent * 5.,
            g.hand_tip - radial * 5. - tangent * 5.,
        ],
        amber(),
        Stroke::NONE,
    ));
    let shown = |t| if t == 0 { spec.gear } else { t };
    let mut numbers = vec![];
    let mut teeth = vec![selected];
    if drag.indices.len() <= 8 {
        teeth.extend(drag.indices.iter().copied().filter(|i| *i < spec.gear));
    }
    teeth.extend((0..spec.gear).step_by(step as usize));
    let mut seen = std::collections::BTreeSet::new();
    for t in teeth {
        if !seen.insert(t) {
            continue;
        }
        let active = t == selected;
        let partner = drag.indices.contains(&t);
        let color = if active {
            amber()
        } else if partner {
            accent().gamma_multiply(0.8)
        } else {
            Color32::from_rgb(166, 180, 194)
        };
        let galley = p.layout_no_wrap(
            shown(t).to_string(),
            egui::FontId::monospace(if active { 16. } else { 13. }),
            color,
        );
        let r = Rect::from_center_size(g.tooth(t, spec.gear, 20.), galley.size());
        if !rect.shrink(5.).contains_rect(r)
            || numbers
                .iter()
                .any(|other: &Rect| other.expand(5.).intersects(r))
        {
            continue;
        }
        numbers.push(r);
        p.rect_filled(
            r.expand2(egui::vec2(3., 1.)),
            3.,
            crate::theme::current().stage.1.gamma_multiply(0.88),
        );
        p.galley(r.min, galley, color);
    }
    let title = p.layout_no_wrap(
        format!("Index {}", shown(selected)),
        egui::FontId::monospace(15.),
        amber(),
    );
    let detail = p.layout(
        subtitle,
        egui::FontId::proportional(12.),
        Color32::LIGHT_GRAY,
        (rect.width() - 54.).clamp(110., 260.),
    );
    let size = egui::vec2(
        title.size().x.max(detail.size().x) + 22.,
        title.size().y + detail.size().y + 20.,
    );
    let label = place_label(
        rect,
        silhouette(camera, rect, solid),
        g.hand_tip,
        size,
        &numbers,
    );
    p.rect_filled(label, 5., Color32::from_rgb(20, 27, 36));
    p.rect_stroke(
        label,
        5.,
        Stroke::new(1.2, glow.unwrap_or(amber())),
        egui::StrokeKind::Inside,
    );
    p.galley(label.min + egui::vec2(11., 8.), title.clone(), amber());
    p.galley(
        label.min + egui::vec2(11., 11. + title.size().y),
        detail,
        Color32::LIGHT_GRAY,
    );
    p.text(
        rect.left_top() + egui::vec2(18., 79.),
        egui::Align2::LEFT_TOP,
        "DRAGGING INDEX",
        egui::FontId::monospace(10.),
        amber(),
    );
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_millis(16));
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn continuous_rotation_wraps_without_changing_teeth_and_hand_is_rooted_at_lap() {
        let camera = Camera::default();
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 560.));
        let spec = CutSpec::default();
        let lap = gemcraft::guides::cutting_plane(spec, 1.).unwrap();
        let a = DialGeometry::new(
            camera,
            rect,
            &lap,
            96,
            DragDial {
                phase: 95.9,
                start_phase: 95.,
            },
        )
        .unwrap();
        let b = DialGeometry::new(
            camera,
            rect,
            &lap,
            96,
            DragDial {
                phase: 96.1,
                start_phase: 95.,
            },
        )
        .unwrap();
        assert!(a.tooth(0, 96, 0.).distance(b.tooth(0, 96, 0.)) < 5.);
        assert_eq!(a.hand_tip, b.hand_tip);
        assert_eq!(a.pivot, project(camera, rect, lap.center));
        assert_ne!(a.rotation, b.rotation);
    }
    #[test]
    fn labels_prefer_empty_space_and_front_view_dial_stays_legible() {
        let view = Rect::from_min_size(Pos2::ZERO, egui::vec2(700., 500.));
        let stone = Rect::from_min_max(egui::pos2(250., 180.), egui::pos2(450., 360.));
        let r = place_label(
            view,
            stone,
            egui::pos2(420., 220.),
            egui::vec2(180., 52.),
            &[],
        );
        assert!(view.contains_rect(r));
        assert!(!stone.intersects(r));
        let lap = gemcraft::guides::cutting_plane(CutSpec::default(), 1.).unwrap();
        let g = DialGeometry::new(
            Camera {
                elevation: 0.,
                ..Default::default()
            },
            view,
            &lap,
            96,
            DragDial {
                phase: 12.,
                start_phase: 0.,
            },
        )
        .unwrap();
        assert!(g.radii.y >= g.radii.x * 0.399);
    }
}
