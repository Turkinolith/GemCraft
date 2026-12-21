use crate::camera::Camera;
use eframe::egui::{self, Color32, Pos2, Rect, Stroke};
use gemcraft::{
    geometry::{CutSpec, Solid, Vec3},
    guides::{CuttingPlane, cutting_plane},
};

/// Teal for selection and confirmations, shaded for the current theme.
pub fn accent() -> Color32 {
    crate::theme::current().accent
}
/// Amber for the pending cut and warnings, shaded for the current theme.
pub fn amber() -> Color32 {
    crate::theme::current().amber
}

pub struct ViewScene<'a> {
    pub camera: Camera,
    pub solid: &'a Solid,
    pub pending: Option<usize>,
    pub selected: Option<usize>,
    pub filled: bool,
    pub wire: bool,
    pub hidden: bool,
    pub ghost: Option<&'a Solid>,
    pub gear: u32,
    pub cut: Option<CutSpec>,
    pub index_guides: Option<&'a gemcraft::index_marks::IndexGuides>,
    pub index_drag: Option<crate::index_dial::IndexDrag>,
}

pub fn project(camera: Camera, rect: Rect, v: Vec3) -> Pos2 {
    let (right, up, _) = camera.axes();
    let scale = rect.width().min(rect.height()) as f64 * 0.27 * camera.zoom / camera.extent;
    Pos2::new(
        rect.center().x + (v.dot(right) * scale) as f32,
        rect.center().y - (v.dot(up) * scale) as f32,
    )
}

/// The visible facets of a convex solid have disjoint projected interiors.
/// Skip polygon boundaries so a click along a seam cannot toggle either side.
pub fn pick_face(
    solid: &Solid,
    camera: Camera,
    rect: Rect,
    point: Pos2,
) -> Option<&gemcraft::geometry::Face> {
    let (_, _, eye) = camera.axes();
    solid
        .faces
        .iter()
        .filter(|face| face.normal.dot(eye) > 1e-7)
        .find(|face| {
            let mut winding = 0.0_f32;
            for (a, b) in face
                .vertices
                .iter()
                .zip(face.vertices.iter().cycle().skip(1))
            {
                let a = project(camera, rect, *a);
                let edge = project(camera, rect, *b) - a;
                let distance = edge.rot90().dot(point - a) / edge.length();
                if !distance.is_finite()
                    || distance.abs() < 1.0
                    || (winding != 0.0 && winding != distance.signum())
                {
                    return false;
                }
                winding = distance.signum();
            }
            winding != 0.0
        })
}

