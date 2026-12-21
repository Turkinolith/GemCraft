//! Interface themes. Every theme keeps the meaning-carrying colours distinct:
//! amber for the pending cut and warnings, teal for selection, violet for the
//! term glow. Only their shade adapts so they stay readable on light themes.
use eframe::egui::{self, Color32, Pos2, Rect, Stroke};
use std::cell::Cell;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub dark: bool,
    /// Side panels and toolbars; may be translucent over the backdrop.
    pub panel: Color32,
    /// The title bar and status bar.
    pub chrome: Color32,
    pub window: Color32,
    /// The 3D view background, top to bottom (equal for a flat fill).
    pub stage: (Color32, Color32),
    pub grid: Color32,
    /// Captions and the lap readout drawn over the 3D view.
    pub stage_muted: Color32,
    pub stage_amber: Color32,
    /// Text fields and other recessed areas.
    pub field: Color32,
    pub inactive: Color32,
    pub inactive_weak: Color32,
    pub hovered: Color32,
    pub active: Color32,
    pub stroke: Color32,
    pub stroke_hovered: Color32,
    pub selection: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub amber: Color32,
    /// Base shading colour of uncut and cut facets in the 3D views.
    pub stone: [f32; 3],
    pub stone_edge: Color32,
    pub corner_radius: u8,
    /// Glossy highlights on buttons and a sky backdrop behind translucent panels.
    pub glossy: bool,
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// Graphite, used until the user picks another theme.
pub const DEFAULT: usize = 1;

