use crate::{
    camera::{Camera, OrbitGesture},
    controls::RaisedUi,
};
use eframe::egui::{self, Color32, RichText};
use gemcraft::{
    geometry::Solid,
    optical_gpu::{GpuPreview, OpticalCamera, RenderQuality},
    optics::{MATERIALS, OpticalSettings},
    parametric::{Document, Preview},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SceneKind {
    #[default]
    Committed,
    Visibility,
    PendingCut,
    TierEdit,
    Transform,
    FinishPreview,
}
#[cfg(test)]
mod scene_tests {
    use super::*;
    use gemcraft::{
        geometry::CutSpec,
        optical_gpu::{OpticalCamera, scene_bytes},
        persistence,
    };
    #[test]
    fn pending_scene_reuses_cached_geometry_and_reverts_for_noop_invalid_or_committed_cut() {
        let mut d = Document::default();
        let before = persistence::encode(&d).unwrap();
        let cut = CutSpec {
            offset: 0.8,
            ..Default::default()
        };
        let p = d.preview(cut).unwrap();
        let scene = cut_scene(&d, Some(&p), None, true);
        assert_eq!(scene.kind, SceneKind::PendingCut);
        assert!(std::ptr::eq(scene.solid, &p.solid));
        assert_eq!(persistence::encode(&d).unwrap(), before);
        assert!(!d.can_undo());
        let scene = cut_scene(&d, Some(&p), None, false);
        assert_eq!(scene.kind, SceneKind::Committed);
        let c = Camera::default();
        let (r, u, e) = c.axes();
        let camera = OpticalCamera {
            right: r,
            up: u,
            eye: e,
            extent: d.view_extent(),
            zoom: c.zoom,
        };
        let settings = OpticalSettings::default();
        let base = scene_bytes(&d.solid, camera, &settings, [128, 128]).unwrap();
        let preview_key = scene_bytes(&p.solid, camera, &settings, [128, 128]).unwrap();
        assert_ne!(base, preview_key);
        for offset in [1.6, 1.7, -1.7] {
            let draft = d.preview(CutSpec { offset, ..cut }).ok();
            let scene = cut_scene(&d, draft.as_ref(), None, true);
            assert_eq!(scene.kind, SceneKind::Committed);
            assert_eq!(
                scene_bytes(scene.solid, camera, &settings, [128, 128]).unwrap(),
                base
            );
        }
        d.commit(cut).unwrap();
        let scene = cut_scene(&d, None, None, true);
        assert_eq!(scene.kind, SceneKind::Committed);
        assert_eq!(
            scene_bytes(scene.solid, camera, &settings, [128, 128]).unwrap(),
            preview_key
        );
    }
    #[test]
    fn valid_tier_edit_uses_full_candidate_and_invalid_edit_falls_back() {
        let mut d = Document::default();
        d.commit(CutSpec {
            offset: 0.8,
            ..Default::default()
        })
        .unwrap();
        let before = persistence::encode(&d).unwrap();
        let t = &d.tiers[0];
        let spec = CutSpec {
            offset: 0.7,
            ..t.spec
        };
        let candidate = d
            .edit_candidate(t.id, spec, &[0, 24, 48, 72], vec![], true)
            .unwrap();
        assert!(candidate.is_valid());
        let scene = cut_scene(&d, None, Some(&candidate), true);
        assert_eq!(scene.kind, SceneKind::TierEdit);
        assert!(std::ptr::eq(scene.solid, &candidate.solid));
        let mut author = candidate.authoring();
        author.tiers[0].spec.offset = -100.;
        let invalid = Document::from_authoring(author).unwrap();
        assert!(!invalid.is_valid());
        assert_eq!(
            cut_scene(&d, None, Some(&invalid), true).kind,
            SceneKind::Committed
        );
        assert_eq!(persistence::encode(&d).unwrap(), before);
    }
}
impl SceneKind {
    fn caption(self) -> &'static str {
        match self {
            Self::Committed => "Committed stone",
            Self::Visibility => "Hidden tiers omitted",
            Self::PendingCut => "Pending cut",
            Self::TierEdit => "Tier edit preview",
            Self::Transform => "Transform preview",
            Self::FinishPreview => "Finish preview",
        }
    }
}
#[derive(Clone, Copy)]
pub struct Scene<'a> {
    pub doc: &'a Document,
    pub solid: &'a Solid,
    pub kind: SceneKind,
    pub valid: bool,
}
impl<'a> Scene<'a> {
    pub fn committed(doc: &'a Document) -> Self {
        Self {
            doc,
            solid: doc.display_solid(),
            kind: if !std::ptr::eq(doc.display_solid(), &doc.solid) {
                SceneKind::Visibility
            } else {
                SceneKind::Committed
            },
            valid: doc.is_valid(),
        }
    }
}
/// Share the shaded viewport's cached geometry; never regenerate or mutate a design.
pub fn cut_scene<'a>(
    doc: &'a Document,
    preview: Option<&'a Preview>,
    edit: Option<&'a Document>,
    allowed: bool,
) -> Scene<'a> {
    if allowed {
        if let Some(candidate) = edit {
            if candidate.is_valid() && candidate.display_solid() != doc.display_solid() {
                return Scene {
                    doc,
                    solid: candidate.display_solid(),
                    kind: SceneKind::TierEdit,
                    valid: true,
                };
            }
        } else if let Some(p) = preview
            && doc.is_valid()
            && p.removed_volume > 0.
            && p.display_solid() != doc.display_solid()
        {
            return Scene {
                doc,
                solid: p.display_solid(),
                kind: SceneKind::PendingCut,
                valid: true,
            };
        }
    }
    Scene::committed(doc)
}

