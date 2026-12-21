use super::*;
use crate::controls::RaisedUi;
use gemcraft::{
    operations::{self, Transform, TransformCandidate},
    parametric::Metadata,
    persistence,
    workspace_data::{self, Entry, Preferences},
};
use std::sync::mpsc::{self, Receiver};
type Listing = Result<(Vec<Entry>, bool), String>;
const TRANSFORMS: [&str; 7] = [
    "Uniform size",
    "Axis proportions",
    "Rotate by gear teeth",
    "Flip crown / pavilion",
    "Girdle thickness",
    "Crown / pavilion tangent ratios",
    "Rotate crown / pavilion",
];
#[derive(Default)]
pub(super) struct Workspace {
    pub preferences: Preferences,
    preference_draft: Preferences,
    preferences_open: bool,
    pub theme_open: bool,
    information_open: bool,
    title: String,
    metadata: Metadata,
    pub transforms_open: bool,
    transform_mode: usize,
    factors: [f64; 3],
    rotation: i32,
    side_rotation: [i32; 2],
    lock_girdle_symmetry: bool,
    nearest_teeth: bool,
    proportions: [f64; 2],
    proportion_text: [String; 2],
    proportion_fine: [bool; 2],
    proportion_anchors: [f64; 2],
    pub(super) proportion_fields: [Option<egui::Rect>; 2],
    proportion_sliders: [Option<egui::Rect>; 2],
    pub transform: Option<TransformCandidate>,
    source: Vec<u8>,
    acknowledge_invalid: bool,
    pub instructions: bool,
    browser_open: bool,
    folder: PathBuf,
    filter: String,
    entries: Vec<Entry>,
    truncated: bool,
    listing: Option<Receiver<Listing>>,
    selected_path: Option<PathBuf>,
    preview_job: Option<Receiver<Result<Document, String>>>,
    browser_preview: Option<Document>,
    browser_error: String,
    message: String,
}
impl Workspace {
    pub fn modal(&self) -> bool {
        self.preferences_open || self.information_open || self.transforms_open || self.browser_open
    }
}
impl GemCraft {
    pub(super) fn open_shape_tool(&mut self, mode: usize) {
        self.repair.open = false;
        self.workspace.transforms_open = true;
        self.workspace.transform_mode = mode;
        self.workspace.transform = None;
        self.workspace.factors = [1.; 3];
        self.workspace.rotation = 0;
        self.workspace.side_rotation = [0; 2];
        self.workspace.lock_girdle_symmetry = true;
        self.workspace.nearest_teeth = false;
        self.workspace.message.clear();
        self.reset_proportion_inputs();
        if mode >= 4 {
            self.build_transform();
        }
    }
    fn reset_proportion_inputs(&mut self) {
        self.workspace.proportions = if self.workspace.transform_mode == 4 {
            [
                gemcraft::proportions::girdle_percent(&self.doc).unwrap_or(2.5),
                100.,
            ]
        } else {
            [100.; 2]
        };
        self.workspace.proportion_text = self.workspace.proportions.map(|p| p.to_string());
        self.workspace.proportion_fine = [false; 2];
        self.workspace.proportion_anchors = self.workspace.proportions;
    }
    pub(super) fn shape_edit_menu(&mut self, ui: &mut egui::Ui) {
        let idle = self.editing.edit_id.is_none() && self.editing.pick.is_none();
        for (label, mode) in [
            ("Resize girdle…", 4),
            ("Crown / pavilion tangent ratios…", 5),
            ("Rotate crown / pavilion…", 6),
            ("Scale / transform…", 0),
        ] {
            if ui
                .add_enabled(idle, crate::controls::RaisedButton::new(label))
                .clicked()
            {
                self.open_shape_tool(mode);
                ui.close();
            }
        }
    }
    pub(super) fn angle_string(&self, angle: f64) -> String {
        format!("{:.*}", self.workspace.preferences.angle_decimals, angle)
    }
    pub(super) fn load_workspace(&mut self) {
        self.optics.assets.set_folder(self.portable_dir.clone());
        if let Some(dir) = &self.portable_dir {
            let path = dir.join("preferences.json");
            if path.exists() {
                match Preferences::load(&path) {
                    Ok(p) => {
                        self.workspace.preferences = p;
                    }
                    Err(e) => {
                        self.status =
                            format!("Preferences could not be loaded; using session defaults: {e}")
                    }
                }
            }
            self.workspace.folder = self
                .workspace
                .preferences
                .designs_folder
                .clone()
                .unwrap_or_else(crate::paths::examples_dir);
        }
        self.optics.gpu_preference = self.workspace.preferences.render_gpu.clone();
        let mut a = self.doc.authoring();
        self.datavue.folder = self
            .workspace
            .preferences
            .datavue_folder
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        a.gear = self.workspace.preferences.default_gear;
        a.metadata.author = self.workspace.preferences.default_author.clone();
        self.doc = Document::from_authoring(a).expect("Validated preferences");
        self.spec.remap_gear(self.doc.gear).expect("Validated gear");
    }
    pub(super) fn store_clean_session(&mut self) {
        if !self.workspace.preferences.restore_clean_session || self.editing.recovery_lock.is_none()
        {
            return;
        }
        let Some(dir) = &self.portable_dir else {
            return;
        };
        // Discard means discard: only the last saved baseline may be restored.
        let Ok(baseline) = persistence::decode(&self.editing.saved) else {
            return;
        };
        let session = workspace_data::CleanSession {
            version: 2,
            design: baseline.authoring(),
            path: self.editing.path.clone(),
        };
        if let Err(e) = session.save(&dir.join("clean-session.json")) {
            self.status = format!("Clean-session snapshot could not be written: {e}");
        }
    }
    pub(super) fn restore_clean_session(&mut self) {
        if !self.workspace.preferences.restore_clean_session
            || self.editing.recovery_lock.is_none()
            || self.editing.recovery.is_some()
            || self.editing.recovery_error.is_some()
        {
            return;
        }
        let Some(path) = self
            .portable_dir
            .as_ref()
            .map(|p| p.join("clean-session.json"))
            .filter(|p| p.exists())
        else {
            return;
        };
        match workspace_data::CleanSession::load(&path)
            .and_then(|s| Ok((Document::from_authoring(s.design)?, s.path)))
        {
            Ok((doc, path)) => {
                let bytes = persistence::encode(&doc).unwrap();
                let changed = path.as_ref().is_some_and(|p| {
                    persistence::load(p)
                        .and_then(|d| persistence::encode(&d))
                        .ok()
                        .as_ref()
                        != Some(&bytes)
                });
                self.doc = doc;
                self.editing.path = if changed { None } else { path };
                self.editing.current = bytes.clone();
                self.editing.saved = if changed { vec![] } else { bytes };
                self.editing.revision = self.doc.revision;
                self.spec = CutSpec::default();
                self.spec
                    .remap_gear(self.doc.gear)
                    .expect("Validated session gear");
                self.selected = None;
                self.reset_preview();
                self.status=if changed{"Restored clean-session snapshot as an unsaved copy because its saved file changed or is missing. Use Save as."}else{"Restored the last clean-session design. Undo history starts fresh."}.into();
            }
            Err(e) => self.status = format!("Could not restore the clean session: {e}"),
        }
    }
    pub(super) fn sequence_order_controls(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.workspace.instructions, false, "Construction");
            ui.selectable_value(&mut self.workspace.instructions, true, "Instructions");
        });
        if self.workspace.instructions {
            let warnings = self.doc.instruction_warnings();
            if !warnings.is_empty() {
                ui.collapsing(format!("{} sequence warning(s)", warnings.len()), |ui| {
                    for warning in warnings {
                        ui.colored_label(amber(), warning);
                    }
                });
            }
            let mut reverse = self.doc.reverse_instructions;
            if ui.checkbox(&mut reverse,"Reverse instruction indices").on_hover_text("Changes instruction numbering only. The stone and physical authoring controls keep their orientation.").changed(){let mut a=self.doc.authoring();a.reverse_instructions=reverse;if let Ok(d)=Document::from_authoring(a){self.doc.apply_candidate(d);}}
            if self.doc.reverse_instructions {
                ui.label(
                    RichText::new("Reversed numbering · authoring controls stay clockwise")
                        .small()
                        .color(amber()),
                );
            }
        }
        let Some(id) = self
            .selected
            .and_then(|i| self.doc.tiers.get(i))
            .map(|t| t.id)
        else {
            return;
        };
        let mut order = if self.workspace.instructions {
            self.doc.instruction_order.clone()
        } else {
            self.doc.tiers.iter().map(|t| t.id).collect()
        };
        let Some(at) = order.iter().position(|x| *x == id) else {
            return;
        };
        let visible = if self.workspace.instructions {
            self.doc
                .instruction_tiers()
                .map(|(_, tier)| tier.id)
                .collect::<std::collections::BTreeSet<_>>()
        } else {
            order.iter().copied().collect()
        };
        if !visible.contains(&id) {
            return;
        }
        let previous = order[..at].iter().rposition(|id| visible.contains(id));
        let next = (at + 1..order.len()).find(|&i| visible.contains(&order[i]));
        let mut changed = false;
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    previous.is_some(),
                    crate::controls::RaisedButton::new("Move up"),
                )
                .clicked()
                && let Some(previous) = previous
            {
                order.swap(at, previous);
                changed = true;
            }
            if ui
                .add_enabled(
                    next.is_some(),
                    crate::controls::RaisedButton::new("Move down"),
                )
                .clicked()
                && let Some(next) = next
            {
                order.swap(at, next);
                changed = true;
            }
        });
        if changed {
            let result = if self.workspace.instructions {
                self.doc.reorder_instructions(order)
            } else {
                self.doc.reorder_construction(order)
            };
            match result {
                Ok(()) => {
                    self.selected = self.doc.tiers.iter().position(|t| t.id == id);
                    self.reset_preview();
                    self.status = if self.workspace.instructions {
                        "Instructions reordered; construction geometry and relationships are unchanged.".into()
                    } else {
                        format!(
                            "Construction reordered. {} invalid tier(s) retained for repair/deletion. Instruction order is unchanged.",
                            self.doc.invalid_count()
                        )
                    };
                }
                Err(e) => self.status = e,
            }
        }
    }
    pub(super) fn remember_design(&mut self, path: PathBuf) {
        self.workspace.preferences.remember(path);
        self.persist_preferences();
    }
    pub(super) fn persist_preferences(&mut self) {
        if let Some(dir) = &self.portable_dir {
            if let Err(e) = self
                .workspace
                .preferences
                .save(&dir.join("preferences.json"))
            {
                self.status =
                    format!("Preferences work for this session; portable write failed: {e}");
            }
        } else {
            self.status =
                "Preferences work for this session; the portable data folder is unwritable.".into();
        }
    }
    pub(super) fn show_design_browser(&mut self) {
        self.workspace.browser_open = true;
        self.browse_refresh();
    }
    pub(super) fn workspace_menu(&mut self, ui: &mut egui::Ui) {
        if ui.raised_button("Browse designs…").clicked() {
            ui.close();
            self.workspace.browser_open = true;
            self.browse_refresh();
        }
        if ui.raised_button("Design information…").clicked() {
            ui.close();
            self.workspace.title = self.doc.title.clone();
            self.workspace.metadata = self.doc.metadata.clone();
            self.workspace.information_open = true;
            self.workspace.message.clear();
        }
        if ui
            .add_enabled(
                self.editing.edit_id.is_none(),
                crate::controls::RaisedButton::new("Scale / transform…"),
            )
            .clicked()
        {
            ui.close();
            self.open_shape_tool(0);
        }
        if ui
            .raised_button("Interface theme…")
            .on_hover_text("Choose the colours and style of the whole interface.")
            .clicked()
        {
            ui.close();
            self.workspace.theme_open = true;
        }
        if ui.raised_button("Preferences…").clicked() {
            ui.close();
            self.workspace.preference_draft = self.workspace.preferences.clone();
            self.workspace.preferences_open = true;
            self.workspace.message.clear();
        }
        ui.separator();
    }
    pub(super) fn transform_scene(&self) -> Option<&gemcraft::geometry::Solid> {
        if self.workspace.transforms_open
            && self.workspace.source == persistence::encode(&self.doc).ok()?
        {
            self.workspace
                .transform
                .as_ref()
                .map(|c| c.document.display_solid())
        } else {
            None
        }
    }
    fn build_transform(&mut self) {
        let w = &self.workspace;
        let candidate = match w.transform_mode {
            4 => gemcraft::proportions::resize_girdle(&self.doc, w.proportions[0]),
            5 => gemcraft::proportions::tangent_ratios(
                &self.doc,
                gemcraft::optimizer::Ratios {
                    pavilion: w.proportions[0] / 100.,
                    crown: w.proportions[1] / 100.,
                },
            ),
            6 => operations::rotate_sides(
                &self.doc,
                w.side_rotation[0],
                w.side_rotation[1],
                w.lock_girdle_symmetry,
            ),
            mode => operations::transform(
                &self.doc,
                match mode {
                    0 => Transform::Uniform(w.factors[0]),
                    1 if w.nearest_teeth => Transform::AxesNearest(w.factors),
                    1 => Transform::Axes(w.factors),
                    2 => Transform::RotateTeeth(w.rotation),
                    _ => Transform::FlipCrownPavilion,
                },
            ),
        };
        self.workspace.source = persistence::encode(&self.doc).unwrap_or_default();
        self.workspace.acknowledge_invalid = false;
        match candidate {
            Ok(c) => {
                self.workspace.message = format!(
                    "{} new independent tier(s); {} invalid tier(s).",
                    c.split_tiers,
                    c.document.invalid_count()
                );
                self.workspace.transform = Some(c);
            }
            Err(e) => {
                self.workspace.transform = None;
                self.workspace.message = e;
            }
        }
    }
    fn apply_transform(&mut self) {
        if self.transform_scene().is_none() {
            self.workspace.message = "The design changed. Build a new preview.".into();
            return;
        }
        let Some(c) = self.workspace.transform.take() else {
            return;
        };
        if !c.document.is_valid() && !self.workspace.acknowledge_invalid {
            self.workspace.transform = Some(c);
            return;
        }
        if persistence::encode(&c.document).ok().as_ref() == Some(&self.workspace.source) {
            self.workspace.message = "Preview is unchanged; no history step was added.".into();
            return;
        }
        self.doc.apply_candidate(c.document);
        self.workspace.transforms_open = false;
        self.selected = None;
        self.reset_preview();
        self.status = format!(
            "Transform applied as one undo step. {} invalid tier(s) retained for repair/deletion.",
            self.doc.invalid_count()
        );
    }
    fn browse_refresh(&mut self) {
        self.workspace.browser_error.clear();
        self.workspace.entries.clear();
        self.workspace.browser_preview = None;
        self.workspace.preview_job = None;
        self.workspace.selected_path = None;
        let (tx, rx) = mpsc::channel();
        let path = self.workspace.folder.clone();
        self.workspace.listing = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(workspace_data::list_designs(&path));
        });
    }
    fn browse_select(&mut self, path: PathBuf) {
        self.workspace.selected_path = Some(path.clone());
        self.workspace.browser_preview = None;
        self.workspace.browser_error.clear();
        let (tx, rx) = mpsc::channel();
        self.workspace.preview_job = Some(rx);
        std::thread::spawn(move || {
            let result = if path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("gemcraft"))
            {
                persistence::load(&path)
            } else {
                gemcraft::imports::load(&path).map(|c| c.document)
            };
            let _ = tx.send(result);
        });
    }
    pub(super) fn workspace_diagnostics(&self) -> serde_json::Value {
        serde_json::json!({"preferences":self.workspace.preferences,"browser_open":self.workspace.browser_open,"browser_folder":self.workspace.folder,"browser_selected":self.workspace.selected_path,"browser_preview_valid":self.workspace.browser_preview.as_ref().map(|d|d.is_valid()),"transform_open":self.workspace.transforms_open,"transform_mode":self.workspace.transform_mode,"proportion_values":self.workspace.proportions,"transform_preview":self.transform_scene().is_some(),"transform_candidate":self.workspace.transform.as_ref().map(|c|serde_json::json!({"rough_mm":c.document.rough_mm,"volume":c.document.solid.volume(),"invalid":c.document.invalid_count(),"changes":c.changes})),"message":self.workspace.message})
    }
    pub(super) fn workspace_tick(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.workspace.listing {
            match rx.try_recv() {
                Ok(result) => {
                    self.workspace.listing = None;
                    match result {
                        Ok((entries, truncated)) => {
                            self.workspace.entries = entries;
                            self.workspace.truncated = truncated;
                        }
                        Err(e) => self.workspace.browser_error = e,
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.workspace.listing = None;
                    self.workspace.browser_error = "Folder scan stopped.".into();
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(50))
                }
            }
        }
        if let Some(rx) = &self.workspace.preview_job {
            match rx.try_recv() {
                Ok(result) => {
                    self.workspace.preview_job = None;
                    match result {
                        Ok(doc) => self.workspace.browser_preview = Some(doc),
                        Err(e) => self.workspace.browser_error = e,
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.workspace.preview_job = None;
                    self.workspace.browser_error = "Preview stopped.".into();
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(50))
                }
            }
        }
    }
    pub(super) fn workspace_dialogs(&mut self, ctx: &egui::Context) {
        self.information_dialog(ctx);
        self.transform_dialog(ctx);
        self.preferences_dialog(ctx);
        self.theme_dialog(ctx);
        self.browser_dialog(ctx);
    }
    fn information_dialog(&mut self, ctx: &egui::Context) {
        if !self.workspace.information_open {
            return;
        }
        let mut open = true;
        egui::Window::new("Design information")
            .open(&mut open)
            .default_width(470.)
            .vscroll(true)
            .max_height(ctx.content_rect().height() - 70.)
            .show(ctx, |ui| {
                for (label, value) in [
                    ("Title", &mut self.workspace.title),
                    ("Author", &mut self.workspace.metadata.author),
                    ("Date", &mut self.workspace.metadata.date),
                ] {
                    ui.horizontal(|ui| {
                        ui.label(label);
                        ui.add(egui::TextEdit::singleline(value).char_limit(512));
                    });
                }
                ui.horizontal(|ui| {
                    ui.label("Shape");
                    egui::ComboBox::from_id_salt("design_shape")
                        .selected_text(if self.workspace.metadata.shape.is_empty() {
                            "<not set>"
                        } else {
                            &self.workspace.metadata.shape
                        })
                        .show_ui(ui, |ui| {
                            for shape in [
                                "",
                                "Round",
                                "Oval",
                                "Triangle",
                                "Square",
                                "Rectangle",
                                "Pentagon",
                                "Hexagon",
                                "Octagon",
                                "Pear",
                                "Cushion",
                                "Heart",
                                "Marquise",
                                "Other",
                            ] {
                                ui.selectable_value(
                                    &mut self.workspace.metadata.shape,
                                    shape.into(),
                                    if shape.is_empty() { "<not set>" } else { shape },
                                );
                            }
                        });
                });
                ui.collapsing("Suitability ranges (design metadata)", |ui| {
                    ui.label(
                        "These describe the design; they do not set rendering material properties.",
                    );
                    let mut enabled = self.workspace.metadata.ri_range.is_some();
                    if ui
                        .checkbox(&mut enabled, "Refractive-index range")
                        .changed()
                    {
                        self.workspace.metadata.ri_range = enabled.then_some([1.4, 2.5]);
                    }
                    if let Some(range) = &mut self.workspace.metadata.ri_range {
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::DragValue::new(&mut range[0])
                                    .speed(0.01)
                                    .range(1.0..=10.0),
                            );
                            ui.label("to");
                            ui.add(
                                egui::DragValue::new(&mut range[1])
                                    .speed(0.01)
                                    .range(1.0..=10.0),
                            );
                        });
                    }
                    let mut enabled = self.workspace.metadata.size_range_mm.is_some();
                    if ui.checkbox(&mut enabled, "Size range (mm)").changed() {
                        self.workspace.metadata.size_range_mm = enabled.then_some([5., 15.]);
                    }
                    if let Some(range) = &mut self.workspace.metadata.size_range_mm {
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::DragValue::new(&mut range[0])
                                    .speed(0.1)
                                    .range(0.1..=1000.0),
                            );
                            ui.label("to");
                            ui.add(
                                egui::DragValue::new(&mut range[1])
                                    .speed(0.1)
                                    .range(0.1..=1000.0),
                            );
                        });
                    }
                });
                ui.label("Comments");
                ui.add(
                    egui::TextEdit::multiline(&mut self.workspace.metadata.comments)
                        .desired_width(f32::INFINITY)
                        .desired_rows(4)
                        .char_limit(65536),
                );
                ui.collapsing(
                    "Print headers and footers (stored for later PDF output)",
                    |ui| {
                        for (i, value) in self.workspace.metadata.headers.iter_mut().enumerate() {
                            ui.horizontal(|ui| {
                                ui.label(format!("Header {}", i + 1));
                                ui.add(egui::TextEdit::singleline(value).char_limit(512));
                            });
                        }
                        for (i, value) in self.workspace.metadata.footers.iter_mut().enumerate() {
                            ui.horizontal(|ui| {
                                ui.label(format!("Footer {}", i + 1));
                                ui.add(egui::TextEdit::singleline(value).char_limit(512));
                            });
                        }
                    },
                );
                ui.colored_label(amber(), &self.workspace.message);
                ui.horizontal(|ui| {
                    if ui.raised_button("Apply information").clicked() {
                        let mut a = self.doc.authoring();
                        a.title = self.workspace.title.clone();
                        a.metadata = self.workspace.metadata.clone();
                        match Document::from_authoring(a) {
                            Ok(d) => {
                                self.doc.apply_candidate(d);
                                self.workspace.information_open = false;
                                self.status = "Design information updated as one undo step.".into();
                            }
                            Err(e) => self.workspace.message = e,
                        }
                    }
                    if ui.raised_button("Cancel").clicked() {
                        self.workspace.information_open = false;
                    }
                });
            });
        if !open {
            self.workspace.information_open = false;
        }
    }
    fn transform_dialog(&mut self, ctx: &egui::Context) {
        if !self.workspace.transforms_open {
            return;
        }
        let mut open = true;
        egui::Window::new("Scale / transform · review before applying")
            .id(egui::Id::new((
                "shape_review",
                self.workspace.transform_mode >= 4,
            )))
            .open(&mut open)
            .default_width(if self.workspace.transform_mode >= 4 {
                500.
            } else {
                435.
            })
            .default_pos(egui::pos2(20., 160.))
            .max_height(ctx.content_rect().height() - 180.)
            .show(ctx, |ui| self.transform_content(ui, ctx));
        if !open {
            self.workspace.transforms_open = false;
            self.workspace.transform = None;
        }
    }
    /// Applies the saved interface theme, falling back to the default.
    pub(super) fn apply_theme_preference(&self, ctx: &egui::Context) {
        let index =
            crate::theme::by_id(&self.workspace.preferences.theme).unwrap_or(crate::theme::DEFAULT);
        if index != crate::theme::index() {
            crate::theme::set(ctx, index);
        }
    }
    fn theme_dialog(&mut self, ctx: &egui::Context) {
        if !self.workspace.theme_open {
            return;
        }
        let mut open = true;
        let mut chosen = None;
        egui::Window::new("Interface theme")
            .open(&mut open)
            .default_width(620.)
            .max_height(ctx.content_rect().height() - 80.)
            .show(ctx, |ui| {
                ui.label(
                    "Click a theme to use it. It applies at once and is saved in your preferences.",
                );
                ui.label(
                    egui::RichText::new(
                        "Amber always marks the pending cut and warnings, teal the selection, \
                         and violet the part a hovered term describes.",
                    )
                    .small()
                    .color(crate::theme::current().muted),
                );
                ui.add_space(4.);
                egui::ScrollArea::vertical().show(ui, |ui| {
                    egui::Grid::new("theme_cards")
                        .spacing(egui::vec2(12., 12.))
                        .show(ui, |ui| {
                            for (i, theme) in crate::theme::THEMES.iter().enumerate() {
                                if theme_card(ui, theme, i == crate::theme::index()).clicked() {
                                    chosen = Some(i);
                                }
                                if i % 2 == 1 {
                                    ui.end_row();
                                }
                            }
                        });
                });
            });
        if let Some(i) = chosen {
            crate::theme::set(ctx, i);
            self.workspace.preferences.theme = crate::theme::THEMES[i].id.to_string();
            self.workspace.preference_draft.theme = self.workspace.preferences.theme.clone();
            self.persist_preferences();
            self.status = format!("Interface theme: {}.", crate::theme::THEMES[i].name);
        }
        if !open {
            self.workspace.theme_open = false;
        }
    }
    fn preferences_dialog(&mut self, ctx: &egui::Context) {
        if !self.workspace.preferences_open {
            return;
        }
        let mut open = true;
        egui::Window::new("Portable preferences")
            .open(&mut open)
            .default_width(430.)
            .show(ctx, |ui| self.preferences_content(ui));
        if !open {
            self.workspace.preferences_open = false;
        }
    }
    fn preferences_content(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Angle display decimals");
            ui.add(
                egui::DragValue::new(&mut self.workspace.preference_draft.angle_decimals)
                    .range(2..=4),
            );
        });
        ui.label(
            "Display rounding does not change stored cutting angles. Angle nudges remain 0.01°.",
        );
        ui.horizontal(|ui| {
            ui.label("Default PDF layout");
            for layout in [
                gemcraft::printing::Layout::Modern,
                gemcraft::printing::Layout::Classic,
            ] {
                ui.selectable_value(
                    &mut self.workspace.preference_draft.print_layout,
                    layout,
                    layout.name(),
                );
            }
        });
        ui.horizontal(|ui| {
            ui.label("Default gear for new designs");
            authoring_gear_picker(
                ui,
                &mut self.workspace.preference_draft.default_gear,
                "default_authoring_gear",
            );
        });
        ui.label(format!(
            "Designs folder: {}",
            self.workspace
                .preference_draft
                .designs_folder
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "Packaged Examples".into())
        ));
        ui.horizontal(|ui| {
            if ui.raised_button("Choose designs folder…").clicked()
                && let Some(folder) = rfd::FileDialog::new()
                    .set_title("Choose designs folder")
                    .pick_folder()
            {
                self.workspace.preference_draft.designs_folder = Some(folder);
            }
            if ui.raised_button("Use Examples").clicked() {
                self.workspace.preference_draft.designs_folder = None;
            }
        });
        ui.horizontal(|ui| {
            ui.label("Author for new designs");
            ui.add(
                egui::TextEdit::singleline(&mut self.workspace.preference_draft.default_author)
                    .char_limit(512),
            );
        });
        ui.checkbox(
            &mut self.workspace.preference_draft.system_open,
            "Use Windows Open dialog (off opens design browser)",
        );
        ui.checkbox(
            &mut self.workspace.preference_draft.restore_clean_session,
            "Restore the last clean-session design on launch",
        );
        ui.label("Crash recovery takes priority. Discarded edits are not restored; undo history remains session-only.");
        ui.label(if crate::paths::is_portable() {
            "Preferences and recent-file paths stay in portable-data next to the app. If it is unwritable, changes last for this session."
        } else {
            "Preferences and recent-file paths are kept in your user profile. If it is unwritable, changes last for this session."
        });
        ui.colored_label(amber(), &self.workspace.message);
        ui.horizontal(|ui| {
            if ui.raised_button("Apply preferences").clicked() {
                match self.workspace.preference_draft.validate() {
                    Ok(()) => {
                        self.workspace.preferences = self.workspace.preference_draft.clone();
                        self.workspace.folder = self
                            .workspace
                            .preferences
                            .designs_folder
                            .clone()
                            .unwrap_or_else(crate::paths::examples_dir);
                        self.sync_fields();
                        self.apply_theme_preference(&ui.ctx().clone());
                        self.persist_preferences();
                        self.workspace.preferences_open = false;
                    }
                    Err(e) => self.workspace.message = e,
                }
            }
            if ui.raised_button("Restore defaults").clicked() {
                let recent = self.workspace.preference_draft.recent.clone();
                self.workspace.preference_draft = Preferences {
                    recent,
                    ..Default::default()
                };
            }
            if ui.raised_button("Cancel").clicked() {
                self.workspace.preferences_open = false;
            }
        });
    }
    fn browser_dialog(&mut self, ctx: &egui::Context) {
        if !self.workspace.browser_open {
            return;
        }
        let mut open = true;
        egui::Window::new("Design browser · GemCraft / GCS / GEM / ASC")
            .open(&mut open)
            .default_width(760.)
            .max_height(ctx.content_rect().height() - 80.)
            .show(ctx, |ui| self.browser_content(ui, ctx));
        if !open {
            self.workspace.browser_open = false;
        }
    }
    fn proportion_input(
        &mut self,
        ui: &mut egui::Ui,
        label: &str,
        index: usize,
        min: f64,
        max: f64,
    ) -> Result<bool, String> {
        let mut changed = false;
        ui.label(label);
        let response = ui.add(
            egui::TextEdit::singleline(&mut self.workspace.proportion_text[index])
                .desired_width(180.)
                .char_limit(40),
        );
        self.workspace.proportion_fields[index] = Some(response.rect);
        let parsed = self.workspace.proportion_text[index]
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|n| n.is_finite() && (*n >= min && *n <= max));
        if response.changed() {
            changed = true;
            if let Some(value) = parsed {
                self.workspace.proportions[index] = value;
                self.workspace.proportion_anchors[index] = value;
            }
        }
        if ui
            .checkbox(
                &mut self.workspace.proportion_fine[index],
                "Fine adjustment",
            )
            .on_hover_text("Narrows the slider to ±2 percentage points. Typed values retain full precision across the complete supported range.")
            .changed()
        {
            self.workspace.proportion_anchors[index] =
                self.workspace.proportions[index].clamp(min, max);
        }
        let anchor = self.workspace.proportion_anchors[index].clamp(min, max);
        let range = if self.workspace.proportion_fine[index] {
            (anchor - 2.).max(min)..=(anchor + 2.).min(max)
        } else {
            min..=max
        };
        let mut slider = self.workspace.proportions[index].clamp(*range.start(), *range.end());
        let response = ui.add(
            egui::Slider::new(&mut slider, range)
                .show_value(false)
                .step_by(if self.workspace.proportion_fine[index] {
                    0.0001
                } else {
                    0.01
                }),
        );
        self.workspace.proportion_sliders[index] = Some(response.rect);
        // Slider step rounding can mark a temporary copy changed on idle
        // frames. Never let that quantize typed input or repair invalid text.
        let interacted = response.dragged()
            || response.clicked()
            || (response.has_focus()
                && ui.input(|i| {
                    i.events
                        .iter()
                        .any(|e| matches!(e, egui::Event::Key { pressed: true, .. }))
                }));
        if response.changed() && interacted {
            self.workspace.proportions[index] = slider;
            self.workspace.proportion_text[index] = slider.to_string();
            changed = true;
            return Ok(changed);
        }
        if parsed.is_none() {
            Err(format!("Enter a finite value between {min} and {max}."))
        } else {
            Ok(changed)
        }
    }
    fn transform_content(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        egui::ScrollArea::vertical()
            .id_salt("transform_body")
            .max_height((ctx.content_rect().height() - 290.0).max(150.0))
            .show(ui, |ui| self.transform_body(ui));
        ui.horizontal(|ui| {
            let can_apply = self.transform_scene().is_some()
                && self.workspace.transform.as_ref().is_some_and(|c| {
                    (c.document.is_valid() || self.workspace.acknowledge_invalid)
                        && persistence::encode(&c.document).ok().as_ref()
                            != Some(&self.workspace.source)
                });
            if ui
                .add_enabled(
                    can_apply,
                    crate::controls::RaisedButton::new("Apply transform"),
                )
                .clicked()
            {
                self.apply_transform();
            }
            if ui.raised_button("Cancel").clicked() {
                self.workspace.transforms_open = false;
                self.workspace.transform = None;
            }
        });
    }
    fn transform_body(&mut self, ui: &mut egui::Ui) {
        ui.label("Transforms use committed tiers. Apply clears the pending cut. This is geometric editing; it does not optimize optical performance.");
        let old_mode = self.workspace.transform_mode;
        let mut changed = false;
        let mut input_error = None;
        egui::ComboBox::from_id_salt("transform_type")
            .selected_text(TRANSFORMS[self.workspace.transform_mode])
            .show_ui(ui, |ui| {
                for (i, name) in TRANSFORMS.iter().enumerate() {
                    changed |= ui
                        .selectable_value(&mut self.workspace.transform_mode, i, *name)
                        .changed();
                }
            });
        if self.workspace.transform_mode != old_mode {
            self.reset_proportion_inputs();
        }
        match self.workspace.transform_mode {
            0 => {
                ui.horizontal(|ui| {
                    ui.label("Size multiplier");
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut self.workspace.factors[0])
                                .speed(0.01)
                                .range(0.01..=100.),
                        )
                        .changed();
                });
                ui.label("Angles and tooth positions stay fixed; physical dimensions and absolute meet distances scale together.");
            }
            1 => {
                for (i, label) in ["X multiplier", "Y multiplier", "Z multiplier"]
                    .iter()
                    .enumerate()
                {
                    ui.horizontal(|ui| {
                        ui.label(*label);
                        changed |= ui
                            .add(
                                egui::DragValue::new(&mut self.workspace.factors[i])
                                    .speed(0.01)
                                    .range(0.01..=100.),
                            )
                            .changed();
                    });
                }
                changed |= ui
                    .checkbox(
                        &mut self.workspace.nearest_teeth,
                        "Preview nearest whole teeth",
                    )
                    .changed();
                ui.small("Aspect changes can split tiers when angles or depths differ. Nearest whole teeth can change meetpoint alignment. Review the proposed indices and any invalid tiers before applying.");
            }
            2 => {
                ui.horizontal(|ui| {
                    ui.label(format!("Clockwise teeth · gear {}", self.doc.gear));
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut self.workspace.rotation)
                                .range(-(self.doc.gear as i32)..=self.doc.gear as i32),
                        )
                        .changed();
                });
                ui.label("Rotates the complete stone and rough together. Every tier must land on teeth of its own gear.");
            }
            3 => {
                ui.label("Turns the entire stone over by 180° about Y, preserving handedness and geometric relationships.");
            }
            4 => {
                match self.proportion_input(ui, "Girdle thickness (% X width)", 0, 0.2, 20.) {
                    Ok(c) => changed |= c,
                    Err(e) => {
                        input_error = Some(e);
                        changed = true;
                    }
                }
                if let Ok(percent) = gemcraft::proportions::girdle_percent(&self.doc) {
                    ui.label(format!(
                        "Current girdle {:.6}% of X width; {:.6} mm",
                        percent,
                        gemcraft::proportions::width(&self.doc) * percent / 100. * MM_PER_UNIT
                    ));
                }
                ui.small("Moves crown and pavilion equally about the girdle midpoint. Outline, angles, teeth and original rough stay fixed. Live previews show changes; Apply commits once.");
            }
            6 => {
                let gear = self.doc.gear as i32;
                ui.label(format!("Clockwise shifts in whole teeth on gear {gear}"));
                for (name, value) in ["Pavilion", "Crown"]
                    .into_iter()
                    .zip(&mut self.workspace.side_rotation)
                {
                    changed |= ui
                        .add(egui::Slider::new(value, -gear / 2..=gear / 2).text(name))
                        .changed();
                }
                changed |= ui
                    .checkbox(
                        &mut self.workspace.lock_girdle_symmetry,
                        "Lock girdle symmetry",
                    )
                    .changed();
                ui.small("Locked shifts must match the girdle outline’s symmetry. Unlock to review other whole-tooth shifts and any affected meetpoints. Girdle, table and culet cut indices stay fixed.");
            }
            _ => {
                ui.columns(2, |columns| {
                    for (i, side, label) in [
                        (
                            0,
                            gemcraft::geometry::Side::Pavilion,
                            "Pavilion tangent ratio (%)",
                        ),
                        (
                            1,
                            gemcraft::geometry::Side::Crown,
                            "Crown tangent ratio (%)",
                        ),
                    ] {
                        columns[i].push_id(i, |ui| {
                            match self.proportion_input(ui, label, i, 50., 200.) {
                                Ok(c) => changed |= c,
                                Err(e) => {
                                    input_error = Some(e);
                                    changed = true;
                                }
                            }
                            let reference = self
                                .selected
                                .and_then(|s| self.doc.tiers.get(s))
                                .filter(|t| {
                                    t.spec.side == side && t.spec.angle > 0. && t.spec.angle < 90.
                                })
                                .or_else(|| {
                                    self.doc
                                        .tiers
                                        .iter()
                                        .filter(|t| {
                                            t.spec.side == side
                                                && t.spec.angle > 0.
                                                && t.spec.angle < 90.
                                        })
                                        .max_by(|a, b| a.spec.angle.total_cmp(&b.spec.angle))
                                });
                            if let Some(tier) = reference {
                                let angle = tier.spec.angle;
                                let factor = self.workspace.proportions[i] / 100.;
                                let mut target =
                                    (angle.to_radians().tan() * factor).atan().to_degrees();
                                let min = (angle.to_radians().tan() * 0.5).atan().to_degrees();
                                let max = (angle.to_radians().tan() * 2.).atan().to_degrees();
                                ui.add(
                                    egui::Label::new(format!(
                                        "Reference: {} ({angle:.2}°)",
                                        tier.name
                                    ))
                                    .truncate(),
                                )
                                .on_hover_text(&tier.name);
                                ui.horizontal(|ui| {
                                    ui.label("Angle to");
                                    if ui
                                        .add(
                                            egui::DragValue::new(&mut target)
                                                .speed(0.01)
                                                .max_decimals(2)
                                                .range(min..=max)
                                                .suffix("°"),
                                        )
                                        .changed()
                                    {
                                        let value = target.to_radians().tan()
                                            / angle.to_radians().tan()
                                            * 100.;
                                        self.workspace.proportions[i] = value;
                                        self.workspace.proportion_text[i] = value.to_string();
                                        self.workspace.proportion_anchors[i] = value;
                                        changed = true;
                                    }
                                });
                            }
                        });
                    }
                });
                ui.small("100% keeps that side unchanged. Ratios scale tan(angle); linked depths regenerate. Outline, girdle and rough stay fixed. This is direct geometry editing without an optical search.");
            }
        }
        if changed {
            self.workspace.transform = None;
            self.workspace.message.clear();
            if self.workspace.transform_mode >= 4 && input_error.is_none() {
                self.build_transform();
            }
        }
        if ui
            .add_enabled(
                input_error.is_none(),
                crate::controls::RaisedButton::new("Build preview"),
            )
            .clicked()
        {
            self.build_transform();
        }
        if let Some(e) = input_error {
            self.workspace.message = e;
        }
        ui.colored_label(amber(), &self.workspace.message);
        if matches!(self.workspace.transform_mode, 4 | 5)
            && self.workspace.transform.is_none()
            && ui
                .raised_small_button("Inspect girdle eligibility…")
                .clicked()
        {
            self.workspace.transforms_open = false;
            self.optimizer.open_from(&self.optics.settings, &self.tilt);
        }
        if let Some(c) = &self.workspace.transform {
            ui.label(format!(
                "Rough edges: {:.3} × {:.3} × {:.3} mm",
                c.document.rough_mm[0], c.document.rough_mm[1], c.document.rough_mm[2]
            ));
            egui::ScrollArea::vertical()
                .max_height(140.)
                .id_salt("transform_changes")
                .show(ui, |ui| {
                    for text in &c.changes {
                        ui.label(text);
                    }
                    for tier in &c.document.tiers {
                        if let Some(e) = &tier.error {
                            ui.colored_label(amber(), format!("{}: {e}", tier.name));
                        }
                    }
                });
            if !c.document.is_valid() {
                ui.checkbox(
                    &mut self.workspace.acknowledge_invalid,
                    "Keep these invalid tiers for explicit repair/deletion",
                );
            }
        }
    }
    fn browser_content(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        egui::ScrollArea::vertical()
            .id_salt("browser_body")
            .max_height((ctx.content_rect().height() - 220.).max(150.))
            .show(ui, |ui| self.browser_body(ui, ctx));
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    self.workspace.browser_preview.is_some(),
                    crate::controls::RaisedButton::new("Open selected design"),
                )
                .clicked()
                && let Some(path) = self.workspace.selected_path.clone()
            {
                self.workspace.browser_open = false;
                self.request_action(editing::Action::OpenPath(path), ctx);
            }
            if ui.raised_button("Close browser").clicked() {
                self.workspace.browser_open = false;
            }
        });
    }
    fn browser_body(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.label(self.workspace.folder.display().to_string());
        ui.horizontal(|ui| {
            if ui.raised_button("Parent").clicked()
                && let Some(parent) = self.workspace.folder.parent()
            {
                self.workspace.folder = parent.to_path_buf();
                self.browse_refresh();
            }
            if ui.raised_button("Designs folder").clicked() {
                self.workspace.folder = self
                    .workspace
                    .preferences
                    .designs_folder
                    .clone()
                    .unwrap_or_else(crate::paths::examples_dir);
                self.browse_refresh();
            }
            if ui.raised_button("Choose folder…").clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .set_title("Browse designs folder")
                    .pick_folder()
            {
                self.workspace.folder = path;
                self.browse_refresh();
            }
            if ui.raised_button("Refresh").clicked() {
                self.browse_refresh();
            }
        });
        ui.add(
            egui::TextEdit::singleline(&mut self.workspace.filter).hint_text("Filter file names"),
        );
        if self.workspace.listing.is_some() {
            ui.label("Scanning folder…");
        }
        let mut select = None;
        let mut folder = None;
        ui.columns(2, |columns| {
            egui::ScrollArea::vertical()
                .id_salt("design_files")
                .max_height(260.)
                .show(&mut columns[0], |ui| {
                    let filter = self.workspace.filter.to_lowercase();
                    for entry in &self.workspace.entries {
                        if !entry.name.to_lowercase().contains(&filter) {
                            continue;
                        }
                        let label = if entry.directory {
                            format!("[Folder] {}", entry.name)
                        } else {
                            entry.name.clone()
                        };
                        let response = ui.raised_selectable_label(
                            self.workspace.selected_path.as_ref() == Some(&entry.path),
                            label,
                        );
                        if response.clicked() {
                            if entry.directory {
                                folder = Some(entry.path.clone())
                            } else {
                                select = Some(entry.path.clone())
                            }
                        }
                    }
                });
            let ui = &mut columns[1];
            if let Some(doc) = &self.workspace.browser_preview {
                ui.heading(&doc.title);
                ui.label(format!(
                    "{} tiers · {} invalid · gear {}",
                    doc.tiers.len(),
                    doc.invalid_count(),
                    doc.gear
                ));
                ui.label(format!("{} · {}", doc.metadata.author, doc.metadata.date));
                let (_, rect) = ui.allocate_space(egui::vec2(ui.available_width(), 160.));
                viewport::paint(
                    ui,
                    rect,
                    viewport::ViewScene {
                        camera: Camera {
                            extent: doc.view_extent(),
                            ..Default::default()
                        },
                        solid: &doc.solid,
                        pending: None,
                        selected: None,
                        filled: true,
                        wire: true,
                        hidden: false,
                        ghost: None,
                        gear: doc.gear,
                        cut: None,
                        index_guides: None,
                        index_drag: None,
                    },
                );
                ui.label(&doc.metadata.shape);
                ui.label(doc.metadata.comments.chars().take(400).collect::<String>());
            } else {
                ui.label(if self.workspace.preview_job.is_some() {
                    "Loading design preview…"
                } else {
                    "Select a design to preview it."
                });
            }
        });
        if let Some(path) = folder {
            self.workspace.folder = path;
            self.browse_refresh();
        } else if let Some(path) = select {
            self.browse_select(path);
        }
        if self.workspace.truncated {
            ui.colored_label(amber(),"Listing limited to 2,000 matching entries / 10,000 directory entries. Choose a smaller folder to see the remainder.");
        }
        ui.colored_label(amber(), &self.workspace.browser_error);
        ui.collapsing("Recent designs", |ui| {
            let mut path = None;
            for recent in &self.workspace.preferences.recent {
                if ui.raised_button(recent.display().to_string()).clicked() {
                    path = Some(recent.clone());
                }
            }
            if let Some(path) = path {
                self.workspace.browser_open = false;
                self.request_action(editing::Action::OpenPath(path), ctx);
            }
        });
    }
}