pub const THEMES: &[Theme] = &[
    Theme {
        id: "midnight",
        name: "Midnight Slate",
        description: "The original dark blue-grey workshop.",
        dark: true,
        panel: rgb(23, 30, 40),
        chrome: rgb(18, 25, 34),
        window: rgb(23, 30, 40),
        stage: (rgb(17, 23, 32), rgb(17, 23, 32)),
        grid: rgb(30, 39, 51),
        stage_muted: rgb(144, 160, 178),
        stage_amber: rgb(245, 184, 99),
        field: rgb(14, 20, 29),
        inactive: rgb(33, 43, 56),
        inactive_weak: rgb(42, 54, 68),
        hovered: rgb(48, 61, 76),
        active: rgb(39, 95, 91),
        stroke: rgb(77, 96, 113),
        stroke_hovered: rgb(130, 164, 182),
        selection: rgb(36, 92, 89),
        text: rgb(210, 218, 226),
        muted: rgb(144, 160, 178),
        accent: rgb(102, 223, 204),
        amber: rgb(245, 184, 99),
        stone: [116., 174., 190.],
        stone_edge: rgb(157, 210, 219),
        corner_radius: 4,
        glossy: false,
    },
    Theme {
        id: "graphite",
        name: "Graphite",
        description: "Neutral charcoal greys with no colour cast.",
        dark: true,
        panel: rgb(33, 33, 35),
        chrome: rgb(24, 24, 26),
        window: rgb(38, 38, 40),
        stage: (rgb(26, 26, 28), rgb(18, 18, 19)),
        grid: rgb(40, 40, 43),
        stage_muted: rgb(152, 152, 158),
        stage_amber: rgb(245, 184, 99),
        field: rgb(20, 20, 21),
        inactive: rgb(50, 50, 53),
        inactive_weak: rgb(58, 58, 62),
        hovered: rgb(70, 70, 75),
        active: rgb(42, 94, 89),
        stroke: rgb(92, 92, 98),
        stroke_hovered: rgb(160, 160, 168),
        selection: rgb(40, 90, 86),
        text: rgb(222, 222, 226),
        muted: rgb(152, 152, 158),
        accent: rgb(102, 223, 204),
        amber: rgb(245, 184, 99),
        stone: [182., 188., 196.],
        stone_edge: rgb(214, 218, 226),
        corner_radius: 4,
        glossy: false,
    },
    Theme {
        id: "ember",
        name: "Ember",
        description: "Warm dark browns, like a lamplit bench.",
        dark: true,
        panel: rgb(38, 29, 24),
        chrome: rgb(28, 21, 17),
        window: rgb(43, 33, 27),
        stage: (rgb(30, 23, 19), rgb(19, 14, 11)),
        grid: rgb(48, 38, 31),
        stage_muted: rgb(182, 160, 140),
        stage_amber: rgb(255, 178, 82),
        field: rgb(22, 16, 13),
        inactive: rgb(57, 44, 36),
        inactive_weak: rgb(66, 51, 42),
        hovered: rgb(80, 63, 51),
        active: rgb(46, 94, 87),
        stroke: rgb(110, 88, 72),
        stroke_hovered: rgb(188, 156, 124),
        selection: rgb(42, 90, 84),
        text: rgb(236, 224, 212),
        muted: rgb(182, 160, 140),
        accent: rgb(110, 224, 204),
        amber: rgb(255, 178, 82),
        stone: [196., 204., 214.],
        stone_edge: rgb(232, 236, 242),
        corner_radius: 5,
        glossy: false,
    },
    Theme {
        id: "studio-light",
        name: "Studio Light",
        description: "Bright neutral panels with dark text.",
        dark: false,
        panel: rgb(234, 236, 239),
        chrome: rgb(220, 224, 230),
        window: rgb(246, 247, 249),
        stage: (rgb(214, 219, 226), rgb(186, 193, 202)),
        grid: rgb(176, 184, 194),
        stage_muted: rgb(78, 88, 100),
        stage_amber: rgb(150, 84, 0),
        field: rgb(255, 255, 255),
        inactive: rgb(222, 226, 231),
        inactive_weak: rgb(213, 218, 224),
        hovered: rgb(203, 210, 219),
        active: rgb(172, 222, 214),
        stroke: rgb(166, 175, 186),
        stroke_hovered: rgb(104, 118, 134),
        selection: rgb(176, 226, 218),
        text: rgb(28, 33, 40),
        muted: rgb(92, 102, 114),
        accent: rgb(0, 128, 118),
        amber: rgb(170, 98, 0),
        stone: [74., 128., 168.],
        stone_edge: rgb(32, 70, 100),
        corner_radius: 4,
        glossy: false,
    },
    Theme {
        id: "aero",
        name: "Aero",
        description: "Glossy sky blue and fresh green with glassy panels, in the spirit of the Frutiger Aero era.",
        dark: false,
        panel: Color32::from_rgba_unmultiplied_const(232, 243, 251, 172),
        chrome: Color32::from_rgba_unmultiplied_const(214, 236, 252, 226),
        window: Color32::from_rgba_unmultiplied_const(240, 248, 254, 236),
        stage: (rgb(14, 78, 152), rgb(84, 164, 222)),
        grid: rgb(64, 132, 196),
        stage_muted: rgb(226, 240, 252),
        stage_amber: rgb(255, 206, 120),
        field: rgb(255, 255, 255),
        inactive: rgb(222, 239, 252),
        inactive_weak: rgb(206, 230, 249),
        hovered: rgb(186, 224, 250),
        active: rgb(150, 216, 138),
        stroke: rgb(118, 170, 212),
        stroke_hovered: rgb(52, 136, 200),
        selection: rgb(166, 224, 146),
        text: rgb(18, 44, 70),
        muted: rgb(58, 94, 126),
        accent: rgb(0, 136, 150),
        amber: rgb(196, 104, 0),
        stone: [226., 241., 252.],
        stone_edge: rgb(255, 255, 255),
        corner_radius: 10,
        glossy: true,
    },
    Theme {
        id: "high-contrast",
        name: "High Contrast",
        description: "Black and white with bright accents, for readability.",
        dark: true,
        panel: rgb(0, 0, 0),
        chrome: rgb(0, 0, 0),
        window: rgb(10, 10, 10),
        stage: (rgb(0, 0, 0), rgb(0, 0, 0)),
        grid: rgb(48, 48, 48),
        stage_muted: rgb(214, 214, 214),
        stage_amber: rgb(255, 196, 0),
        field: rgb(0, 0, 0),
        inactive: rgb(24, 24, 24),
        inactive_weak: rgb(32, 32, 32),
        hovered: rgb(56, 56, 56),
        active: rgb(0, 96, 90),
        stroke: rgb(210, 210, 210),
        stroke_hovered: rgb(255, 255, 255),
        selection: rgb(0, 112, 104),
        text: rgb(255, 255, 255),
        muted: rgb(214, 214, 214),
        accent: rgb(0, 255, 222),
        amber: rgb(255, 196, 0),
        stone: [150., 210., 255.],
        stone_edge: rgb(255, 255, 255),
        corner_radius: 3,
        glossy: false,
    },
];

thread_local! {
    // The interface is single-threaded; per-thread state also keeps parallel
    // tests from seeing each other's theme.
    static CURRENT: Cell<usize> = const { Cell::new(DEFAULT) };
}

pub fn current() -> &'static Theme {
    &THEMES[CURRENT.with(Cell::get).min(THEMES.len() - 1)]
}
pub fn index() -> usize {
    CURRENT.with(Cell::get)
}
pub fn by_id(id: &str) -> Option<usize> {
    THEMES.iter().position(|t| t.id == id)
}
/// Selects theme `index` and restyles the interface.
pub fn set(ctx: &egui::Context, index: usize) {
    CURRENT.with(|c| c.set(index.min(THEMES.len() - 1)));
    crate::app::configure_ui(ctx);
}