pub fn paint(ui: &mut egui::Ui, rect: Rect, scene: ViewScene<'_>) {
    let ViewScene {
        camera,
        solid,
        pending,
        selected,
        filled,
        wire,
        hidden,
        ghost,
        gear,
        cut,
        index_guides,
        index_drag,
    } = scene;
    let p = ui.painter_at(rect);
    let theme = crate::theme::current();
    crate::theme::paint_stage(&p, rect, theme);
    let (right, up, eye) = camera.axes();
    let scale = rect.width().min(rect.height()) as f64 * 0.27 * camera.zoom / camera.extent;
    let project = |v: Vec3| {
        Pos2::new(
            rect.center().x + (v.dot(right) * scale) as f32,
            rect.center().y - (v.dot(up) * scale) as f32,
        )
    };
    // A restrained reference grid, behind the model, never part of cutting geometry.
    for i in -4..=4 {
        let v = i as f64 * 0.5;
        let color = theme.grid;
        p.line_segment(
            [
                project(Vec3::new(v, -2.0, -1.05) * camera.extent),
                project(Vec3::new(v, 2.0, -1.05) * camera.extent),
            ],
            Stroke::new(0.7, color),
        );
        p.line_segment(
            [
                project(Vec3::new(-2.0, v, -1.05) * camera.extent),
                project(Vec3::new(2.0, v, -1.05) * camera.extent),
            ],
            Stroke::new(0.7, color),
        );
    }
    let lap = cut
        .and_then(|spec| cutting_plane(spec, camera.extent).ok())
        .map(|lap| {
            // With a valid preview the retained stone lies entirely behind the lap.
            // Looking along its outward normal therefore puts the lap in front of
            // every overlapping stone pixel. Reverse this for a fully removed-side
            // stone (e.g. an invalid over-deep draft). No depth heuristic based on
            // screen position or selected facet centroids is used.
            let vertices = solid.vertices();
            let removed_side = vertices
                .iter()
                .all(|v| lap.normal.dot(*v) - lap.offset >= -1e-8);
            let front = if removed_side {
                lap.normal.dot(eye) < 0.0
            } else {
                lap.normal.dot(eye) >= 0.0
            };
            (lap, front)
        });
    if let Some((lap, false)) = &lap {
        paint_lap(&p, camera, rect, lap);
    }
    if let Some(g) = ghost {
        for f in &g.faces {
            for i in 0..f.vertices.len() {
                p.line_segment(
                    [
                        project(f.vertices[i]),
                        project(f.vertices[(i + 1) % f.vertices.len()]),
                    ],
                    Stroke::new(0.8, Color32::from_rgb(65, 71, 81)),
                );
            }
        }
    }
    let mut visible: Vec<_> = solid
        .faces
        .iter()
        .filter(|f| f.normal.dot(eye) > 1e-7)
        .collect();
    visible.sort_by(|a, b| {
        let depth = |f: &gemcraft::geometry::Face| {
            f.vertices.iter().map(|v| v.dot(eye)).sum::<f64>() / f.vertices.len() as f64
        };
        depth(a).total_cmp(&depth(b))
    });
    let light = (eye * 0.7 + up * 0.6 + right * (-0.4)).normalized();
    for f in visible {
        let is_pending = pending.is_some() && f.tier == pending;
        let is_selected = selected.is_some() && f.tier == selected;
        let base = if is_pending {
            [230.0, 158.0, 71.0]
        } else if is_selected {
            [97.0, 225.0, 204.0]
        } else {
            theme.stone
        };
        let intensity = (0.36 + 0.60 * f.normal.dot(light).max(0.0)) as f32;
        let color = Color32::from_rgb(
            (base[0] * intensity) as u8,
            (base[1] * intensity) as u8,
            (base[2] * intensity) as u8,
        );
        let color = if f.frosted && !is_pending {
            color.lerp_to_gamma(Color32::from_rgb(179, 193, 203), 0.42)
        } else {
            color
        };
        let points = f.vertices.iter().map(|v| project(*v)).collect();
        let edge = if is_pending {
            amber()
        } else if is_selected {
            accent()
        } else {
            theme.stone_edge
        };
        let stroke = if wire {
            Stroke::new(if is_pending { 1.6 } else { 1.0 }, edge)
        } else {
            Stroke::NONE
        };
        p.add(facet_shape(
            points,
            if filled { color } else { Color32::TRANSPARENT },
            stroke,
        ));
    }
    // Draw occluded edges after the opaque faces so the toggle actually reveals them.
    if hidden {
        for f in &solid.faces {
            if f.normal.dot(eye) <= 0.0 {
                for i in 0..f.vertices.len() {
                    let points = [
                        project(f.vertices[i]),
                        project(f.vertices[(i + 1) % f.vertices.len()]),
                    ];
                    p.add(egui::Shape::dashed_line(
                        &points,
                        Stroke::new(0.8, Color32::from_rgb(75, 96, 110)),
                        5.0,
                        4.0,
                    ));
                }
            }
        }
    }
    let parts = crate::terms::hovered_parts(ui.ctx());
    if !parts.is_empty() {
        paint_part_glow(&p, ui.ctx(), solid, eye, &parts, &project);
    }
    if let Some((lap, true)) = &lap {
        paint_lap(&p, camera, rect, lap);
    }
    if let Some((lap, _)) = &lap {
        let spec = cut.unwrap();
        let index = lap
            .index
            .map(|i| format!("Index {}", if i == 0 { spec.gear } else { i }))
            .unwrap_or_else(|| "Table / culet".into());
        crate::theme::outlined_text(
            &p,
            rect.left_top() + egui::vec2(18.0, 58.0),
            egui::Align2::LEFT_TOP,
            format!(
                "Lap plane · {index} · {:.2}° · {:.4} mm",
                spec.angle,
                spec.offset * gemcraft::parametric::MM_PER_UNIT
            ),
            egui::FontId::proportional(12.0),
            theme.stage_amber,
        );
    }
    // View-relative axes and cardinal index labels make orbit direction inspectable.
    paint_axis_gizmo(
        &p,
        Pos2::new(rect.left() + 58.0, rect.bottom() - 62.0),
        right,
        up,
        eye,
    );
    if let (Some(drag), Some((lap, _)), Some(spec)) = (&index_drag, &lap, cut) {
        crate::index_dial::paint(ui, rect, camera, solid, lap, spec, drag, index_guides);
    } else if camera.elevation.abs() > 1.4 {
        paint_top_indices(ui, rect, camera, gear, index_guides);
    }
}