pub struct OpticalView {
    pub expanded: bool,
    pub settings_open: bool,
    pub settings: OpticalSettings,
    pub quality: RenderQuality,
    pub gpu: Option<GpuPreview>,
    camera: Camera,
    gesture: OrbitGesture,
    pub light_guide: crate::light_gizmo::LightGizmo,
    pub dock_rect: Option<egui::Rect>,
    pub settings_dock_rect: Option<egui::Rect>,
    pub background_rect: Option<egui::Rect>,
    pub material: Option<usize>,
    /// Name of the shared stone material, from the main Material strip.
    pub material_name: String,
    pub outputs: crate::outputs_ui::Outputs,
    pub assets: crate::assets_ui::Assets,
    record_armed: bool,
    recording: bool,
    record_time: f64,
    record_source: Vec<u8>,
    error: Option<String>,
    scene_kind: SceneKind,
    scene_volume: Option<f64>,
    scene_faces: usize,
    /// Saved graphics processor choice (empty: system default) and whether
    /// the user changed it this frame, for the app to save.
    pub gpu_preference: String,
    pub gpu_preference_changed: bool,
}
impl Default for OpticalView {
    fn default() -> Self {
        Self {
            expanded: false,
            settings_open: false,
            settings: studio_settings(OpticalSettings {
                ior: 1.766,
                dispersion_bg: 0.018,
                ..Default::default()
            }),
            quality: RenderQuality::default(),
            gpu: None,
            // A cutter looking down at the stone on the bench. Zoom is relative
            // to a fit that keeps the whole stone in view (see view_camera).
            camera: Camera {
                yaw: 0.35,
                elevation: 1.0,
                ..Default::default()
            },
            gesture: OrbitGesture::default(),
            light_guide: Default::default(),
            dock_rect: None,
            settings_dock_rect: None,
            background_rect: None,
            material: Some(6),
            material_name: String::new(),
            outputs: Default::default(),
            assets: Default::default(),
            record_armed: false,
            recording: false,
            record_time: 0.,
            record_source: vec![],
            error: None,
            scene_kind: SceneKind::Committed,
            scene_volume: None,
            scene_faces: 0,
            gpu_preference: String::new(),
            gpu_preference_changed: false,
        }
    }
}
/// The gem render's default scene answers "how would this stone look on my
/// bench right now?": a broad daylight lamp above the bench beyond the stone,
/// a dim room, and the cutter's head and shoulders blocking light from their
/// side. That blocking produces the bright-and-dark face-up pattern cutters
/// judge stones by. The background is a light, neutral bench mat.
pub const BENCH_BACKGROUND: [u8; 3] = [214, 209, 200];
/// Dark display-case background for the fire preset; flashes stand out on it.
pub const FIRE_BACKGROUND: [u8; 3] = [30, 30, 34];
pub fn studio_settings(mut settings: OpticalSettings) -> OpticalSettings {
    settings.environment = Some(gemcraft::design_preview::bench_light());
    settings.light_azimuth = gemcraft::design_preview::BENCH_LAMP_AZIMUTH_DEGREES;
    settings.light_elevation = gemcraft::design_preview::BENCH_LAMP_ELEVATION_DEGREES;
    settings.light_color = [1.0; 3];
    settings.light_intensity = 2.0;
    settings.background_color_srgb = BENCH_BACKGROUND;
    settings
}
pub fn dispersion_controls(ui: &mut egui::Ui, settings: &mut OpticalSettings) {
    egui::CollapsingHeader::new("Dispersion / fire").show(ui, |ui| {
        ui.checkbox(&mut settings.dispersion_enabled, "Enable wavelength refraction");
        egui::ComboBox::from_label("Wavelengths").selected_text(format!("{}", settings.spectral_bands)).show_ui(ui, |ui| {
            for (bands, label) in [(6, "6 · Fast"), (12, "12 · Balanced"), (24, "24 · Fine")] {
                ui.selectable_value(&mut settings.spectral_bands, bands, label);
            }
        });
        ui.small("Fixed wavelength samples avoid color noise. More wavelengths take longer to render. Refractive index and dispersion are specimen approximations; color uses red, green and blue transmission bands.");
    });
}
/// Small light text with a dark outline, readable on any background color.
fn outlined_text(painter: &egui::Painter, at: egui::Pos2, align: egui::Align2, text: &str) {
    let font = egui::FontId::proportional(10.);
    for offset in [[-1., 0.], [1., 0.], [0., -1.], [0., 1.]] {
        painter.text(
            at + egui::Vec2::from(offset),
            align,
            text,
            font.clone(),
            Color32::from_black_alpha(200),
        );
    }
    painter.text(at, align, text, font, Color32::from_gray(235));
}
/// The built-in lighting presets. Every render, preview and export shares the
/// one lighting setup, so a preset chosen anywhere applies everywhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LightingPreset {
    Bench,
    Fire,
    Studio,
}
impl LightingPreset {
    pub const ALL: [Self; 3] = [Self::Bench, Self::Fire, Self::Studio];
    pub fn name(self) -> &'static str {
        match self {
            Self::Bench => "Jeweller's bench",
            Self::Fire => "Spotlights for fire",
            Self::Studio => "Broad studio source",
        }
    }
    pub fn short_name(self) -> &'static str {
        match self {
            Self::Bench => "Bench",
            Self::Fire => "Fire",
            Self::Studio => "Studio",
        }
    }
    pub fn description(self) -> &'static str {
        match self {
            Self::Bench => {
                "The default scene: the stone on a light bench mat under a broad daylight lamp, \
                 with your head and shoulders blocking light from your side. Shows the \
                 bright-and-dark face-up pattern cutters judge stones by."
            }
            Self::Fire => {
                "Hundreds of tiny, bright spotlights over a dim room and a dark display \
                 background, like a jeweller's showcase. Each spot splits into coloured \
                 flashes, so this shows fire best."
            }
            Self::Studio => {
                "One broad lamp and no bench map. Even, soft lighting for judging the cut's \
                 overall brightness. Lamp position, color and intensity stay as set."
            }
        }
    }
    /// The preset the settings currently match, judged by the light source.
    pub fn current(settings: &OpticalSettings) -> Option<Self> {
        match settings.environment.as_ref().map(|m| m.name.as_str()) {
            None => Some(Self::Studio),
            Some("Jeweller's bench") => Some(Self::Bench),
            Some("Spotlights for fire") => Some(Self::Fire),
            Some(_) => None,
        }
    }
    pub fn apply(self, settings: &mut OpticalSettings) {
        match self {
            Self::Bench => *settings = studio_settings(settings.clone()),
            Self::Fire => {
                settings.environment = Some(gemcraft::dispersion::fire_light());
                settings.light_azimuth = 0.0;
                settings.light_elevation = gemcraft::dispersion::FIRE_LAMP_ELEVATION_DEGREES;
                settings.light_color = [1.0; 3];
                settings.light_intensity = gemcraft::dispersion::FIRE_INTENSITY;
                settings.background_color_srgb = FIRE_BACKGROUND;
            }
            Self::Studio => settings.environment = None,
        }
    }
}
/// One row of preset buttons; the active preset is highlighted. Compact rows
/// use short labels (full names are in the tooltips).
pub fn lighting_presets(ui: &mut egui::Ui, settings: &mut OpticalSettings, compact: bool) {
    ui.horizontal_wrapped(|ui| {
        ui.label(if compact {
            RichText::new("Light").small()
        } else {
            RichText::new("Lighting")
        });
        let current = LightingPreset::current(settings);
        for preset in LightingPreset::ALL {
            let label = if compact {
                RichText::new(preset.short_name()).small()
            } else {
                RichText::new(preset.name())
            };
            if ui
                .raised_selectable_label(current == Some(preset), label)
                .on_hover_text(format!("{}\n\n{}", preset.name(), preset.description()))
                .clicked()
            {
                preset.apply(settings);
            }
        }
        if current.is_none() {
            let name = settings
                .environment
                .as_ref()
                .map(|m| m.name.clone())
                .unwrap_or_default();
            ui.label(RichText::new(format!("Custom: {name}")).small());
        }
    });
}
/// Copy everything but the stone material. The material comes from the main
/// Material strip; lighting, background and render options are shared too.
pub fn copy_appearance(from: &OpticalSettings, to: &mut OpticalSettings) {
    let (ior, dispersion_bg, stone_color_srgb) = (to.ior, to.dispersion_bg, to.stone_color_srgb);
    *to = from.clone();
    to.ior = ior;
    to.dispersion_bg = dispersion_bg;
    to.stone_color_srgb = stone_color_srgb;
}