/// egui visuals for a theme.
pub fn visuals(t: &Theme) -> egui::Visuals {
    let mut v = if t.dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    v.panel_fill = t.panel;
    v.window_fill = t.window;
    v.extreme_bg_color = t.field;
    v.selection.bg_fill = t.selection;
    v.selection.stroke.color = t.accent;
    v.widgets.active.bg_fill = t.active;
    v.widgets.hovered.bg_fill = t.hovered;
    v.widgets.inactive.bg_fill = t.inactive;
    v.widgets.inactive.weak_bg_fill = t.inactive_weak;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, t.stroke);
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, t.stroke_hovered);
    v.widgets.active.bg_stroke = Stroke::new(1.0, t.accent);
    for w in [
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
    ] {
        w.corner_radius = egui::CornerRadius::same(t.corner_radius);
    }
    if t.id == "midnight" {
        // The original look, exactly as it was before themes.
        return v;
    }
    v.override_text_color = Some(t.text);
    if !t.dark {
        v.selection.stroke.color = t.text;
    }
    v.hyperlink_color = t.accent;
    v.warn_fg_color = t.amber;
    v.widgets.noninteractive.bg_fill = t.panel;
    v.widgets.noninteractive.fg_stroke.color = t.text;
    v.widgets.hovered.weak_bg_fill = t.hovered;
    v.widgets.active.weak_bg_fill = t.active;
    v.widgets.open.weak_bg_fill = t.hovered;
    for w in [&mut v.widgets.noninteractive, &mut v.widgets.open] {
        w.corner_radius = egui::CornerRadius::same(t.corner_radius);
    }
    v.window_corner_radius = egui::CornerRadius::same(t.corner_radius.saturating_add(4));
    v.menu_corner_radius = egui::CornerRadius::same(t.corner_radius);
    v
}

/// A vertical two-colour gradient.
fn gradient(p: &egui::Painter, rect: Rect, top: Color32, bottom: Color32) {
    if top == bottom {
        p.rect_filled(rect, 0.0, top);
        return;
    }
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    p.add(egui::Shape::mesh(mesh));
}

/// The 3D view background.
pub fn paint_stage(p: &egui::Painter, rect: Rect, t: &Theme) {
    if t.glossy && t.id == current().id {
        // The sea scene, calmed under deep-blue water so geometry stays clear.
        paint_sea(p, rect, p.ctx().input(|i| i.time));
        gradient(
            p,
            rect,
            Color32::from_rgba_unmultiplied(t.stage.0.r(), t.stage.0.g(), t.stage.0.b(), 140),
            Color32::from_rgba_unmultiplied(t.stage.1.r(), t.stage.1.g(), t.stage.1.b(), 125),
        );
        return;
    }
    gradient(p, rect, t.stage.0, t.stage.1);
}

/// The window backdrop behind translucent panels (glossy themes only): a sky
/// with soft light bubbles and a fresh green horizon.
pub fn paint_backdrop(ctx: &egui::Context) {
    let t = current();
    if !t.glossy {
        return;
    }
    let rect = ctx.content_rect();
    let p = ctx.layer_painter(egui::LayerId::background());
    paint_sea(&p, rect, ctx.input(|i| i.time));
    // About 30 frames a second keeps the motion smooth without burning CPU.
    ctx.request_repaint_after(std::time::Duration::from_millis(33));
}

fn paint_sky(p: &egui::Painter, rect: Rect) {
    paint_sea(p, rect, 0.0);
}