// Clipping is in f64, but epaint receives f32 screen positions. Distinct 3D
// vertices can collapse onto one pixel position and produce unbounded stroke
// joins. Clean only the projected display path; authored geometry stays intact.
fn facet_points(points: Vec<Pos2>) -> Vec<Pos2> {
    let mut clean: Vec<Pos2> = Vec::with_capacity(points.len());
    for point in points {
        if clean.last().is_none_or(|last| last.distance(point) > 0.01) {
            clean.push(point);
        }
    }
    if clean.len() > 1 && clean[0].distance(*clean.last().unwrap()) <= 0.01 {
        clean.pop();
    }
    while clean.len() > 2 {
        let n = clean.len();
        let redundant = (0..n).find(|&i| {
            let a = clean[i] - clean[(i + n - 1) % n];
            let b = clean[(i + 1) % n] - clean[i];
            (a.x * b.y - a.y * b.x).abs() <= 0.01 * (a.length() + b.length())
        });
        if let Some(i) = redundant {
            clean.remove(i);
        } else {
            break;
        }
    }
    clean
}

/// Soft violet, distinct from the amber pending cut and the teal selection.
const GLOW: Color32 = Color32::from_rgb(168, 92, 255);

/// A gently pulsing glow over the faces a hovered term names. Faces on the far
/// side get a faint outline so a part hidden from this angle still shows.
fn paint_part_glow(
    p: &egui::Painter,
    ctx: &egui::Context,
    solid: &Solid,
    eye: Vec3,
    parts: &[crate::terms::Part],
    project: &dyn Fn(Vec3) -> Pos2,
) {
    let time = ctx.input(|i| i.time);
    let pulse = (0.5 + 0.5 * (time * std::f64::consts::TAU / 1.6).sin()) as f32;
    for f in &solid.faces {
        if !parts
            .iter()
            .any(|&part| crate::terms::face_in_part(part, f.normal, f.tier))
        {
            continue;
        }
        let points: Vec<Pos2> = f.vertices.iter().map(|v| project(*v)).collect();
        if f.normal.dot(eye) > 1e-7 {
            p.add(facet_shape(
                points.clone(),
                GLOW.gamma_multiply(0.38 + 0.32 * pulse),
                Stroke::NONE,
            ));
            // A wide faint halo under a bright edge reads as a glow.
            glow_edges(
                p,
                &points,
                Stroke::new(5.0 + 4.0 * pulse, GLOW.gamma_multiply(0.18 + 0.14 * pulse)),
            );
            glow_edges(
                p,
                &points,
                Stroke::new(1.8 + 0.8 * pulse, GLOW.gamma_multiply(0.8 + 0.2 * pulse)),
            );
        } else {
            glow_edges(
                p,
                &points,
                Stroke::new(1.2, GLOW.gamma_multiply(0.3 + 0.3 * pulse)),
            );
        }
    }
    if parts.contains(&crate::terms::Part::Meetpoints) {
        for v in solid.vertices() {
            let at = project(v);
            p.circle_filled(
                at,
                2.5 + 2.0 * pulse,
                GLOW.gamma_multiply(0.5 + 0.5 * pulse),
            );
        }
    }
    ctx.request_repaint();
}