#[cfg(test)]
mod dispersion_tests {
    use super::*;
    #[test]
    fn dispersion_controls_toggle_and_source_buttons_preserve_light_and_material() {
        let ctx = egui::Context::default();
        let mut settings = OpticalSettings {
            dispersion_bg: 0.044,
            ior: 2.42,
            ..Default::default()
        };
        let original = settings.clone();
        let frame = |settings: &mut OpticalSettings, events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(700., 500.),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    lighting_presets(ui, settings, false);
                    dispersion_controls(ui, settings);
                },
            );
            out.textures_delta.clear();
            out
        };
        fn text(out: &egui::FullOutput, label: &str) -> egui::Pos2 {
            out.shapes
                .iter()
                .find_map(|s| {
                    if let egui::Shape::Text(t) = &s.shape {
                        (t.galley.text() == label).then(|| t.visual_bounding_rect().center())
                    } else {
                        None
                    }
                })
                .unwrap_or_else(|| panic!("Missing {label}"))
        }
        let click = |s: &mut OpticalSettings, pos| {
            for pressed in [true, false] {
                frame(
                    s,
                    vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                );
            }
        };
        let out = frame(&mut settings, vec![]);
        click(&mut settings, text(&out, "Dispersion / fire"));
        for _ in 0..3 {
            frame(&mut settings, vec![]);
        }
        let out = frame(&mut settings, vec![]);
        click(&mut settings, text(&out, "Enable wavelength refraction"));
        assert!(!settings.dispersion_enabled);
        assert_eq!(settings.dispersion_bg, 0.044);
        let out = frame(&mut settings, vec![]);
        click(&mut settings, text(&out, "Spotlights for fire"));
        // Fire is a whole scene: spotlight ceiling, its lamp setup and a dark backdrop.
        assert_eq!(
            LightingPreset::current(&settings),
            Some(LightingPreset::Fire)
        );
        assert_eq!(
            settings.light_intensity,
            gemcraft::dispersion::FIRE_INTENSITY
        );
        assert_eq!(settings.background_color_srgb, FIRE_BACKGROUND);
        let fire = settings.clone();
        let out = frame(&mut settings, vec![]);
        click(&mut settings, text(&out, "Broad studio source"));
        assert!(settings.environment.is_none());
        // Studio changes only the source; presets never touch the material.
        assert_eq!(settings.light_intensity, fire.light_intensity);
        assert_eq!(settings.light_azimuth, fire.light_azimuth);
        assert_eq!(settings.ior, original.ior);
        assert_eq!(settings.dispersion_bg, original.dispersion_bg);
        assert_eq!(settings.stone_color_srgb, original.stone_color_srgb);
    }
}