/// Aero's backdrop, drawn procedurally: sunlight slanting into Caribbean
/// water, floating bubbles half filled with gently sloshing coloured water, a
/// dolphin and a sea turtle swimming past and a scattering of tropical fish.
/// `t` is seconds; every motion is slow and loops seamlessly.
pub fn paint_sea(p: &egui::Painter, rect: Rect, t: f64) {
    use std::f32::consts::TAU;
    let t = t as f32;
    let (w, h) = (rect.width(), rect.height());
    let s = w.min(h);
    let at = |x: f32, y: f32| Pos2::new(rect.left() + w * x, rect.top() + h * y);
    gradient(p, rect, rgb(70, 206, 226), rgb(6, 86, 146));
    // Sun rays fanning down from the surface, swaying slightly.
    let sun = at(0.22, -0.12);
    for k in 0..7 {
        let a = 0.55 + k as f32 * 0.16 + 0.03 * (t * 0.25 + k as f32).sin();
        let spread = 0.035 + 0.015 * (k % 3) as f32;
        let far = s * 2.2 + w;
        let dir = |a: f32| egui::vec2(a.cos(), a.sin());
        p.add(egui::Shape::convex_polygon(
            vec![
                sun,
                sun + dir(a - spread) * far,
                sun + dir(a + spread) * far,
            ],
            Color32::from_white_alpha(14 + 6 * (k % 2) as u8),
            Stroke::NONE,
        ));
    }
    // Caustic ripples near the surface.
    for k in 0..5 {
        let y = 0.04 + k as f32 * 0.045;
        let points: Vec<Pos2> = (0..=40)
            .map(|i| {
                let x = i as f32 / 40.0;
                let wave = (x * 18.0 + t * 0.6 + k as f32 * 1.7).sin() * 0.008
                    + (x * 31.0 - t * 0.4).sin() * 0.004;
                at(x, y + wave)
            })
            .collect();
        p.add(egui::Shape::line(
            points,
            Stroke::new(1.4, Color32::from_white_alpha(36 - 5 * k as u8)),
        ));
    }
    // Tiny rising bubbles.
    for k in 0..26 {
        let seed = k as f32 * 12.9898;
        let x = (seed.sin() * 43758.547).fract().abs();
        let speed = 0.012 + 0.01 * ((seed * 1.3).cos() * 0.5 + 0.5);
        let y = 1.05 - ((t * speed + x * 3.7).fract() * 1.1);
        let wobble = (t * 0.9 + seed).sin() * 0.006;
        let r = 1.2 + 2.0 * ((seed * 0.7).sin() * 0.5 + 0.5);
        p.circle_stroke(
            at(x + wobble, y),
            r,
            Stroke::new(0.8, Color32::from_white_alpha(90)),
        );
    }
    // Tropical fish: small schools crossing in both directions.
    let fish_colours = [
        rgb(255, 214, 64),
        rgb(255, 138, 64),
        rgb(64, 120, 255),
        rgb(255, 96, 150),
        rgb(120, 236, 120),
    ];
    for k in 0..14 {
        let lane = 0.3 + 0.55 * ((k as f32 * 0.618).fract());
        let dir = if k % 3 == 0 { -1.0 } else { 1.0 };
        let speed = 0.012 + 0.006 * (k % 4) as f32;
        let phase = (t * speed + k as f32 * 0.137).fract();
        let x = if dir > 0.0 {
            phase * 1.3 - 0.15
        } else {
            1.15 - phase * 1.3
        };
        let y = lane + (t * 0.8 + k as f32).sin() * 0.012;
        let size = s * (0.012 + 0.006 * (k % 3) as f32);
        paint_fish(
            p,
            at(x, y),
            size,
            dir,
            fish_colours[k % fish_colours.len()],
            t + k as f32,
        );
    }
    // The sea turtle paddles slowly from right to left.
    let turtle_phase = (t / 70.0).fract();
    let turtle = at(1.15 - turtle_phase * 1.3, 0.62 + (t * 0.3).sin() * 0.02);
    paint_turtle(p, turtle, s * 0.07, t);
    // The dolphin glides left to right on a gentle undulating path.
    let dolphin_phase = (t / 38.0 + 0.4).fract();
    let dx = dolphin_phase * 1.4 - 0.2;
    let dy = 0.36 + (dolphin_phase * TAU * 1.5).sin() * 0.05;
    let pitch = (dolphin_phase * TAU * 1.5).cos() * 0.05 * 1.5 * TAU * h / (w * 1.4);
    paint_dolphin(p, at(dx, dy), s * 0.1, -pitch.atan() * 0.6, t);
    // Floating bubbles, half filled with sloshing water of various colours.
    let bubbles = [
        (0.1, 0.32, 0.13, rgb(32, 196, 214)),
        (0.3, 0.74, 0.09, rgb(40, 178, 230)),
        (0.52, 0.22, 0.07, rgb(140, 110, 240)),
        (0.7, 0.66, 0.12, rgb(28, 190, 200)),
        (0.88, 0.3, 0.1, rgb(250, 140, 110)),
        (0.95, 0.82, 0.06, rgb(250, 210, 90)),
        (0.4, 0.46, 0.05, rgb(90, 220, 150)),
    ];
    for (k, (x, y, r, water)) in bubbles.into_iter().enumerate() {
        let k = k as f32;
        let c = at(
            x + (t * 0.05 + k).sin() * 0.015,
            y + (t * 0.07 + k * 1.9).sin() * 0.02,
        );
        let r = s * r;
        let tilt = (t * 0.6 + k * 2.1).sin() * 0.18;
        paint_bubble(p, c, r, water, tilt, t * 1.3 + k);
    }
}