/// Edges as separate segments with round caps: a closed path's miter joins
/// spike on the acute corners of near-edge-on facets.
fn glow_edges(p: &egui::Painter, points: &[Pos2], stroke: Stroke) {
    let n = points.len();
    for i in 0..n {
        let (a, b) = (points[i], points[(i + 1) % n]);
        p.line_segment([a, b], stroke);
        p.circle_filled(a, stroke.width * 0.5, stroke.color);
    }
}

fn facet_shape(points: Vec<Pos2>, fill: Color32, stroke: Stroke) -> egui::Shape {
    let points = facet_points(points);
    let n = points.len();
    let acute = n >= 3
        && (0..n).any(|i| {
            let a = (points[(i + n - 1) % n] - points[i]).normalized();
            let b = (points[(i + 1) % n] - points[i]).normalized();
            a.dot(b) > 0.8
        });
    if n >= 3 && !acute {
        return egui::Shape::convex_polygon(points, fill, stroke);
    }
    // Near-edge-on facets can have arbitrarily acute corners. Render their fill
    // as a fan and their edges separately, avoiding unbounded closed-path miters.
    let mut shapes = Vec::new();
    if n >= 3 && fill != Color32::TRANSPARENT {
        let mut mesh = egui::Mesh::default();
        for point in &points {
            mesh.colored_vertex(*point, fill);
        }
        for i in 1..n - 1 {
            mesh.add_triangle(0, i as u32, i as u32 + 1);
        }
        shapes.push(egui::Shape::mesh(mesh));
    }
    if n >= 2 && stroke.width > 0. {
        for i in 0..n {
            shapes.push(egui::Shape::line_segment(
                [points[i], points[(i + 1) % n]],
                stroke,
            ));
        }
    }
    egui::Shape::Vec(shapes)
}