impl OpticalView {
    pub fn dock(&mut self, ui: &mut egui::Ui, scene: Scene<'_>, height: f32) {
        self.scene_kind = scene.kind;
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("GEM RENDER").small().strong());
            if ui.raised_small_button("Expand").clicked() {
                self.expanded = true;
            }
        });
        let (rect, response) = ui.allocate_exact_size(
            egui::vec2(
                ui.available_width(),
                height.max(72.0).min((ui.available_height() - 76.).max(72.)),
            ),
            egui::Sense::click_and_drag(),
        );
        self.dock_rect = Some(rect);
        ui.painter()
            .rect_filled(rect, 4.0, Color32::from_rgb(12, 17, 24));
        if self.expanded {
            if let Some(gpu) = &self.gpu {
                gpu.cached(ui, rect);
            }
        } else {
            self.interact(ui, rect, &response, scene.solid);
            self.paint(ui, rect, scene);
        }
        // The scene caption sits on the image, leaving the footer row for lighting.
        let caption = if self.expanded {
            format!("Expanded · {}", self.scene_kind.caption())
        } else {
            self.scene_kind.caption().into()
        };
        let painter = ui.painter_at(rect);
        outlined_text(
            &painter,
            rect.left_bottom() + egui::vec2(6., -5.),
            egui::Align2::LEFT_BOTTOM,
            &caption,
        );
        if let Some(gpu) = &self.gpu {
            outlined_text(
                &painter,
                rect.right_bottom() + egui::vec2(-6., -5.),
                egui::Align2::RIGHT_BOTTOM,
                &format!(
                    "{} / {} AA",
                    gpu.displayed_samples(),
                    self.quality.target_samples
                ),
            );
        }
        self.footer(ui);
    }
    pub fn footer(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            let settings = crate::controls::settings_button(ui);
            self.settings_dock_rect = Some(settings.rect);
            if settings.clicked() {
                self.settings_open = true;
            }
            lighting_presets(ui, &mut self.settings, true);
        });
        ui.horizontal_wrapped(|ui| {
            let hint="Outputs use the committed stone. Press CUT / APPLY before exporting a pending preview.";
            if ui.raised_small_button("Save image…").on_hover_text(hint).clicked() {
                self.outputs.show_as(crate::outputs_ui::Kind::Image);
            }
            if ui.raised_small_button("Animation…").on_hover_text(hint).clicked() {
                self.outputs.show_as(crate::outputs_ui::Kind::Rotation);
            }
            if ui
                .raised_small_button(if self.record_armed {
                    "Cancel recording"
                } else {
                    "Record orbit"
                })
                .on_hover_text(hint).clicked()
            {
                self.record_armed = !self.record_armed;
                self.recording = false;
                self.outputs.recorded.clear();
            }
            if self.record_armed {
                ui.colored_label(
                    Color32::LIGHT_RED,
                    if self.recording {
                        "Recording orbit"
                    } else {
                        "Drag the gem render to record"
                    },
                );
            }
        });
    }
    fn interact(
        &mut self,
        ui: &egui::Ui,
        rect: egui::Rect,
        response: &egui::Response,
        solid: &Solid,
    ) {
        let studio = self.gpu.as_ref().is_none_or(|g| g.diagnostic.is_none());
        let camera = self.view_camera(solid);
        if self
            .light_guide
            .interact(ui, rect, camera, solid, &mut self.settings, studio)
        {
            self.gesture = OrbitGesture::default();
            return;
        }
        let now = ui.input(|i| i.time);
        let events = ui.input(|i| i.events.clone());
        let pressed=events.iter().any(|event|matches!(event,egui::Event::PointerButton{pos,button:egui::PointerButton::Primary,pressed:true,..} if rect.contains(*pos)&&ui.ctx().layer_id_at(*pos)==Some(ui.layer_id())));
        let released = ui.input(|i| {
            i.events.iter().any(|event| {
                matches!(
                    event,
                    egui::Event::PointerButton {
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        ..
                    } | egui::Event::WindowFocused(false)
                )
            })
        });
        if ui.is_enabled()
            && self.record_armed
            && (pressed || response.drag_started())
            && !self.recording
        {
            self.recording = true;
            self.record_time = now;
            self.record_source.clear();
            self.outputs.recorded = vec![self.camera];
        }
        self.gesture.update_ui(&mut self.camera, rect, ui);
        if self.recording {
            let start = self.outputs.recorded.last().copied().unwrap_or(self.camera);
            let time = self.record_time;
            let step = 1. / self.outputs.fps.clamp(1, 50) as f64;
            while now - self.record_time >= step && self.outputs.recorded.len() < 239 {
                self.record_time += step;
                let t = ((self.record_time - time) / (now - time).max(step)).clamp(0., 1.);
                let mut c = self.camera;
                c.yaw = start.yaw + (c.yaw - start.yaw) * t;
                c.elevation = start.elevation + (c.elevation - start.elevation) * t;
                self.outputs.recorded.push(c);
            }
        }
        if self.recording
            && (released || response.drag_stopped() || self.outputs.recorded.len() >= 239)
        {
            self.outputs.recorded.push(self.camera);
            self.recording = false;
            self.record_armed = false;
            self.outputs.width = 512;
            self.outputs.height = 512;
            self.outputs.show_as(crate::outputs_ui::Kind::Recorded);
        }
        if response.hovered() {
            let delta = ui.input(|i| i.smooth_scroll_delta.y);
            if delta != 0.0 {
                self.camera.zoom_by(delta);
            }
        }
        if response.double_clicked() {
            self.camera = Camera {
                yaw: 0.35,
                elevation: 0.9,
                ..Default::default()
            };
        }
    }
    pub fn expanded_view(
        &mut self,
        ui: &mut egui::Ui,
        rect: egui::Rect,
        response: &egui::Response,
        scene: Scene<'_>,
    ) {
        self.interact(ui, rect, response, scene.solid);
        self.paint(ui, rect, scene);
        ui.painter_at(rect).text(
            rect.left_top() + egui::vec2(14.0, 14.0),
            egui::Align2::LEFT_TOP,
            format!("OPTICAL · {}", scene.kind.caption().to_uppercase()),
            egui::FontId::monospace(11.0),
            Color32::LIGHT_GRAY,
        );
    }
    pub fn candidate_view(
        &mut self,
        ui: &mut egui::Ui,
        rect: egui::Rect,
        response: &egui::Response,
        doc: &Document,
    ) {
        self.interact(ui, rect, response, doc.display_solid());
        self.paint(ui, rect, Scene::committed(doc));
        ui.painter_at(rect).text(
            rect.left_top() + egui::vec2(8., 8.),
            egui::Align2::LEFT_TOP,
            "CANDIDATE · NOT APPLIED",
            egui::FontId::monospace(10.),
            Color32::LIGHT_GRAY,
        );
    }
    pub fn reset_candidate_camera(&mut self) {
        self.camera = Camera {
            yaw: 0.,
            elevation: std::f64::consts::FRAC_PI_2,
            zoom: 1.,
            extent: 1.,
        };
        self.gesture = OrbitGesture::default();
    }
    pub fn windows(&mut self, ctx: &egui::Context) {
        self.assets.window(ctx, &mut self.settings);
        if self.settings_open {
            let mut open = true;
            egui::Window::new("Render settings")
                .id(egui::Id::new("optical_settings"))
                .open(&mut open)
                .default_size([
                    360.0,
                    (ctx.content_rect().height() - 80.0).clamp(320.0, 800.0),
                ])
                .resizable(true)
                .default_pos(egui::pos2(
                    (ctx.content_rect().right() - 390.0).max(10.0),
                    ctx.content_rect().top() + 20.0,
                ))
                .constrain_to(ctx.content_rect())
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical()
                        .max_height((ui.available_height() - 55.0).max(120.0))
                        .show(ui, |ui| self.controls(ui));
                    ui.separator();
                    if ui.raised_button("Done").clicked() {
                        self.settings_open = false;
                    }
                });
            if !open {
                self.settings_open = false;
            }
        }
    }
    pub fn output_window(&mut self, ctx: &egui::Context, doc: &Document) {
        self.outputs.window(
            ctx,
            doc,
            &self.settings,
            self.camera,
            None,
            self.gpu.as_ref().map(|g| g.output_device()),
        );
    }
    fn controls(&mut self, ui: &mut egui::Ui) {
        self.light_guide_control(ui);
        lighting_presets(ui, &mut self.settings, false);
        ui.horizontal(|ui|{
            ui.label("Background color");
            self.background_rect=Some(ui.color_edit_button_srgb(&mut self.settings.background_color_srgb).on_hover_text("Backdrop behind the stone. It remains visible through the gemstone; the light footprint stays over it. Saved with lighting profiles and used in PNG/GIF exports.").rect);
            for(label,color)in [("Bench mat",BENCH_BACKGROUND),("Black",[0;3]),("Grey",[128;3])]{if ui.raised_small_button(label).clicked(){self.settings.background_color_srgb=color;}}
        });
        ui.separator();
        egui::CollapsingHeader::new("Quality and speed")
            .default_open(false)
            .show(ui, |ui| self.quality_controls(ui));
        self.gpu_controls(ui);
        ui.separator();
        self.material_summary(ui);
        ui.separator();
        ui.strong("Studio light");
        ui.add(egui::Slider::new(&mut self.settings.light_azimuth, -180.0..=180.0).text("Azimuth"));
        ui.add(
            egui::Slider::new(&mut self.settings.light_elevation, -90.0..=90.0).text("Elevation"),
        );
        ui.horizontal(|ui| {
            ui.label("Light color");
            ui.color_edit_button_rgb(&mut self.settings.light_color);
        });
        ui.add(egui::Slider::new(&mut self.settings.light_intensity, 0.0..=30.0).text("Intensity"));
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            if ui
                .raised_button("Saved lighting…")
                .on_hover_text(
                    "Save this lighting as a profile, apply a saved one, or load a PNG light map.",
                )
                .clicked()
            {
                self.assets.show(crate::assets_ui::Section::Lighting);
            }
            if ui
                .raised_button("Reset lighting")
                .on_hover_text("Back to the default Jeweller's bench scene.")
                .clicked()
            {
                LightingPreset::Bench.apply(&mut self.settings);
            }
        });
        ui.separator();
        dispersion_controls(ui, &mut self.settings);
        ui.small("Dispersion uses wavelength-dependent rays with approximate red, green and blue response/absorption bands. Birefringence, inclusions and roughness are not simulated. Appearance and quality are session-only.");
    }
    /// Read-only: the stone material is set in one place, the main Material strip.
    fn material_summary(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.label("Material");
            let [r, g, b] = self.settings.stone_color_srgb;
            let (swatch, _) = ui.allocate_exact_size(egui::vec2(14., 14.), egui::Sense::hover());
            ui.painter()
                .rect_filled(swatch, 3., Color32::from_rgb(r, g, b));
            ui.strong(if self.material_name.is_empty() {
                "Custom"
            } else {
                self.material_name.as_str()
            });
            ui.label(
                RichText::new(format!(
                    "RI {:.3} · dispersion {:.4}",
                    self.settings.ior, self.settings.dispersion_bg
                ))
                .small(),
            );
        });
        ui.small("Set on the main Material strip. Every render, tool and calculation uses that one material.");
    }
    fn quality_controls(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui.raised_button("Fast").clicked() {
                self.quality = RenderQuality::FAST;
            }
            if ui.raised_button("Balanced").clicked() {
                self.quality = RenderQuality::default();
            }
            if ui.raised_button("Fine").clicked() {
                self.quality = RenderQuality::FINE;
            }
        });
        let mut percent = self.quality.resolution_scale * 100.0;
        ui.add(
            egui::Slider::new(&mut percent, 25.0..=100.0)
                .text("Resolution %")
                .step_by(5.0),
        );
        self.quality.resolution_scale = percent / 100.0;
        ui.add(
            egui::Slider::new(&mut self.quality.target_samples, 1..=256)
                .logarithmic(true)
                .text("Antialiasing samples"),
        );
        ui.add(
            egui::Slider::new(&mut self.quality.samples_per_update, 1..=32)
                .text("Samples / update"),
        );
        ui.small("Each pixel ray sums reflected and transmitted light on the graphics processor. Extra samples smooth edges; the reflection limit stays fixed.");
        if let Some(gpu) = &mut self.gpu {
            ui.label(format!(
                "{} / {} antialiasing samples per pixel",
                gpu.displayed_samples(),
                self.quality.target_samples
            ));
            if let Some(size) = gpu.size() {
                ui.small(format!("Internal image: {} × {}", size[0], size[1]));
            }
            if ui.raised_button("Restart refinement").clicked() {
                gpu.restart();
            }
        }
        egui::ComboBox::from_label("Path limit")
            .selected_text(format!("{} interfaces", self.settings.max_bounces))
            .show_ui(ui, |ui| {
                for limit in [32, 64, 128, 256] {
                    ui.selectable_value(&mut self.settings.max_bounces, limit, format!("{limit}"));
                }
            });
        ui.small("Paths still trapped at the limit contribute black. Raise the limit to check convergence.");
    }
    fn gpu_controls(&mut self, ui: &mut egui::Ui) {
        let Some(gpu) = &self.gpu else {
            return;
        };
        ui.separator();
        let adapters = gpu.adapters();
        let names = gemcraft::gpu_select::names(adapters);
        let default = gemcraft::gpu_select::system_default(adapters).unwrap_or_default();
        let default_label = format!("System default ({default})");
        let current = if self.gpu_preference.is_empty() {
            default_label.clone()
        } else {
            self.gpu_preference.clone()
        };
        let before = self.gpu_preference.clone();
        egui::ComboBox::from_label("Graphics processor")
            .selected_text(current)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut self.gpu_preference, String::new(), default_label);
                for name in names {
                    let label = name.clone();
                    ui.selectable_value(&mut self.gpu_preference, name, label);
                }
            })
            .response
            .on_hover_text("The graphics processor that draws GemCraft and its gem render. System default follows Windows. A change takes effect the next time GemCraft starts.");
        if self.gpu_preference != before {
            self.gpu_preference_changed = true;
        }
        let info = gpu.adapter().get_info();
        ui.small(format!(
            "In use: {} ({:?}) · {}",
            info.name,
            info.backend,
            gpu.acceleration()
        ));
        let wanted = if self.gpu_preference.is_empty() {
            default
        } else {
            self.gpu_preference.clone()
        };
        if wanted != info.name {
            ui.colored_label(
                crate::viewport::amber(),
                format!("Restart GemCraft to switch to {wanted}."),
            );
        }
    }
    fn paint(&mut self, ui: &mut egui::Ui, rect: egui::Rect, scene: Scene<'_>) {
        let doc = scene.doc;
        self.scene_kind = scene.kind;
        self.scene_volume = Some(scene.solid.volume());
        self.scene_faces = scene.solid.faces.len();
        if self.recording {
            let source = gemcraft::persistence::encode(doc).unwrap_or_default();
            if self.record_source.is_empty() {
                self.record_source = source;
            } else if self.record_source != source {
                self.recording = false;
                self.record_armed = false;
                self.outputs.recorded.clear();
            }
        }
        self.camera.extent = doc.view_extent();
        let camera = self.view_camera(scene.solid);
        let (right, up, eye) = camera.axes();
        self.error = if !scene.valid {
            Some("Repair invalid tiers to render the complete stone.".into())
        } else if let Some(gpu) = &mut self.gpu {
            gpu.quality = self.quality;
            gpu.paint(
                ui,
                rect,
                scene.solid,
                OpticalCamera {
                    right,
                    up,
                    eye,
                    extent: camera.extent,
                    zoom: camera.zoom,
                },
                &self.settings,
            )
            .err()
        } else {
            Some("Graphics-processor optical preview unavailable.".into())
        };
        if let Some(error) = &self.error {
            let galley = ui.painter().layout(
                error.clone(),
                egui::FontId::proportional(12.0),
                Color32::LIGHT_GRAY,
                (rect.width() - 16.0).max(40.0),
            );
            ui.painter_at(rect).galley(
                rect.center() - galley.size() * 0.5,
                galley,
                Color32::LIGHT_GRAY,
            );
        }
        if self.recording {
            if ui.input(|i| ((i.time * 2.).floor() as u64).is_multiple_of(2)) {
                ui.painter_at(rect).rect_stroke(
                    rect.shrink(2.),
                    2.,
                    egui::Stroke::new(2., Color32::LIGHT_RED),
                    egui::StrokeKind::Inside,
                );
            }
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(250));
        }
        let studio = self.gpu.as_ref().is_none_or(|g| g.diagnostic.is_none());
        self.light_guide
            .paint(ui, rect, camera, scene.solid, &self.settings, studio);
    }
    /// The render camera: the user's view with its zoom scaled so the whole
    /// stone fills about 75% of the render's short side, whatever its size or
    /// stage of cutting. The fit uses the stone's farthest point from the
    /// centre, so it does not change while orbiting.
    fn view_camera(&self, solid: &Solid) -> Camera {
        let reach = solid
            .faces
            .iter()
            .flat_map(|face| face.vertices.iter())
            .map(|v| v.length())
            .fold(0.0, f64::max)
            / self.camera.extent.max(1e-9);
        let fit = if reach > 1e-6 {
            (1.35 / reach).clamp(0.6, 2.5)
        } else {
            1.0
        };
        Camera {
            zoom: self.camera.zoom * fit,
            ..self.camera
        }
    }
    pub fn light_guide_control(&mut self, ui: &mut egui::Ui) {
        ui.checkbox(&mut self.light_guide.visible,"Light guide").on_hover_text("Show the light source only when it lies in the background. Rotate the view to reveal it; parts hidden by the gemstone do not intercept camera drags. The guide is excluded from image/animation exports.");
    }
    pub fn diagnostics(&self) -> serde_json::Value {
        serde_json::json!({"light_guide":self.light_guide.diagnostics(),"scene_kind":format!("{:?}",self.scene_kind),"scene_volume":self.scene_volume,"scene_faces":self.scene_faces,"expanded":self.expanded,"settings_open":self.settings_open,"error":self.error,"ior":self.settings.ior,"dispersion_bg":self.settings.dispersion_bg,"dispersion_enabled":self.settings.dispersion_enabled,"spectral_bands":self.settings.spectral_bands,"background_color_srgb":self.settings.background_color_srgb,"stone_color_srgb":self.settings.stone_color_srgb,"material":self.material.filter(|&i|MATERIALS.get(i).is_some_and(|m|m.ri==self.settings.ior)).map(|i|MATERIALS[i].name),"absorption_per_mm":self.settings.absorption_per_mm(),"light_azimuth":self.settings.light_azimuth,"light_elevation":self.settings.light_elevation,"light_color_linear_rgb":self.settings.light_color,"light_intensity":self.settings.light_intensity,"studio_light_radius_degrees":gemcraft::optics::STUDIO_LIGHT_RADIUS_DEGREES,"display_multiplier":1.0,"max_bounces":self.settings.max_bounces,"resolution_scale":self.quality.resolution_scale,"target_samples":self.quality.target_samples,"samples_per_update":self.quality.samples_per_update,"samples":self.gpu.as_ref().map(|g|g.samples),"displayed_samples":self.gpu.as_ref().map(|g|g.displayed_samples()),"refresh_pending":self.gpu.as_ref().map(|g|g.refresh_pending),"held_frames":self.gpu.as_ref().map(|g|g.held_frames),"presentations":self.gpu.as_ref().map(|g|g.presentations),"integrator":"weighted_convex_dielectric","internal_size":self.gpu.as_ref().and_then(|g|g.size()),"resets":self.gpu.as_ref().map(|g|g.resets),"dock_rect":self.dock_rect.map(|r|[r.min.x,r.min.y,r.max.x,r.max.y]),"camera":self.camera,"last_completion_latency_ms":self.gpu.as_ref().map(|g|g.last_completion_ms),"performance_note":"Completion latency includes UI/poll scheduling; not isolated GPU time or native FPS."})
    }
}