/// A clear bubble with coloured water in its lower half; the surface tilts
/// and ripples as the water sloshes, and sunlight glints off the top.
fn paint_bubble(p: &egui::Painter, c: Pos2, r: f32, water: Color32, tilt: f32, t: f32) {
    use std::f32::consts::{PI, TAU};
    p.circle_filled(c, r, Color32::from_white_alpha(20));
    let surface = |x: f32| c.y + r * 0.08 + tilt * (x - c.x) + (x / r * 5.0 + t).sin() * r * 0.025;
    let mut poly = Vec::new();
    let n = 64;
    for i in 0..=n {
        let a = -PI / 2.0 + i as f32 / n as f32 * TAU;
        let q = c + egui::vec2(a.cos(), a.sin()) * r;
        if q.y >= surface(q.x) {
            poly.push(q);
        }
    }
    if poly.len() > 2 {
        let (right, left) = (poly[0].x, poly[poly.len() - 1].x);
        for i in 0..=16 {
            let x = left + (right - left) * i as f32 / 16.0;
            poly.push(Pos2::new(x, surface(x)));
        }
        p.add(egui::Shape::convex_polygon(
            poly,
            Color32::from_rgba_unmultiplied(water.r(), water.g(), water.b(), 120),
            Stroke::NONE,
        ));
        let line: Vec<Pos2> = (0..=16)
            .map(|i| {
                let x = left + (right - left) * i as f32 / 16.0;
                Pos2::new(x, surface(x))
            })
            .collect();
        p.add(egui::Shape::line(
            line,
            Stroke::new(1.2, Color32::from_white_alpha(120)),
        ));
    }
    p.circle_stroke(c, r, Stroke::new(1.4, Color32::from_white_alpha(150)));
    p.circle_stroke(
        c,
        r * 0.97,
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(200, 240, 255, 60)),
    );
    // Sun glint and a soft rim highlight.
    p.circle_filled(
        c + egui::vec2(-r * 0.42, -r * 0.48),
        r * 0.16,
        Color32::from_white_alpha(170),
    );
    p.circle_filled(
        c + egui::vec2(-r * 0.22, -r * 0.62),
        r * 0.06,
        Color32::from_white_alpha(200),
    );
}

fn ellipse(c: Pos2, rx: f32, ry: f32, angle: f32, n: usize) -> Vec<Pos2> {
    let (sa, ca) = angle.sin_cos();
    (0..n)
        .map(|i| {
            let a = i as f32 / n as f32 * std::f32::consts::TAU;
            let (x, y) = (a.cos() * rx, a.sin() * ry);
            c + egui::vec2(x * ca - y * sa, x * sa + y * ca)
        })
        .collect()
}

/// Maps local shape coordinates (x forward, y down) into the scene.
fn place(c: Pos2, size: f32, angle: f32, flip: f32) -> impl Fn(f32, f32) -> Pos2 {
    let (sa, ca) = angle.sin_cos();
    move |x: f32, y: f32| {
        let (x, y) = (x * size * flip, y * size);
        c + egui::vec2(x * ca - y * sa, x * sa + y * ca)
    }
}

fn paint_fish(p: &egui::Painter, c: Pos2, size: f32, dir: f32, colour: Color32, t: f32) {
    let q = place(c, size, 0.0, dir);
    let wag = (t * 6.0).sin() * 0.25;
    let fill = Color32::from_rgba_unmultiplied(colour.r(), colour.g(), colour.b(), 150);
    p.add(egui::Shape::convex_polygon(
        vec![
            q(-0.9, 0.0),
            q(-1.7, -0.6 + wag),
            q(-1.5, 0.0),
            q(-1.7, 0.6 + wag),
        ],
        fill,
        Stroke::NONE,
    ));
    p.add(egui::Shape::convex_polygon(
        ellipse(c, size * 1.1, size * 0.55, 0.0, 16),
        fill,
        Stroke::NONE,
    ));
    // A pale stripe and an eye.
    p.line_segment(
        [q(0.1, -0.5), q(0.1, 0.5)],
        Stroke::new(size * 0.22, Color32::from_white_alpha(110)),
    );
    p.circle_filled(q(0.65, -0.12), size * 0.1, Color32::from_black_alpha(160));
}