pub fn guide_color(kind: gemcraft::index_marks::MarkKind) -> Color32 {
    use gemcraft::index_marks::MarkKind;
    match kind {
        MarkKind::Cut => accent(),
        MarkKind::Half => Color32::from_rgb(207, 166, 255),
        _ => Color32::from_rgb(113, 171, 252),
    }
}
fn paint_top_indices(
    ui: &mut egui::Ui,
    rect: Rect,
    camera: Camera,
    gear: u32,
    guides: Option<&gemcraft::index_marks::IndexGuides>,
) {
    use gemcraft::index_marks::MarkKind;
    if gear == 0 {
        return;
    }
    let p = ui.painter_at(rect);
    let at = |turn: f64, radius: f64| {
        let phi = turn * std::f64::consts::TAU;
        project(
            camera,
            rect,
            Vec3::new(phi.sin() * radius, phi.cos() * radius, 0.) * camera.extent,
        )
    };
    p.add(egui::Shape::closed_line(
        (0..96).map(|i| at(i as f64 / 96., 1.52)).collect(),
        Stroke::new(0.6, Color32::from_rgb(62, 78, 98)),
    ));
    let label_step = if gear >= 240 {
        30
    } else if gear >= 100 {
        10
    } else {
        8
    };
    for tooth in 0..gear {
        let is_cut = guides.is_some_and(|g| {
            g.marks
                .iter()
                .any(|m| m.kind == MarkKind::Cut && m.tooth == Some(tooth))
        });
        let major = tooth == 0 || tooth.is_multiple_of(label_step) || is_cut;
        let turn = tooth as f64 / gear as f64;
        let color = if is_cut {
            accent()
        } else {
            Color32::from_gray(if major { 155 } else { 91 })
        };
        p.line_segment(
            [at(turn, if major { 1.43 } else { 1.48 }), at(turn, 1.52)],
            Stroke::new(if is_cut { 1.8 } else { 0.8 }, color),
        );
        if major {
            p.text(
                at(turn, 1.75),
                egui::Align2::CENTER_CENTER,
                if tooth == 0 { gear } else { tooth }.to_string(),
                egui::FontId::monospace(11.),
                color,
            );
        }
    }
    if let Some(guides) = guides {
        let ring_pixels = rect.width().min(rect.height()) as f64 * 0.27 * camera.zoom * 1.52;
        for (i, mark) in guides.marks.iter().enumerate() {
            let color = guide_color(mark.kind);
            let point = at(mark.turn, 1.57);
            if mark.kind == MarkKind::Cut {
                p.line_segment(
                    [at(mark.turn, 1.30), at(mark.turn, 1.53)],
                    Stroke::new(1.8, color),
                );
            } else {
                p.line_segment(
                    [at(mark.turn, 1.51), point],
                    Stroke::new(
                        if mark.kind == MarkKind::Half {
                            2.0
                        } else {
                            1.3
                        },
                        color,
                    ),
                );
                if mark.gap_turns * std::f64::consts::TAU * ring_pixels >= 80. {
                    let text = if mark.tooth.is_some() {
                        mark.kind.label().to_string()
                    } else {
                        format!("{}x", mark.kind.label())
                    };
                    let point = at(mark.turn, 1.63);
                    let font = egui::FontId::monospace(10.);
                    let galley = p.layout_no_wrap(text, font, color);
                    p.rect_filled(
                        Rect::from_center_size(point, galley.size() + egui::vec2(3., 2.)),
                        2.,
                        crate::theme::current().stage.1,
                    );
                    p.galley(point - galley.size() / 2., galley, color);
                }
            }
            if mark.tooth.is_none() {
                for sign in [-1., 1.] {
                    p.line_segment(
                        [
                            point + egui::vec2(-3., -3. * sign),
                            point + egui::vec2(3., 3. * sign),
                        ],
                        Stroke::new(1., color),
                    );
                }
            }
            ui.interact(
                Rect::from_center_size(point, egui::vec2(12., 12.)),
                ui.id().with(("fraction_guide", guides.tier_id, i)),
                egui::Sense::hover(),
            )
            .on_hover_text(match mark.tooth {
                Some(tooth) => format!(
                    "{} of gap from {}: tooth {} on gear {}",
                    mark.kind.label(),
                    guides.tier_name,
                    if tooth == 0 { gear } else { tooth },
                    gear
                ),
                None => format!(
                    "{} of gap from {}: between real teeth on gear {} (visual guide only)",
                    mark.kind.label(),
                    guides.tier_name,
                    gear
                ),
            });
        }
        let name = guides.tier_name.chars().take(24).collect::<String>();
        crate::theme::outlined_text(
            &p,
            rect.left_bottom() + egui::vec2(18., -18.),
            egui::Align2::LEFT_BOTTOM,
            format!("Guides: {name} · x = between teeth"),
            egui::FontId::proportional(10.),
            crate::theme::current().stage_muted,
        );
    }
}

/// Where the lap disk sits in the cutting plane, as (radius, centre).
///
/// On a faceting machine the stone touches the lap part-way out, never over
/// the arbor: the mast and dop arm come in from one side and the lap's centre
/// lies further along. In the stone frame the dop runs from the stone to the
/// side away from the facet being cut (+Z for pavilion facets, -Z for crown
/// facets), so the lap centre lies in the plane on the opposite side of where
/// the dop axis crosses it. The stone's contact sits at 55% of the radius,
/// clear of the arbor and inside the rim.
fn lap_disk(lap: &CuttingPlane) -> (f64, Vec3) {
    // The patch half-width is 1.65 display extents (see guides::cutting_plane).
    let extent = (lap.corners[1] - lap.corners[0]).length() / (2.0 * 1.65);
    let radius = 2.6 * extent;
    let n = lap.normal;
    let dop = Vec3::new(0.0, 0.0, if n.z > 0.0 { -1.0 } else { 1.0 });
    let along = dop - n * dop.dot(n);
    let along = if along.length() > 1e-6 {
        along * (1.0 / along.length())
    } else {
        // Table or culet: the dop is square to the lap; any in-plane direction.
        let u = lap.corners[1] - lap.corners[0];
        u * (1.0 / u.length())
    };
    (radius, lap.center - along * (0.55 * radius))
}