/// A clickable theme preview card: a live mock-up, the name and a short description.
fn theme_card(ui: &mut egui::Ui, theme: &crate::theme::Theme, current: bool) -> egui::Response {
    let size = egui::vec2(280., 210.);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let response = response.on_hover_text(format!("Use the {} theme.", theme.name));
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Button, true, current, theme.name)
    });
    if ui.is_rect_visible(rect) {
        let p = ui.painter_at(rect.expand(3.));
        let preview = egui::Rect::from_min_size(rect.min, egui::vec2(size.x, 150.));
        crate::theme::paint_preview(&ui.painter_at(preview), preview, theme);
        let outline = if current {
            egui::Stroke::new(2.5, crate::theme::current().accent)
        } else if response.hovered() {
            egui::Stroke::new(1.5, ui.visuals().widgets.hovered.bg_stroke.color)
        } else {
            egui::Stroke::new(1., ui.visuals().widgets.inactive.bg_stroke.color)
        };
        p.rect_stroke(rect, 6., outline, egui::StrokeKind::Outside);
        let text = ui.visuals().text_color();
        let title = if current {
            format!("{}  ✔ In use", theme.name)
        } else {
            theme.name.to_string()
        };
        p.text(
            egui::pos2(rect.left() + 6., preview.bottom() + 8.),
            egui::Align2::LEFT_TOP,
            title,
            egui::FontId::proportional(15.),
            text,
        );
        let galley = p.layout(
            theme.description.to_string(),
            egui::FontId::proportional(12.),
            crate::theme::current().muted,
            size.x - 12.,
        );
        p.galley(
            egui::pos2(rect.left() + 6., preview.bottom() + 30.),
            galley,
            text,
        );
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    fn app() -> GemCraft {
        GemCraft::initial_state(None, None, "headless".into(), false)
    }
    fn frame(
        ctx: &egui::Context,
        app: &mut GemCraft,
        size: Vec2,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        configure_ui(ctx);
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                events,
                ..Default::default()
            },
            |ui| app.draw(ui),
        );
        output.textures_delta.clear();
        output
    }
    fn button(output: &egui::FullOutput, label: &str) -> egui::Pos2 {
        output
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t)
                    if t.galley.text() == label
                        && s.clip_rect.contains(t.pos + t.galley.size() * 0.5) =>
                {
                    Some(t.pos + t.galley.size() * 0.5)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing button {label}"))
    }
    fn click(ctx: &egui::Context, app: &mut GemCraft, size: Vec2, p: egui::Pos2) {
        frame(
            ctx,
            app,
            size,
            vec![
                egui::Event::PointerMoved(p),
                egui::Event::PointerButton {
                    pos: p,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        frame(
            ctx,
            app,
            size,
            vec![egui::Event::PointerButton {
                pos: p,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
    }
    #[test]
    fn proportion_inputs_preview_cancel_apply_and_undo_through_visible_controls() {
        use crate::optical_ui::SceneKind;
        for size in [Vec2::new(1264., 680.), Vec2::new(5120., 1440.)] {
            for mode in [4, 5] {
                let mut app = app();
                app.doc = gemcraft::optimizer::demo().working_copy();
                app.reset_preview();
                let before = persistence::encode(&app.doc).unwrap();
                let ctx = egui::Context::default();
                let out = frame(&ctx, &mut app, size, vec![]);
                click(&ctx, &mut app, size, button(&out, "Edit"));
                let out = frame(&ctx, &mut app, size, vec![]);
                click(
                    &ctx,
                    &mut app,
                    size,
                    button(
                        &out,
                        if mode == 4 {
                            "Resize girdle…"
                        } else {
                            "Crown / pavilion tangent ratios…"
                        },
                    ),
                );
                assert_eq!(app.workspace.transform_mode, mode);
                for _ in 0..3 {
                    frame(&ctx, &mut app, size, vec![]);
                }
                if mode == 5 {
                    // Identity must not add a history step, even through the handler.
                    app.apply_transform();
                    assert!(!app.doc.can_undo());
                }
                let value = if mode == 4 {
                    "3.116176877049387"
                } else {
                    "95.123456789"
                };
                let rect = app.workspace.proportion_fields[0].unwrap();
                assert!(egui::Rect::from_min_size(egui::Pos2::ZERO, size).contains_rect(rect));
                click(&ctx, &mut app, size, rect.center());
                frame(
                    &ctx,
                    &mut app,
                    size,
                    vec![
                        egui::Event::Key {
                            key: egui::Key::A,
                            physical_key: None,
                            pressed: true,
                            repeat: false,
                            modifiers: egui::Modifiers {
                                ctrl: true,
                                command: true,
                                ..Default::default()
                            },
                        },
                        egui::Event::Text(value.into()),
                    ],
                );
                for _ in 0..3 {
                    frame(&ctx, &mut app, size, vec![]);
                }
                assert_eq!(app.workspace.proportion_text[0], value);
                assert_eq!(app.workspace.proportions[0], value.parse::<f64>().unwrap());
                assert!(app.transform_scene().is_some(), "{}", app.workspace.message);
                let (optics, scene) = app.optical_scene();
                assert_eq!(scene.kind, SceneKind::Transform);
                assert!(scene.valid);
                let _ = optics;
                let expected =
                    persistence::encode(&app.workspace.transform.as_ref().unwrap().document)
                        .unwrap();
                assert_eq!(persistence::encode(&app.doc).unwrap(), before);
                assert!(!app.doc.can_undo());
                let out = frame(&ctx, &mut app, size, vec![]);
                click(&ctx, &mut app, size, button(&out, "Cancel"));
                assert!(app.transform_scene().is_none());
                assert_eq!(persistence::encode(&app.doc).unwrap(), before);
                app.open_shape_tool(mode);
                app.workspace.proportions[0] = value.parse().unwrap();
                app.workspace.proportion_text[0] = value.into();
                app.build_transform();
                let out = frame(&ctx, &mut app, size, vec![]);
                click(&ctx, &mut app, size, button(&out, "Apply transform"));
                assert_eq!(persistence::encode(&app.doc).unwrap(), expected);
                assert!(app.doc.can_undo());
                app.undo();
                assert_eq!(persistence::encode(&app.doc).unwrap(), before);
                assert!(!app.doc.can_undo());
            }
        }
    }
    #[test]
    fn fine_proportion_slider_moves_in_a_narrow_range_without_committing() {
        for (size, side) in [Vec2::new(1264., 680.), Vec2::new(5120., 1440.)]
            .into_iter()
            .flat_map(|size| [(size, 0), (size, 1)])
        {
            let mut app = app();
            app.doc = gemcraft::optimizer::demo().working_copy();
            let before = persistence::encode(&app.doc).unwrap();
            let ctx = egui::Context::default();
            app.open_shape_tool(5);
            for _ in 0..3 {
                frame(&ctx, &mut app, size, vec![]);
            }
            let out = frame(&ctx, &mut app, size, vec![]);
            let pos = out
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text() == "Fine adjustment" => {
                        Some(t.pos + t.galley.size() * 0.5)
                    }
                    _ => None,
                })
                .nth(side)
                .unwrap();
            click(&ctx, &mut app, size, pos);
            assert!(app.workspace.proportion_fine[side]);
            frame(&ctx, &mut app, size, vec![]);
            assert_eq!(app.workspace.proportions, [100.; 2]);
            let start = app.workspace.proportion_sliders[side].unwrap().center();
            frame(
                &ctx,
                &mut app,
                size,
                vec![
                    egui::Event::PointerMoved(start),
                    egui::Event::PointerButton {
                        pos: start,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
            let end = start + egui::vec2(10., 0.);
            frame(&ctx, &mut app, size, vec![egui::Event::PointerMoved(end)]);
            frame(
                &ctx,
                &mut app,
                size,
                vec![egui::Event::PointerButton {
                    pos: end,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                }],
            );
            let value = app.workspace.proportions[side];
            assert!(value > 100. && value < 101., "{value}");
            assert_eq!(app.workspace.proportions[1 - side], 100.);
            assert!(app.transform_scene().is_some());
            assert_eq!(persistence::encode(&app.doc).unwrap(), before);
            assert!(!app.doc.can_undo());
        }
    }
    #[test]
    fn tier_controls_hide_render_geometry_and_keep_preform_in_instructions() {
        let mut app = app();
        let ctx = egui::Context::default();
        let size = Vec2::new(1264., 680.);
        for offset in [0.8, 0.5] {
            app.doc
                .commit(CutSpec {
                    side: gemcraft::geometry::Side::Crown,
                    angle: 0.,
                    offset,
                    ..Default::default()
                })
                .unwrap();
        }
        app.reset_preview();
        let geometry = app.doc.solid.clone();
        app.selected = Some(1);
        for _ in 0..3 {
            frame(&ctx, &mut app, size, vec![]);
        }
        let output = frame(&ctx, &mut app, size, vec![]);
        click(&ctx, &mut app, size, button(&output, "Hide tier"));
        assert!(app.doc.tiers[1].hidden);
        assert_eq!(app.doc.solid, geometry);
        let (_, scene) = app.optical_scene();
        assert_eq!(scene.kind, crate::optical_ui::SceneKind::Visibility);
        assert!(scene.solid.volume() > geometry.volume());
        let output = frame(&ctx, &mut app, size, vec![]);
        click(&ctx, &mut app, size, button(&output, "Show tier"));
        assert_eq!(app.doc.display_solid(), &geometry);
        app.selected = Some(0);
        let output = frame(&ctx, &mut app, size, vec![]);
        click(&ctx, &mut app, size, button(&output, "Preform"));
        assert!(app.doc.tiers[0].preform);
        let output = frame(&ctx, &mut app, size, vec![]);
        click(&ctx, &mut app, size, button(&output, "Instructions"));
        assert!(app.workspace.instructions);
        assert_eq!(app.doc.instruction_tiers().count(), 2);
        assert_eq!(app.doc.solid, geometry);
    }
    #[test]
    fn rotation_menu_lock_and_review_use_the_visible_controls() {
        let ctx = egui::Context::default();
        let size = Vec2::new(1264., 680.);
        let mut app = app();
        app.doc = gemcraft::optimizer::demo().working_copy();
        let source = persistence::encode(&app.doc).unwrap();
        let output = frame(&ctx, &mut app, size, vec![]);
        click(&ctx, &mut app, size, button(&output, "Edit"));
        let output = frame(&ctx, &mut app, size, vec![]);
        click(
            &ctx,
            &mut app,
            size,
            button(&output, "Rotate crown / pavilion…"),
        );
        assert!(app.workspace.lock_girdle_symmetry);
        app.workspace.side_rotation = [6, 0];
        app.build_transform();
        assert!(app.transform_scene().is_none());
        assert!(app.workspace.message.contains("multiples of 12"));
        for _ in 0..3 {
            frame(&ctx, &mut app, size, vec![]);
        }
        let output = frame(&ctx, &mut app, size, vec![]);
        click(
            &ctx,
            &mut app,
            size,
            button(&output, "Lock girdle symmetry"),
        );
        assert!(app.transform_scene().is_some());
        assert_eq!(
            app.optical_scene().1.kind,
            crate::optical_ui::SceneKind::Transform
        );
        assert_eq!(persistence::encode(&app.doc).unwrap(), source);
        assert!(!app.doc.can_undo());
        let output = frame(&ctx, &mut app, size, vec![]);
        click(&ctx, &mut app, size, button(&output, "Apply transform"));
        assert_eq!(app.doc.tiers[1].facets[0].tooth, 6);
        app.undo();
        assert_eq!(persistence::encode(&app.doc).unwrap(), source);
        assert!(!app.doc.can_undo());
    }
    #[test]
    fn nearest_tooth_control_requires_a_new_review_after_toggling() {
        let ctx = egui::Context::default();
        let size = Vec2::new(1264., 680.);
        let mut app = app();
        app.doc
            .commit(CutSpec {
                index: 5,
                offset: 0.8,
                ..Default::default()
            })
            .unwrap();
        let source = persistence::encode(&app.doc).unwrap();
        app.open_shape_tool(1);
        app.workspace.factors = [1.3, 1., 1.];
        for _ in 0..3 {
            frame(&ctx, &mut app, size, vec![]);
        }
        let output = frame(&ctx, &mut app, size, vec![]);
        click(&ctx, &mut app, size, button(&output, "Build preview"));
        assert!(app.workspace.message.contains("between teeth"));
        let output = frame(&ctx, &mut app, size, vec![]);
        click(
            &ctx,
            &mut app,
            size,
            button(&output, "Preview nearest whole teeth"),
        );
        let output = frame(&ctx, &mut app, size, vec![]);
        click(&ctx, &mut app, size, button(&output, "Build preview"));
        assert!(app.transform_scene().is_some());
        let output = frame(&ctx, &mut app, size, vec![]);
        click(
            &ctx,
            &mut app,
            size,
            button(&output, "Preview nearest whole teeth"),
        );
        assert!(app.transform_scene().is_none());
        assert_eq!(persistence::encode(&app.doc).unwrap(), source);
    }
    #[test]
    fn invalid_proportion_text_clears_preview_and_material_changes_invalidate_drafts() {
        let mut app = app();
        app.doc = gemcraft::optimizer::demo().working_copy();
        let ctx = egui::Context::default();
        let size = Vec2::new(1264., 680.);
        app.open_shape_tool(5);
        app.workspace.proportions = [95., 105.];
        app.workspace.proportion_text = ["95".into(), "105".into()];
        app.build_transform();
        let mut material = app.doc.material().clone();
        material.ior = 1.8;
        app.doc.set_material(material, true).unwrap();
        let before = persistence::encode(&app.doc).unwrap();
        app.apply_transform();
        assert_eq!(persistence::encode(&app.doc).unwrap(), before);
        assert!(app.workspace.message.contains("changed"));
        app.open_shape_tool(4);
        app.workspace.proportion_text[0] = "NaN".into();
        for _ in 0..3 {
            frame(&ctx, &mut app, size, vec![]);
        }
        assert!(app.transform_scene().is_none());
        assert!(app.workspace.message.contains("finite"));
        assert_eq!(persistence::encode(&app.doc).unwrap(), before);
    }
    #[test]
    fn transform_preview_apply_and_undo_work_through_the_visible_button() {
        for size in [Vec2::new(1264., 680.), Vec2::new(5120., 1440.)] {
            let mut app = app();
            let ctx = egui::Context::default();
            app.doc = persistence::load(std::path::Path::new(
                "assets/examples/Meetpoint Demo.gemcraft",
            ))
            .unwrap();
            app.reset_preview();
            let before = persistence::encode(&app.doc).unwrap();
            let volume = app.doc.solid.volume();
            app.workspace.transforms_open = true;
            app.workspace.factors = [1.5; 3];
            app.build_transform();
            assert_eq!(persistence::encode(&app.doc).unwrap(), before);
            assert!(app.transform_scene().is_some());
            for _ in 0..3 {
                frame(&ctx, &mut app, size, vec![]);
            }
            let out = frame(&ctx, &mut app, size, vec![]);
            let p = button(&out, "Apply transform");
            assert!(p.y < size.y && p.x < size.x);
            assert!(
                egui::Rect::from_min_size(egui::Pos2::ZERO, size)
                    .contains_rect(app.depth_slider.rect.unwrap())
            );
            click(&ctx, &mut app, size, p);
            assert!(!app.workspace.transforms_open);
            assert!((app.doc.solid.volume() - volume * 1.5_f64.powi(3)).abs() < 1e-8);
            app.undo();
            assert_eq!(persistence::encode(&app.doc).unwrap(), before);
        }
    }
    #[test]
    fn stale_transform_cannot_apply_after_another_document_change() {
        let mut app = app();
        app.workspace.transforms_open = true;
        app.workspace.factors = [2.; 3];
        app.build_transform();
        app.doc.set_rough([12., 10., 10.]).unwrap();
        let before = persistence::encode(&app.doc).unwrap();
        app.apply_transform();
        assert_eq!(persistence::encode(&app.doc).unwrap(), before);
        assert!(app.workspace.message.contains("changed"));
    }
    #[test]
    fn metadata_apply_and_precision_preferences_use_the_actual_dialogs() {
        let mut app = app();
        let ctx = egui::Context::default();
        let size = Vec2::new(1264., 680.);
        app.workspace.information_open = true;
        app.workspace.title = "Test design".into();
        app.workspace.metadata.author = "Maker".into();
        for _ in 0..3 {
            frame(&ctx, &mut app, size, vec![]);
        }
        let out = frame(&ctx, &mut app, size, vec![]);
        click(&ctx, &mut app, size, button(&out, "Apply information"));
        assert_eq!(app.doc.title, "Test design");
        assert_eq!(app.doc.metadata.author, "Maker");
        app.undo();
        assert_eq!(app.doc.title, "Untitled");
        app.workspace.preferences_open = true;
        app.workspace.preference_draft = Preferences {
            angle_decimals: 4,
            default_gear: 80,
            ..Default::default()
        };
        app.spec.angle = 43.123456;
        app.sync_fields();
        for _ in 0..3 {
            frame(&ctx, &mut app, size, vec![]);
        }
        let out = frame(&ctx, &mut app, size, vec![]);
        click(&ctx, &mut app, size, button(&out, "Apply preferences"));
        assert_eq!(app.angle_text, "43.1235");
        assert_eq!(app.parse_fields().unwrap().angle, 43.123456);
        app.new_block();
        assert_eq!(app.doc.gear, 80);
        assert_eq!(app.spec.gear, 80);
        assert!(!app.dirty());
    }
    #[test]
    fn browser_preview_does_not_replace_a_dirty_document_and_open_prompts() {
        let mut app = app();
        let ctx = egui::Context::default();
        app.offset_text = "5.0000".into();
        app.commit();
        let before = persistence::encode(&app.doc).unwrap();
        app.workspace.folder = PathBuf::from("assets/examples");
        app.browse_refresh();
        for _ in 0..200 {
            app.workspace_tick(&ctx);
            if app.workspace.listing.is_none() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        let path = PathBuf::from("assets/examples/Meetpoint Demo.gemcraft");
        assert!(app.workspace.entries.iter().any(|entry| entry.path == path));
        app.browse_select(path.clone());
        for _ in 0..200 {
            app.workspace_tick(&ctx);
            if app.workspace.preview_job.is_none() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert_eq!(
            app.workspace.browser_preview.as_ref().unwrap().tiers.len(),
            3
        );
        assert_eq!(persistence::encode(&app.doc).unwrap(), before);
        app.request_action(editing::Action::OpenPath(path), &ctx);
        assert!(app.editing.pending_action.is_some());
        assert_eq!(persistence::encode(&app.doc).unwrap(), before);
    }
    #[test]
    fn library_stone_type_becomes_material_and_design_default_restores_it() {
        let size = Vec2::new(1600., 900.);
        let ctx = egui::Context::default();
        let mut app = app();
        let path = std::path::PathBuf::from("assets/examples/Manual Square.gemcraft");
        let saved = persistence::load(&path).unwrap().material();
        let cz = gemcraft::optics::MATERIALS
            .iter()
            .position(|m| m.name == "Cubic Zirconia")
            .unwrap();
        assert_ne!(saved.name, "Cubic Zirconia");
        app.request_action(editing::Action::OpenAs(path.clone(), cz), &ctx);
        assert_eq!(app.editing.path.as_deref(), Some(path.as_path()));
        let opened = app.doc.material();
        assert_eq!(opened.name, "Cubic Zirconia");
        assert_eq!((opened.ior, opened.dispersion_bg), (2.17, 0.066));
        assert_eq!(opened.color, saved.color, "The design keeps its colour");
        assert_eq!(app.editing.design_material.as_ref(), Some(&saved));
        for _ in 0..3 {
            frame(&ctx, &mut app, size, vec![]);
        }
        assert_eq!(
            app.optics.settings.ior, 2.17,
            "Main view uses the Stone type"
        );
        // Another material from the list overrides it ...
        app.stone = gemcraft::material::GemMaterial::preset(0, saved.color).unwrap();
        frame(&ctx, &mut app, size, vec![]);
        assert_eq!(app.doc.material().name, gemcraft::optics::MATERIALS[0].name);
        // ... and "Use design default" in the same list restores the file's material.
        let out = frame(&ctx, &mut app, size, vec![]);
        click(
            &ctx,
            &mut app,
            size,
            button(&out, gemcraft::optics::MATERIALS[0].name),
        );
        let out = frame(&ctx, &mut app, size, vec![]);
        let label = format!("Use design default ({})", saved.name);
        click(&ctx, &mut app, size, button(&out, &label));
        frame(&ctx, &mut app, size, vec![]);
        assert_eq!(app.doc.material(), saved);
        // Without a Stone type the file opens with its own material.
        let mut plain = self::app();
        plain.request_action(editing::Action::OpenPath(path), &ctx);
        assert_eq!(plain.doc.material(), saved);
    }
    #[test]
    fn clean_session_restore_uses_saved_baseline_and_preserves_external_changes() {
        let folder = std::env::temp_dir().join(format!(
            "gemcraft-clean-session-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&folder).unwrap();
        let saved_path = folder.join("saved.gemcraft");
        let mut first = GemCraft::initial_state(Some(folder.clone()), None, "test".into(), false);
        first.doc = persistence::load(std::path::Path::new(
            "assets/examples/Meetpoint Demo.gemcraft",
        ))
        .unwrap();
        persistence::save(&saved_path, &first.doc).unwrap();
        let baseline = persistence::encode(&first.doc).unwrap();
        first.editing.saved = baseline.clone();
        first.editing.path = Some(saved_path.clone());
        first.workspace.preferences.restore_clean_session = true;
        first.persist_preferences();
        first.doc.set_rough([12., 10., 10.]).unwrap();
        first.store_clean_session();
        // A second window may not restore or overwrite the owner's state.
        let secondary = GemCraft::initial_state(Some(folder.clone()), None, "test".into(), false);
        assert_eq!(secondary.doc.tiers.len(), 0);
        assert!(secondary.editing.recovery_lock.is_none());
        drop(secondary);
        drop(first);
        let restored = GemCraft::initial_state(Some(folder.clone()), None, "test".into(), false);
        assert_eq!(persistence::encode(&restored.doc).unwrap(), baseline);
        assert_eq!(restored.editing.path.as_ref(), Some(&saved_path));
        assert!(!restored.dirty());
        assert!(!restored.doc.can_undo());
        drop(restored);
        persistence::save(&saved_path, &Document::default()).unwrap();
        let changed = GemCraft::initial_state(Some(folder.clone()), None, "test".into(), false);
        assert_eq!(persistence::encode(&changed.doc).unwrap(), baseline);
        assert!(changed.dirty());
        assert!(changed.editing.path.is_none());
        drop(changed);
        fs::remove_dir_all(folder).unwrap();
    }
    #[test]
    fn browser_open_button_stays_usable_with_long_preview_details_at_baseline() {
        let mut app = app();
        let ctx = egui::Context::default();
        let size = Vec2::new(1264., 680.);
        app.workspace.browser_open = true;
        app.workspace.selected_path =
            Some(PathBuf::from("assets/examples/Meetpoint Demo.gemcraft"));
        let mut preview = persistence::load(app.workspace.selected_path.as_ref().unwrap()).unwrap();
        preview.metadata.comments = "Long preview comments. ".repeat(100);
        app.workspace.browser_preview = Some(preview);
        for _ in 0..3 {
            frame(&ctx, &mut app, size, vec![]);
        }
        let out = frame(&ctx, &mut app, size, vec![]);
        let p = button(&out, "Open selected design");
        assert!(p.y < size.y);
        click(&ctx, &mut app, size, p);
        assert!(!app.workspace.browser_open);
        assert_eq!(app.doc.title, "Meetpoint demonstration");
        assert!(!app.dirty());
    }
    #[test]
    fn browser_open_preference_defers_dirty_prompt_until_a_file_is_chosen() {
        let mut app = app();
        let ctx = egui::Context::default();
        app.offset_text = "5.0000".into();
        app.commit();
        app.file_tick(&ctx);
        let before = persistence::encode(&app.doc).unwrap();
        app.workspace.preferences.system_open = false;
        app.request_action(editing::Action::Open, &ctx);
        assert!(app.workspace.browser_open);
        assert!(app.editing.pending_action.is_none());
        app.request_action(
            editing::Action::OpenPath("tests/fixtures/interchange/off_tooth.asc".into()),
            &ctx,
        );
        assert!(app.editing.pending_action.is_some());
        assert!(!app.importing.open);
        assert_eq!(persistence::encode(&app.doc).unwrap(), before);
    }
    #[test]
    fn suitability_validation_keeps_information_draft_and_defaults_affect_new_designs_only() {
        let mut app = app();
        let ctx = egui::Context::default();
        let size = Vec2::new(1264., 680.);
        app.workspace.information_open = true;
        app.workspace.title = "Suitability test".into();
        app.workspace.metadata.ri_range = Some([2.5, 1.5]);
        for _ in 0..3 {
            frame(&ctx, &mut app, size, vec![]);
        }
        let out = frame(&ctx, &mut app, size, vec![]);
        click(&ctx, &mut app, size, button(&out, "Apply information"));
        assert!(app.workspace.information_open);
        assert_eq!(app.doc.title, "Untitled");
        assert!(app.workspace.message.contains("range"));
        app.workspace.metadata.ri_range = Some([1.5, 2.5]);
        app.workspace.metadata.size_range_mm = Some([5., 15.]);
        app.workspace.metadata.shape = "Square".into();
        let out = frame(&ctx, &mut app, size, vec![]);
        click(&ctx, &mut app, size, button(&out, "Apply information"));
        assert!(!app.workspace.information_open);
        assert_eq!(app.doc.metadata.ri_range, Some([1.5, 2.5]));
        assert_eq!(app.doc.metadata.shape, "Square");
        app.workspace.preferences.default_author = "Default maker".into();
        assert!(app.doc.metadata.author.is_empty());
        app.new_block();
        assert_eq!(app.doc.metadata.author, "Default maker");
        assert!(!app.dirty());
    }
}