fn paint_turtle(p: &egui::Painter, c: Pos2, size: f32, t: f32) {
    // Faces left (flip = -1).
    let q = place(c, size, 0.0, -1.0);
    let paddle = (t * 1.2).sin() * 0.35;
    let skin = Color32::from_rgba_unmultiplied(122, 176, 120, 150);
    let shell = Color32::from_rgba_unmultiplied(88, 128, 70, 165);
    for (x, y, sweep) in [
        (0.55, -0.55, -0.9 + paddle),
        (0.55, 0.55, 0.9 - paddle),
        (-0.6, -0.45, -0.6 - paddle * 0.5),
        (-0.6, 0.45, 0.6 + paddle * 0.5),
    ] {
        let len = if x > 0.0 { 1.0 } else { 0.55 };
        let base = q(x, y);
        let tip = q(x - 0.5 * len, y + sweep * len);
        let side = q(x + 0.25, y);
        p.add(egui::Shape::convex_polygon(
            vec![base, tip, side],
            skin,
            Stroke::NONE,
        ));
    }
    p.add(egui::Shape::convex_polygon(
        ellipse(q(1.25, 0.0), size * 0.32, size * 0.26, 0.0, 14),
        skin,
        Stroke::NONE,
    ));
    p.add(egui::Shape::convex_polygon(
        ellipse(c, size * 1.0, size * 0.72, 0.0, 28),
        shell,
        Stroke::new(1.2, Color32::from_rgba_unmultiplied(220, 240, 200, 120)),
    ));
    // Shell plates.
    let plate = Stroke::new(1.0, Color32::from_rgba_unmultiplied(210, 230, 170, 110));
    p.add(egui::Shape::closed_line(
        ellipse(c, size * 0.42, size * 0.3, 0.0, 6),
        plate,
    ));
    for (x, y) in [(0.0, -0.3), (0.0, 0.3), (0.42, 0.0), (-0.42, 0.0)] {
        p.line_segment([q(x, y), q(x * 2.2, y * 2.2)], plate);
    }
}

fn paint_dolphin(p: &egui::Painter, c: Pos2, size: f32, pitch: f32, t: f32) {
    let q = place(c, size, pitch, 1.0);
    let body = Color32::from_rgba_unmultiplied(96, 150, 196, 165);
    let belly = Color32::from_rgba_unmultiplied(214, 236, 246, 120);
    let beat = (t * 2.2).sin() * 0.25;
    // Tail stock and flukes.
    p.add(egui::Shape::convex_polygon(
        vec![
            q(-0.6, -0.18),
            q(-1.45, -0.05 + beat * 0.4),
            q(-1.45, 0.08 + beat * 0.4),
            q(-0.6, 0.22),
        ],
        body,
        Stroke::NONE,
    ));
    p.add(egui::Shape::convex_polygon(
        vec![
            q(-1.4, beat * 0.4),
            q(-1.85, -0.38 + beat),
            q(-1.62, 0.02 + beat * 0.4),
            q(-1.85, 0.42 + beat),
        ],
        body,
        Stroke::NONE,
    ));
    // Body, belly, beak, dorsal and pectoral fins.
    p.add(egui::Shape::convex_polygon(
        vec![q(-0.15, -0.3), q(0.05, -0.85), q(0.35, -0.3)],
        body,
        Stroke::NONE,
    ));
    p.add(egui::Shape::convex_polygon(
        vec![q(0.3, 0.22), q(0.05, 0.62), q(0.55, 0.25)],
        body,
        Stroke::NONE,
    ));
    p.add(egui::Shape::convex_polygon(
        ellipse(c, size * 0.95, size * 0.33, pitch, 28),
        body,
        Stroke::NONE,
    ));
    p.add(egui::Shape::convex_polygon(
        ellipse(q(0.1, 0.14), size * 0.7, size * 0.14, pitch, 20),
        belly,
        Stroke::NONE,
    ));
    p.add(egui::Shape::convex_polygon(
        ellipse(q(1.05, 0.06), size * 0.28, size * 0.1, pitch + 0.08, 14),
        body,
        Stroke::NONE,
    ));
    p.circle_filled(q(0.68, -0.06), size * 0.045, Color32::from_black_alpha(170));
    // Sunlit back.
    p.add(egui::Shape::line(
        (0..=12)
            .map(|i| {
                let x = -0.7 + i as f32 / 12.0 * 1.5;
                q(x, -0.31 + (x * 1.3).powi(2) * 0.05)
            })
            .collect(),
        Stroke::new(1.2, Color32::from_white_alpha(100)),
    ));
}

/// A gel highlight on a button (glossy themes only): a bright sheen over the
/// upper half and a soft glow along the bottom edge.
pub fn paint_gloss(p: &egui::Painter, rect: Rect) {
    let t = current();
    if !t.glossy {
        return;
    }
    let inset = (t.corner_radius as f32 * 0.55).min(rect.height() * 0.3);
    let top = Rect::from_min_max(
        Pos2::new(rect.left() + inset, rect.top() + 1.5),
        Pos2::new(rect.right() - inset, rect.center().y),
    );
    gradient(
        p,
        top,
        Color32::from_white_alpha(170),
        Color32::from_white_alpha(28),
    );
    let glow = Rect::from_min_max(
        Pos2::new(rect.left() + inset, rect.bottom() - rect.height() * 0.3),
        Pos2::new(rect.right() - inset, rect.bottom() - 1.5),
    );
    gradient(
        p,
        glow,
        Color32::TRANSPARENT,
        Color32::from_rgba_unmultiplied(150, 230, 255, 90),
    );
}