/// The cutting plane drawn as a faceting lap: a translucent steel disk with
/// concentric grit rings, a centre arbor and radial marks that turn slowly, so
/// the plane reads as the lap the stone is pressed against. The amber rim keeps
/// it recognisable as the pending cut. Even edge-on its outline stays visible.
fn paint_lap(p: &egui::Painter, camera: Camera, rect: Rect, lap: &CuttingPlane) {
    let u = lap.corners[1] - lap.corners[0];
    let v = lap.corners[3] - lap.corners[0];
    if u.length() <= 0.0 || v.length() <= 0.0 {
        return;
    }
    let (radius, center) = lap_disk(lap);
    let (u, v) = (u * (1.0 / u.length()), v * (1.0 / v.length()));
    let ctx = p.ctx();
    let time = ctx.input(|i| i.time);
    // One gentle turn every ten seconds.
    let spin = (time * std::f64::consts::TAU / 10.0) % std::f64::consts::TAU;
    ctx.request_repaint_after(std::time::Duration::from_millis(33));
    let at = |r: f64, a: f64| project(camera, rect, center + u * (r * a.cos()) + v * (r * a.sin()));
    const SEGMENTS: usize = 72;
    let rim: Vec<Pos2> = (0..SEGMENTS)
        .map(|i| at(radius, i as f64 / SEGMENTS as f64 * std::f64::consts::TAU))
        .collect();
    let area: f32 = (0..SEGMENTS)
        .map(|i| {
            let (a, b) = (rim[i], rim[(i + 1) % SEGMENTS]);
            a.x * b.y - b.x * a.y
        })
        .sum::<f32>()
        * 0.5;
    let amber = crate::theme::current().stage_amber;
    if area.abs() > 40.0 {
        // Brushed-steel fill: a static anisotropic sheen (the light does not
        // turn with the disk), brighter towards the centre.
        let mut mesh = egui::Mesh::default();
        mesh.colored_vertex(
            at(0.0, 0.0),
            Color32::from_rgba_unmultiplied(226, 230, 236, 96),
        );
        for (i, point) in rim.iter().enumerate() {
            let a = i as f64 / SEGMENTS as f64 * std::f64::consts::TAU;
            let sheen = (0.5 + 0.5 * (2.0 * (a - 0.7)).cos()) as f32;
            let grey = (150.0 + 80.0 * sheen) as u8;
            mesh.colored_vertex(
                *point,
                Color32::from_rgba_unmultiplied(
                    grey,
                    grey.saturating_add(4),
                    grey.saturating_add(10),
                    84,
                ),
            );
        }
        for i in 0..SEGMENTS as u32 {
            mesh.add_triangle(0, 1 + i, 1 + (i + 1) % SEGMENTS as u32);
        }
        p.add(egui::Shape::mesh(mesh));
        // Concentric grit rings.
        for (k, r) in [0.32, 0.5, 0.66, 0.8, 0.92].into_iter().enumerate() {
            let ring: Vec<Pos2> = (0..SEGMENTS)
                .map(|i| {
                    at(
                        radius * r,
                        i as f64 / SEGMENTS as f64 * std::f64::consts::TAU,
                    )
                })
                .collect();
            let alpha = if k % 2 == 0 { 120 } else { 75 };
            p.add(egui::Shape::closed_line(
                ring,
                Stroke::new(0.8, Color32::from_rgba_unmultiplied(70, 78, 90, alpha)),
            ));
        }
        // Radial marks and short scratches turn with the disk.
        for k in 0..6 {
            let a = spin + k as f64 * std::f64::consts::TAU / 6.0;
            p.line_segment(
                [at(radius * 0.2, a), at(radius * 0.95, a)],
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 70)),
            );
            let arc: Vec<Pos2> = (0..8)
                .map(|i| at(radius * (0.42 + 0.07 * k as f64), a + 0.5 + i as f64 * 0.05))
                .collect();
            p.add(egui::Shape::line(
                arc,
                Stroke::new(0.8, Color32::from_rgba_unmultiplied(40, 46, 56, 60)),
            ));
        }
        // Centre arbor and nut.
        let hub: Vec<Pos2> = (0..24)
            .map(|i| at(radius * 0.12, i as f64 / 24.0 * std::f64::consts::TAU))
            .collect();
        p.add(egui::Shape::convex_polygon(
            hub,
            Color32::from_rgba_unmultiplied(96, 104, 116, 170),
            Stroke::new(0.8, Color32::from_rgba_unmultiplied(220, 226, 232, 140)),
        ));
        let nut: Vec<Pos2> = (0..6)
            .map(|i| at(radius * 0.06, spin + i as f64 / 6.0 * std::f64::consts::TAU))
            .collect();
        p.add(egui::Shape::convex_polygon(
            nut,
            Color32::from_rgba_unmultiplied(170, 178, 188, 190),
            Stroke::NONE,
        ));
    }
    p.add(egui::Shape::closed_line(
        rim,
        Stroke::new(1.6, amber.gamma_multiply(0.85)),
    ));
}