/// The title and status bars: a glossy sky-blue bar in glossy themes, the
/// plain chrome colour otherwise (already painted by the panel frame).
pub fn paint_chrome(p: &egui::Painter, rect: Rect) {
    if !current().glossy {
        return;
    }
    gradient(p, rect, rgb(236, 248, 255), rgb(150, 206, 242));
    let sheen = Rect::from_min_max(rect.min, Pos2::new(rect.right(), rect.center().y));
    gradient(
        p,
        sheen,
        Color32::from_white_alpha(150),
        Color32::from_white_alpha(40),
    );
    p.line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        Stroke::new(1.0, rgb(92, 158, 214)),
    );
    p.line_segment(
        [rect.left_top(), rect.right_top()],
        Stroke::new(1.0, Color32::from_white_alpha(220)),
    );
}

/// A faint glass sheen down a panel (glossy themes only).
pub fn paint_glass(p: &egui::Painter, rect: Rect) {
    if !current().glossy {
        return;
    }
    let band = Rect::from_min_max(
        rect.min,
        Pos2::new(rect.right(), rect.top() + rect.height().min(140.0)),
    );
    gradient(p, band, Color32::from_white_alpha(90), Color32::TRANSPARENT);
}

/// A small live mock-up of a theme: toolbar, side panel with a selected row,
/// buttons, a warning line and a gem in the 3D view with a pending facet.
pub fn paint_preview(p: &egui::Painter, rect: Rect, t: &Theme) {
    let r = t.corner_radius as f32 * 0.6;
    if t.glossy {
        paint_sky(p, rect);
    } else {
        p.rect_filled(rect, 0.0, t.panel);
    }
    let bar = Rect::from_min_size(rect.min, egui::vec2(rect.width(), 22.0));
    p.rect_filled(bar, 0.0, t.panel);
    for (i, w) in [30.0, 30.0, 38.0].into_iter().enumerate() {
        let b = Rect::from_min_size(
            bar.min + egui::vec2(6.0 + i as f32 * 42.0, 4.0),
            egui::vec2(w, 14.0),
        );
        p.rect_filled(b, r, if i == 2 { t.active } else { t.inactive });
        p.rect_stroke(b, r, Stroke::new(1.0, t.stroke), egui::StrokeKind::Inside);
        if t.glossy {
            gradient(
                p,
                Rect::from_min_max(
                    b.min + egui::vec2(1.5, 1.0),
                    Pos2::new(b.right() - 1.5, b.center().y),
                ),
                Color32::from_white_alpha(130),
                Color32::from_white_alpha(20),
            );
        }
    }
    let side = Rect::from_min_max(
        Pos2::new(rect.left(), bar.bottom()),
        Pos2::new(rect.left() + rect.width() * 0.3, rect.bottom()),
    );
    p.rect_filled(side, 0.0, t.panel);
    for i in 0..4 {
        let row = Rect::from_min_size(
            side.min + egui::vec2(5.0, 8.0 + i as f32 * 17.0),
            egui::vec2(side.width() - 10.0, 13.0),
        );
        p.rect_filled(row, r, if i == 1 { t.selection } else { t.inactive_weak });
        p.line_segment(
            [row.left_center() + egui::vec2(4.0, 0.0), row.center()],
            Stroke::new(2.0, if i == 1 { t.text } else { t.muted }),
        );
    }
    let warn = side.left_bottom() + egui::vec2(6.0, -10.0);
    p.line_segment(
        [warn, warn + egui::vec2(side.width() * 0.6, 0.0)],
        Stroke::new(2.5, t.amber),
    );
    let stage = Rect::from_min_max(Pos2::new(side.right(), bar.bottom()), rect.max).shrink(4.0);
    paint_stage(p, stage, t);
    for i in 1..4 {
        let y = stage.top() + stage.height() * i as f32 / 4.0;
        p.line_segment(
            [Pos2::new(stage.left(), y), Pos2::new(stage.right(), y)],
            Stroke::new(0.6, t.grid),
        );
    }
    // A step-cut gem: table, crown facets around it, one pending, one selected.
    let c = stage.center();
    let s = stage.height().min(stage.width()) * 0.36;
    let outer: Vec<Pos2> = (0..8)
        .map(|i| {
            let a = std::f32::consts::TAU * (i as f32 + 0.5) / 8.0;
            c + egui::vec2(a.cos() * s * 1.25, a.sin() * s * 0.85)
        })
        .collect();
    let inner: Vec<Pos2> = outer.iter().map(|q| c + (*q - c) * 0.5).collect();
    for i in 0..8 {
        let quad = vec![outer[i], outer[(i + 1) % 8], inner[(i + 1) % 8], inner[i]];
        let shade = 0.55 + 0.4 * ((i as f32 * 0.9).sin() * 0.5 + 0.5);
        let fill = match i {
            1 => rgb(230, 158, 71),
            5 => rgb(97, 225, 204),
            _ => Color32::from_rgb(
                (t.stone[0] * shade) as u8,
                (t.stone[1] * shade) as u8,
                (t.stone[2] * shade) as u8,
            ),
        };
        p.add(egui::Shape::convex_polygon(
            quad,
            fill,
            Stroke::new(0.8, t.stone_edge),
        ));
    }
    p.add(egui::Shape::convex_polygon(
        inner,
        Color32::from_rgb(t.stone[0] as u8, t.stone[1] as u8, t.stone[2] as u8),
        Stroke::new(0.8, t.stone_edge),
    ));
}