/// A small shaded 3D axis triad: tapered shafts with cone tips, drawn back to
/// front, with axes pointing away from the viewer dimmer and thinner.
fn paint_axis_gizmo(p: &egui::Painter, origin: Pos2, right: Vec3, up: Vec3, eye: Vec3) {
    let length = 38.0;
    let mut axes = [
        (
            Vec3::new(1.0, 0.0, 0.0),
            "X",
            Color32::from_rgb(232, 96, 104),
        ),
        (
            Vec3::new(0.0, 1.0, 0.0),
            "Y",
            Color32::from_rgb(64, 200, 150),
        ),
        (
            Vec3::new(0.0, 0.0, 1.0),
            "Z",
            Color32::from_rgb(92, 142, 245),
        ),
    ];
    // Far axes first so nearer ones overlap them.
    axes.sort_by(|a, b| a.0.dot(eye).total_cmp(&b.0.dot(eye)));
    let shade = |c: Color32, k: f32| {
        Color32::from_rgb(
            (c.r() as f32 * k).min(255.0) as u8,
            (c.g() as f32 * k).min(255.0) as u8,
            (c.b() as f32 * k).min(255.0) as u8,
        )
    };
    let ball = |p: &egui::Painter| {
        p.circle_filled(
            origin + egui::vec2(0.8, 1.2),
            5.6,
            Color32::from_black_alpha(90),
        );
        p.circle_filled(origin, 5.0, Color32::from_gray(150));
        p.circle_filled(origin + egui::vec2(0.6, 0.8), 3.8, Color32::from_gray(120));
        p.circle_filled(
            origin + egui::vec2(-1.4, -1.5),
            2.0,
            Color32::from_gray(235),
        );
        p.circle_stroke(origin, 5.0, Stroke::new(0.8, Color32::from_gray(60)));
    };
    let mut ball_drawn = false;
    for (axis, label, color) in axes {
        let depth = axis.dot(eye) as f32;
        if depth >= 0.0 && !ball_drawn {
            ball(p);
            ball_drawn = true;
        }
        let dir = egui::vec2(axis.dot(right) as f32, -axis.dot(up) as f32);
        let near = 0.5 + 0.5 * depth; // 0 pointing away … 1 pointing at the viewer
        let fade = 0.55 + 0.45 * near;
        let width = 1.6 + 1.4 * near;
        let tip = origin + dir * length;
        if dir.length() > 0.12 {
            let n = dir.normalized();
            let perp = egui::vec2(-n.y, n.x);
            let base = origin + dir * length * 0.68;
            // Shaft: lit half and shaded half give it a round, tubular look.
            let start = origin + n * 4.0;
            p.add(egui::Shape::convex_polygon(
                vec![
                    start + perp * width * 0.5,
                    base + perp * width * 0.5,
                    base,
                    start,
                ],
                shade(color, 1.15 * fade),
                Stroke::NONE,
            ));
            p.add(egui::Shape::convex_polygon(
                vec![
                    start,
                    base,
                    base - perp * width * 0.5,
                    start - perp * width * 0.5,
                ],
                shade(color, 0.7 * fade),
                Stroke::NONE,
            ));
            // Cone: two faces of different brightness.
            let cone = 3.0 + 2.2 * near;
            p.add(egui::Shape::convex_polygon(
                vec![tip, base + perp * cone, base],
                shade(color, 1.25 * fade),
                Stroke::NONE,
            ));
            p.add(egui::Shape::convex_polygon(
                vec![tip, base, base - perp * cone],
                shade(color, 0.62 * fade),
                Stroke::NONE,
            ));
            p.circle_filled(base, 0.6, shade(color, 0.5 * fade));
        } else {
            // Pointing straight at or away from the viewer: an end-on cone.
            p.circle_filled(tip, 3.0 + 2.0 * near, shade(color, fade));
            p.circle_stroke(tip, 3.0 + 2.0 * near, Stroke::new(1.0, shade(color, 0.6)));
        }
        let at = if dir.length() > 0.12 {
            tip + dir.normalized() * 9.0
        } else {
            tip + egui::vec2(9.0, -9.0)
        };
        let radius = 5.0 + 1.6 * near;
        p.circle_filled(
            at + egui::vec2(0.6, 0.9),
            radius,
            Color32::from_black_alpha(80),
        );
        p.circle_filled(at, radius, shade(color, fade));
        p.circle_filled(
            at + egui::vec2(-radius * 0.3, -radius * 0.35),
            radius * 0.45,
            Color32::from_white_alpha((70.0 * fade) as u8),
        );
        p.circle_stroke(at, radius, Stroke::new(0.8, shade(color, 0.55)));
        p.text(
            at,
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(8.0 + 2.0 * near),
            Color32::from_white_alpha((150.0 + 105.0 * near) as u8),
        );
    }
    if !ball_drawn {
        ball(p);
    }
}