/// Text drawn over the 3D view with a 1.5 px contrasting outline: dark
/// around light text and light around dark text, so it reads on any backdrop.
pub fn outlined_text(
    p: &egui::Painter,
    pos: Pos2,
    align: egui::Align2,
    text: impl ToString,
    font: egui::FontId,
    color: Color32,
) -> Rect {
    let text = text.to_string();
    let light =
        0.299 * color.r() as f32 + 0.587 * color.g() as f32 + 0.114 * color.b() as f32 > 140.0;
    let outline = if light {
        Color32::from_black_alpha(190)
    } else {
        Color32::from_white_alpha(215)
    };
    for (dx, dy) in [
        (-1.5, 0.0),
        (1.5, 0.0),
        (0.0, -1.5),
        (0.0, 1.5),
        (-1.0, -1.0),
        (1.0, -1.0),
        (-1.0, 1.0),
        (1.0, 1.0),
    ] {
        p.text(
            pos + egui::vec2(dx, dy),
            align,
            &text,
            font.clone(),
            outline,
        );
    }
    p.text(pos, align, text, font, color)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(c: Color32) -> f32 {
        let f = |v: u8| {
            let v = v as f32 / 255.0;
            if v <= 0.03928 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
    }
    fn contrast(a: Color32, b: Color32) -> f32 {
        let (x, y) = (luminance(a), luminance(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn every_theme_keeps_text_and_signal_colours_readable() {
        let mut ids = std::collections::HashSet::new();
        for t in THEMES {
            assert!(ids.insert(t.id), "Duplicate theme id {}", t.id);
            // Panels may be translucent; judge against their opaque colour.
            let [r, g, b, _] = t.panel.to_srgba_unmultiplied();
            let panel = Color32::from_rgb(r, g, b);
            assert!(contrast(t.text, panel) >= 7.0, "{} text", t.name);
            assert!(contrast(t.muted, panel) >= 4.5, "{} muted", t.name);
            assert!(contrast(t.amber, panel) >= 3.0, "{} amber", t.name);
            assert!(contrast(t.accent, panel) >= 3.0, "{} accent", t.name);
            // Amber and teal must stay different hues.
            assert!(
                t.amber.r() > t.amber.b() && t.accent.g() > t.accent.r(),
                "{}",
                t.name
            );
        }
        assert_eq!(THEMES[0].id, "midnight", "The original stays first");
        assert_eq!(THEMES[DEFAULT].id, "graphite", "Graphite is the default");
        assert!(by_id("aero").is_some_and(|i| THEMES[i].glossy));
        assert_eq!(by_id("missing"), None);
    }

    #[test]
    fn selecting_a_theme_restyles_the_interface() {
        let ctx = egui::Context::default();
        let light = by_id("studio-light").unwrap();
        set(&ctx, light);
        assert_eq!(current().id, "studio-light");
        let style = ctx.style_of(egui::Theme::Dark);
        assert_eq!(style.visuals.panel_fill, THEMES[light].panel);
        assert_eq!(style.visuals.override_text_color, Some(THEMES[light].text));
        assert_eq!(style.visuals.extreme_bg_color, THEMES[light].field);
        set(&ctx, 0);
        assert_eq!(
            ctx.style_of(egui::Theme::Dark).visuals.panel_fill,
            THEMES[0].panel
        );
    }
}