#[cfg(test)]
mod optimizer_display_tests {
    use super::*;
    #[test]
    fn optimized_facets_do_not_generate_screen_space_stroke_spikes() {
        let source = gemcraft::optimizer::demo();
        let optimized = gemcraft::optimizer::candidate(
            &source,
            gemcraft::optimizer::Ratios {
                pavilion: 0.9,
                crown: 1.1,
            },
        )
        .unwrap();
        let camera = Camera::default();
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(760., 500.));
        let ctx = egui::Context::default();
        for doc in [&source, &optimized] {
            for f in doc
                .solid
                .faces
                .iter()
                .filter(|f| f.normal.dot(camera.axes().2) > 1e-7)
            {
                let points: Vec<_> = f
                    .vertices
                    .iter()
                    .map(|v| project(camera, rect, *v))
                    .collect();
                let bounds = Rect::from_points(&points).expand(12.);
                let mut out = ctx.run_ui(Default::default(), |ui| {
                    ui.painter().add(facet_shape(
                        points.clone(),
                        Color32::WHITE,
                        Stroke::new(1., Color32::WHITE),
                    ));
                });
                let shapes = ctx.tessellate(out.shapes, out.pixels_per_point);
                out.textures_delta.clear();
                for shape in shapes {
                    if let egui::epaint::Primitive::Mesh(m) = shape.primitive {
                        assert!(
                            m.vertices.iter().all(|v| bounds.contains(v.pos)),
                            "Facet stroke escaped its screen-space bounds: face {:?}, bounds {:?}, outside {:?}",
                            f.vertices,
                            bounds,
                            m.vertices
                                .iter()
                                .filter(|v| !bounds.contains(v.pos))
                                .map(|v| v.pos)
                                .collect::<Vec<_>>()
                        );
                    }
                }
            }
        }
    }
}
