use crate::controls::RaisedUi;
use crate::terms::PartHover;
use crate::{
    camera::{Camera, OrbitGesture},
    index_gear::IndexGear,
    viewport::{self, accent, amber},
};
use eframe::egui::{self, Color32, RichText, Vec2};
use gemcraft::{
    geometry::{CutSpec, Side},
    parametric::{Document, MM_PER_UNIT, Preview},
};
use std::{fs, path::PathBuf};

/// Secondary text in the current theme.
fn muted() -> Color32 {
    crate::theme::current().muted
}
/// Side panel and toolbar fill in the current theme.
fn panel() -> Color32 {
    crate::theme::current().panel
}
pub const BUILD: &str = "1.0.3";
const MAST_PANEL_WIDTH: f32 = 264.0;
#[path = "editing.rs"]
mod editing;
#[path = "imports_ui.rs"]
mod imports_ui;
#[cfg(test)]
#[path = "offscreen_ui.rs"]
mod offscreen_ui;
#[cfg(test)]
#[path = "readme_shots.rs"]
mod readme_shots;
#[path = "symmetry_ui.rs"]
mod symmetry_ui;
#[path = "workspace.rs"]
mod workspace;

pub struct GemCraft {
    doc: Document,
    repair: symmetry_ui::RepairState,
    editing: editing::Editing,
    workspace: workspace::Workspace,
    importing: imports_ui::ImportState,
    spec: CutSpec,
    camera: Camera,
    optics: crate::optical_ui::OpticalView,
    stone: gemcraft::material::GemMaterial,
    material_snapshot: gemcraft::material::GemMaterial,
    material_undo_group: bool,
    material_revision: u64,
    material_bar: crate::material_ui::MaterialBar,
    light_path: crate::light_path_ui::LightPathView,
    tilt: crate::tilt_ui::TiltView,
    optimizer: crate::optimizer_ui::OptimizerView,
    auto_optimizer: crate::auto_optimizer_ui::AutoOptimizer,
    size_yield: crate::size_yield_ui::SizeYieldView,
    cutting_assistant: crate::cutting_assistant_ui::CuttingAssistant,
    exporting: crate::exports_ui::ExportView,
    printing: crate::printing_ui::PrintView,
    datavue: crate::datavue_ui::DataVue,
    design_library: crate::design_library_ui::LibraryView,
    agent_bridge: Option<gemcraft::agent_bridge::Bridge>,
    agent_window: bool,
    orbit_gesture: OrbitGesture,
    pointer_drag: crate::pointer_drag::PointerDrag,
    index_gear: IndexGear,
    angle_text: String,
    offset_text: String,
    index_text: String,
    symmetry_text: String,
    preview: Option<Preview>,
    preview_message: String,
    preview_key: Option<CutSpec>,
    status: String,
    selected: Option<usize>,
    filled: bool,
    wire: bool,
    hidden: bool,
    ghost: bool,
    show_cutting_plane: bool,
    show_index_guides: bool,
    depth_slider: crate::depth_slider::DepthSlider,
    focus: bool,
    gear_dialog: bool,
    gear_text: String,
    help: bool,
    help_view: crate::help_ui::Help,
    portable_dir: Option<PathBuf>,
    portable_error: Option<String>,
    gpu: String,
    diagnostics: bool,
    last_report: String,
    frame_count: u64,
}

impl GemCraft {
    fn optical_scene(
        &mut self,
    ) -> (
        &mut crate::optical_ui::OpticalView,
        crate::optical_ui::Scene<'_>,
    ) {
        if self.transform_scene().is_some() {
            let draft = &self.workspace.transform.as_ref().unwrap().document;
            return (
                &mut self.optics,
                crate::optical_ui::Scene {
                    doc: draft,
                    solid: draft.display_solid(),
                    kind: crate::optical_ui::SceneKind::Transform,
                    valid: draft.is_valid(),
                },
            );
        }
        if self.editing.frost_pick
            && let Some(draft) = &self.editing.frost_draft
        {
            return (
                &mut self.optics,
                crate::optical_ui::Scene {
                    doc: draft,
                    solid: draft.display_solid(),
                    kind: crate::optical_ui::SceneKind::FinishPreview,
                    valid: draft.is_valid(),
                },
            );
        }
        let allowed = !self.importing.open
            && !self.workspace.transforms_open
            && !self.repair.open
            && self.editing.pick.is_none()
            && !self.editing.frost_pick;
        let scene = crate::optical_ui::cut_scene(
            &self.doc,
            if self.editing.edit_id.is_none() {
                self.preview.as_ref()
            } else {
                None
            },
            self.editing
                .candidate
                .as_ref()
                .filter(|_| self.editing.edit_id.is_some()),
            allowed,
        );
        (&mut self.optics, scene)
    }
    fn index_drag_preview(&self) -> Option<crate::index_dial::IndexDrag> {
        if !self.show_index_guides || !self.show_cutting_plane {
            return None;
        }
        let motion = self.index_gear.drag_dial()?;
        let spec = self.parse_fields().ok()?;
        let indices = if let Some(id) = self.editing.edit_id {
            self.editing
                .candidate
                .as_ref()
                .and_then(|d| d.tiers.iter().find(|t| t.id == id && t.error.is_none()))
                .map(|t| t.facets.iter().map(|f| f.tooth).collect())
                .unwrap_or_default()
        } else {
            let mut directions = spec;
            directions.offset = 0.;
            directions.indices().unwrap_or_default()
        };
        Some(crate::index_dial::IndexDrag { motion, indices })
    }
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        configure_ui(&cc.egui_ctx);
        let (portable_dir, portable_error) = portable_directory();
        let gpu = cc
            .wgpu_render_state
            .as_ref()
            .map(|r| {
                format!(
                    "{} / {:?}",
                    r.adapter.get_info().name,
                    r.adapter.get_info().backend
                )
            })
            .unwrap_or_else(|| "GPU unavailable".into());
        let diagnostics = std::env::args().any(|a| a == "--diagnostics");
        let mut app = Self::initial_state(portable_dir, portable_error, gpu, diagnostics);
        app.optics.gpu = cc
            .wgpu_render_state
            .clone()
            .map(gemcraft::optical_gpu::GpuPreview::new);
        if let Some(state) = &cc.wgpu_render_state {
            app.tilt.set_gpu(state.device.clone(), state.queue.clone());
            app.design_library
                .set_gpu(state.device.clone(), state.queue.clone());
            app.optimizer.set_gpu(state.clone());
            app.auto_optimizer.set_gpu(state.clone());
        }
        // A design double-clicked in Explorer, Finder or a file manager.
        if let Some(path) = std::env::args_os()
            .skip(1)
            .map(PathBuf::from)
            .find(|p| p.is_file())
            .map(|p| std::path::absolute(&p).unwrap_or(p))
        {
            if app.editing.recovery.is_none() {
                app.open_native_path(path);
            } else {
                app.status = format!(
                    "Recover or discard the unsaved design first, then open {}.",
                    path.display()
                );
            }
        }
        app
    }
    fn initial_state(
        portable_dir: Option<PathBuf>,
        portable_error: Option<String>,
        gpu: String,
        diagnostics: bool,
    ) -> Self {
        let mut s = Self {
            doc: Document::default(),
            repair: symmetry_ui::RepairState::default(),
            editing: editing::Editing::default(),
            workspace: workspace::Workspace::default(),
            importing: imports_ui::ImportState::default(),
            spec: CutSpec::default(),
            camera: Camera::default(),
            optics: crate::optical_ui::OpticalView::default(),
            stone: Default::default(),
            material_snapshot: Default::default(),
            material_undo_group: false,
            material_revision: 0,
            material_bar: Default::default(),
            light_path: crate::light_path_ui::LightPathView::default(),
            tilt: crate::tilt_ui::TiltView::default(),
            optimizer: crate::optimizer_ui::OptimizerView::default(),
            auto_optimizer: crate::auto_optimizer_ui::AutoOptimizer::default(),
            size_yield: crate::size_yield_ui::SizeYieldView::default(),
            cutting_assistant: crate::cutting_assistant_ui::CuttingAssistant::default(),
            exporting: crate::exports_ui::ExportView::default(),
            printing: crate::printing_ui::PrintView::default(),
            datavue: crate::datavue_ui::DataVue::default(),
            design_library: crate::design_library_ui::LibraryView::default(),
            agent_bridge: None,
            agent_window: false,
            orbit_gesture: OrbitGesture::default(),
            pointer_drag: crate::pointer_drag::PointerDrag::default(),
            index_gear: IndexGear::default(),
            angle_text: String::new(),
            offset_text: String::new(),
            index_text: String::new(),
            symmetry_text: String::new(),
            preview: None,
            preview_message: String::new(),
            preview_key: None,
            status: "Ready. Set a cut angle and lower the plane offset to preview a facet.".into(),
            selected: None,
            filled: true,
            wire: true,
            hidden: false,
            ghost: false,
            show_cutting_plane: true,
            show_index_guides: true,
            depth_slider: crate::depth_slider::DepthSlider::default(),
            focus: false,
            gear_dialog: false,
            gear_text: "96".into(),
            help: false,
            help_view: crate::help_ui::Help::default(),
            portable_dir,
            portable_error,
            gpu,
            diagnostics,
            last_report: String::new(),
            frame_count: 0,
        };
        s.load_workspace();
        s.initialize_files();
        s.restore_clean_session();
        s.sync_fields();
        s.refresh_preview();
        s
    }
    fn sync_fields(&mut self) {
        self.angle_text = self.angle_string(self.spec.angle);
        self.offset_text = format!("{:.4}", self.spec.offset * MM_PER_UNIT);
        self.index_text = format_index(self.spec.index, self.spec.gear);
        self.symmetry_text = self.spec.symmetry.to_string();
    }
    fn parse_fields(&self) -> Result<CutSpec, String> {
        let mut s = self.spec;
        s.angle = self
            .angle_text
            .trim()
            .parse()
            .map_err(|_| "Enter a valid angle.".to_string())?;
        if self.angle_text == self.angle_string(self.spec.angle) {
            s.angle = self.spec.angle;
        }
        s.offset = self
            .offset_text
            .trim()
            .parse()
            .map(|mm: f64| mm / MM_PER_UNIT)
            .map_err(|_| "Enter a valid depth in millimeters.".to_string())?;
        if self.offset_text == format!("{:.4}", self.spec.offset * MM_PER_UNIT) {
            s.offset = self.spec.offset;
        }
        s.index = self
            .index_text
            .trim()
            .parse()
            .map_err(|_| "Index must be a whole tooth number.".to_string())?;
        s.symmetry = self
            .symmetry_text
            .trim()
            .parse()
            .map_err(|_| "Symmetry must be a whole number.".to_string())?;
        s.gear = self.active_gear();
        if self.editing.edit_id.is_some() {
            let mut orientation = s;
            orientation.symmetry = 1;
            self.doc.validate_spec(orientation)?;
        } else {
            self.doc.validate_spec(s)?;
        }
        Ok(s)
    }
    fn refresh_preview(&mut self) {
        match self.parse_fields() {
            Ok(s) => {
                self.spec = s;
                if self.preview_key == Some(s) {
                    return;
                }
                self.preview_key = Some(s);
                if self.editing.edit_id.is_some() {
                    self.refresh_edit(s);
                    return;
                }
                match self
                    .doc
                    .preview_meets(s, &self.editing.meets, self.editing.override_depth)
                {
                    Ok(p) => {
                        self.preview_message = format!(
                            "Ready to cut · removes {:.2}% of current volume",
                            p.removed_volume / self.doc.solid.volume() * 100.0
                        );
                        if !self.editing.meets.is_empty() && !self.editing.override_depth {
                            self.spec = p.spec;
                            self.offset_text = format!("{:.4}", p.spec.offset * MM_PER_UNIT);
                            self.preview_key = Some(p.spec);
                        }
                        self.preview = Some(p)
                    }
                    Err(e) => {
                        self.preview = None;
                        self.preview_message = e
                    }
                }
            }
            Err(e) => {
                self.preview = None;
                self.preview_key = None;
                self.editing.candidate = None;
                self.preview_message = e
            }
        }
    }
    fn invalidate(&mut self) {
        self.preview_key = None;
        self.refresh_preview();
    }
    fn reset_preview(&mut self) {
        self.clear_edit();
        self.spec.offset = self.doc.depth_limit();
        self.sync_fields();
        self.invalidate();
        self.status = "Pending cut cleared. Committed facets are unchanged.".into();
    }
    fn commit(&mut self) {
        if let Ok(s) = self.parse_fields() {
            if self.editing.edit_id.is_some() {
                self.apply_edit();
                return;
            }
            let meets = if self.editing.keep_links {
                self.editing.meets.clone()
            } else {
                vec![]
            };
            match self.doc.commit_meets(s, meets, self.editing.override_depth) {
                Ok(()) => {
                    self.status = format!(
                        "Cut {} committed as one undoable group.",
                        self.doc.tiers.len()
                    );
                    self.selected = Some(self.doc.tiers.len() - 1);
                    self.clear_edit();
                    self.spec.offset = self.doc.depth_limit();
                    self.sync_fields();
                    self.invalidate()
                }
                Err(e) => self.status = e,
            }
        }
    }
    fn apply_instruction_reorder(&mut self, request: crate::cutting_assistant_ui::Reorder) {
        if self.editing.edit_id.is_some()
            || self.editing.pick.is_some()
            || gemcraft::persistence::encode(&self.doc).ok().as_ref()
                != Some(request.source.as_ref())
        {
            self.status = "Instruction reorder is stale or an edit is active. Finish the edit and drag again.".into();
            return;
        }
        if request.order == self.doc.instruction_order {
            return;
        }
        match self.doc.reorder_instructions(request.order) {
            Ok(()) => self.status = "Cutting instructions reordered in one undo step. Construction and pending cut are unchanged.".into(),
            Err(e) => self.status = e,
        }
    }
    fn apply_optimizer(&mut self, candidate: crate::optimizer_ui::ApplyCandidate) {
        if self.editing.edit_id.is_some()
            || self.editing.pick.is_some()
            || gemcraft::optimizer::source_key(&self.doc) != candidate.source
            || !candidate.document.is_valid()
        {
            self.status = "Optimizer candidate is stale or an edit is active. Generate a fresh candidate after finishing the edit.".into();
            return;
        }
        self.doc.apply_candidate(candidate.document);
        self.selected = None;
        self.reset_preview();
        self.status = "Optimizer candidate applied in one undo step. Pending cut reset; render settings unchanged.".into();
    }
    fn review_optimizer_preparation(&mut self, r: crate::optimizer_ready_ui::ReviewRequest) {
        if self.editing.edit_id.is_some()
            || self.editing.pick.is_some()
            || self.transform_scene().is_some()
            || self.importing.open
            || gemcraft::optimizer::source_key(&self.doc) != r.source
        {
            self.status="Preparation is stale or another edit is active. Recheck the current design before reviewing it.".into();
            return;
        }
        if r.verified
            && let Err(e) = gemcraft::optimizer_readiness::compatible(&self.doc, &r.edit)
        {
            self.status = format!("Preparation no longer verifies: {e}");
            return;
        }
        let Some(i) = self.doc.tiers.iter().position(|t| t.id == r.edit.tier_id) else {
            return;
        };
        let Some(&index) = r.edit.teeth.first() else {
            return;
        };
        self.begin_edit(i);
        self.editing.rotate_ids = true;
        self.spec = r.edit.spec;
        self.spec.index = index;
        self.spec.symmetry = r.edit.teeth.len() as u32;
        self.editing.teeth = r
            .edit
            .teeth
            .iter()
            .map(|v| format_index(*v, self.doc.gear))
            .collect::<Vec<_>>()
            .join(", ");
        self.sync_fields();
        self.invalidate();
        self.refresh_preview();
        self.status = if r.verified {
            "Verified preparation loaded as a tier edit. Review both previews, then APPLY TIER EDIT or cancel. Reopen Optimize for after applying.".into()
        } else {
            "Rim-forming tier opened for editing. Follow the optimizer's measured guidance; no repair was applied.".into()
        };
    }
    fn undo(&mut self) {
        if self.doc.undo() {
            self.spec
                .remap_gear(self.doc.gear)
                .expect("Validated history gear");
            self.reset_preview();
            self.selected = None;
            self.status = "Undo restored the previous committed design.".into();
        }
    }
    fn redo(&mut self) {
        if self.doc.redo() {
            self.spec
                .remap_gear(self.doc.gear)
                .expect("Validated history gear");
            self.reset_preview();
            self.selected = None;
            self.status = "Redo restored the next committed design.".into();
        }
    }
    fn new_block(&mut self) {
        self.doc.new_block();
        let mut a = self.doc.authoring();
        a.gear = self.workspace.preferences.default_gear;
        a.metadata.author = self.workspace.preferences.default_author.clone();
        self.doc = Document::from_authoring(a).expect("Validated default gear");
        self.editing = editing::Editing::default();
        self.spec = CutSpec::default();
        self.spec
            .remap_gear(self.doc.gear)
            .expect("Validated default gear");
        self.selected = None;
        self.camera = Camera::default();
        self.sync_fields();
        self.invalidate();
        self.initialize_files();
        self.status = "New cube. No cuts have been committed.".into();
    }
    fn top(&mut self, ui: &mut egui::Ui) {
        egui::Panel::top("brand")
            .exact_size(54.0)
            .frame(
                egui::Frame::new()
                    .fill(crate::theme::current().chrome)
                    .inner_margin(egui::Margin::symmetric(18, 9)),
            )
            .show(ui, |ui| {
                crate::theme::paint_chrome(ui.painter(), ui.clip_rect());
                ui.horizontal(|ui| {
                    self.file_menu(ui);
                    ui.menu_button("Edit", |ui| self.shape_edit_menu(ui));
                    ui.menu_button("Tools", |ui| {
                        if ui.raised_button("Design Library…").clicked() {
                            self.design_library
                                .open(self.workspace.preferences.design_library_folder.as_deref());
                            ui.close();
                        }
                        if ui.raised_button("Local MCP connection…").clicked() {
                            self.agent_window = true;
                            ui.close();
                        }
                        if ui.raised_button("Cutting Assistant…").clicked() {
                            self.cutting_assistant.open_from(&self.doc);
                            ui.close();
                        }
                        if ui
                            .raised_button("Size / Yield Calculator…")
                            .on_hover_text(crate::terms::YIELD)
                            .clicked()
                        {
                            self.size_yield.open_from(&self.doc);
                            ui.close();
                        }
                        if ui.raised_button("Manual Optimizer…").clicked() {
                            self.optimizer.open_from(&self.optics.settings, &self.tilt);
                            ui.close();
                        }
                        if ui.raised_button("Optimize for…").clicked() {
                            self.auto_optimizer.open_from(&self.optics.settings);
                            ui.close();
                        }
                        if ui
                            .raised_button("Tilt Performance…")
                            .on_hover_text(crate::terms::TILT)
                            .clicked()
                        {
                            self.tilt.open = true;
                            ui.close();
                        }
                        if ui.raised_button("Light Path Viewer…").clicked() {
                            self.light_path.open = true;
                            ui.close();
                        }
                    });
                    ui.label(RichText::new("◇").size(30.0).color(accent()));
                    ui.label(RichText::new("GemCraft").strong().size(22.0));
                    ui.add_space(12.0);
                    ui.label(
                        RichText::new("FACETING WORKSPACE")
                            .size(10.0)
                            .color(muted()),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.raised_button("Help").clicked() {
                            self.help = true
                        }
                        ui.label(
                            RichText::new("Design Library · Local MCP")
                                .small()
                                .color(muted()),
                        );
                    });
                });
            });
        egui::Panel::top("toolbar")
            .exact_size(64.0)
            .frame(
                egui::Frame::new()
                    .fill(panel())
                    .inner_margin(egui::Margin::symmetric(16, 5)),
            )
            .show(ui, |ui| {
                crate::theme::paint_glass(ui.painter(), ui.clip_rect());
                ui.horizontal(|ui| {
                    if ui
                        .raised_button("New cube")
                        .on_hover_text("Start a new design (Ctrl+N)")
                        .clicked()
                    {
                        self.request_action(editing::Action::New, ui.ctx());
                    }
                    ui.separator();
                    if ui
                        .add_enabled(self.doc.can_undo(), crate::controls::RaisedButton::new("Undo"))
                        .on_hover_text("Ctrl+Z")
                        .clicked()
                    {
                        self.undo()
                    }
                    if ui
                        .add_enabled(self.doc.can_redo(), crate::controls::RaisedButton::new("Redo"))
                        .on_hover_text("Ctrl+Y")
                        .clicked()
                    {
                        self.redo()
                    }
                    ui.separator();
                    if ui.add_enabled(self.editing.edit_id.is_none(),crate::controls::RaisedButton::new(format!("Gear  {}", self.active_gear()))).on_hover_text(crate::terms::GEAR).clicked() {
                        self.gear_text = self.doc.gear.to_string();
                        self.gear_dialog = true
                    }
                    let index=self.index_text.parse::<u32>().ok().filter(|v|*v<=self.active_gear()).unwrap_or(self.spec.index);
                    let marks=self.show_index_guides.then(||gemcraft::index_marks::last_tier_guides(&self.doc,self.active_gear())).flatten();
                    if let Some(index)=self.index_gear.show(ui,index,self.active_gear(),marks.as_ref()) {
                        self.index_text=format_index(index,self.active_gear());
                    }
                    ui.label(RichText::new(if self.editing.edit_id.is_some(){"Facets"}else{"Symmetry"}).color(muted())).on_hover_text(if self.editing.edit_id.is_some(){crate::terms::FACETS}else{crate::terms::SYMMETRY});
                    let incompatible=self.editing.edit_id.is_none() && self.symmetry_text.parse::<u32>().ok().is_some_and(|s|s>0&&!self.doc.gear.is_multiple_of(s))
                        && self.angle_text.parse::<f64>().ok()!=Some(0.0);
                    let mut field=
                        egui::TextEdit::singleline(&mut self.symmetry_text)
                            .id_salt("symmetry_field")
                            .desired_width(48.0);
                    if incompatible {field=field.background_color(Color32::from_rgb(68,45,28)).text_color(amber());}
                    ui.add_enabled(self.editing.edit_id.is_none(),field).on_hover_text("Equally spaced cuts must land on whole teeth: symmetry must divide the selected gear count.");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.raised_selectable_label(self.focus, "Focus view").clicked() {
                            self.focus = !self.focus
                        }
                    });
                });
            });
    }
    fn sync_material(&mut self) {
        if self.stone != self.material_snapshot {
            if let Err(e) = self
                .doc
                .set_material(self.stone.clone(), !self.material_undo_group)
            {
                self.status = e;
                self.stone = self.doc.material();
            } else {
                self.material_undo_group = true;
            }
        } else {
            if self.material_revision != self.doc.revision {
                self.material_undo_group = false;
                self.material_bar.editing = false;
            }
            self.stone = self.doc.material();
        }
        self.material_snapshot = self.stone.clone();
        self.material_revision = self.doc.revision;
        self.stone.apply_optics(&mut self.optics.settings);
        self.optics.material = self
            .stone
            .preset_index()
            .filter(|&i| gemcraft::optics::MATERIALS[i].ri == self.stone.ior);
        self.optimizer.sync_material(&self.stone);
        self.auto_optimizer.sync_material(&self.stone);
        self.size_yield.sync_material(&self.stone);
        self.optics.assets.shared_material = self.stone.clone();
        self.optics.material_name = self.stone.name.clone();
    }
    fn material_strip(&mut self, ui: &mut egui::Ui) {
        egui::Panel::top("material_strip")
            .exact_size(42.)
            .frame(
                egui::Frame::new()
                    .fill(panel())
                    .inner_margin(egui::Margin::symmetric(16, 5)),
            )
            .show(ui, |ui| {
                crate::theme::paint_glass(ui.painter(), ui.clip_rect());
                if self.material_bar.show(
                    ui,
                    &mut self.stone,
                    self.editing.design_material.as_ref(),
                ) {
                    self.optics
                        .assets
                        .show(crate::assets_ui::Section::Materials);
                }
            });
        self.sync_material();
        if !self.material_bar.editing && !ui.input(|i| i.pointer.any_down()) {
            self.material_undo_group = false;
        }
    }
    fn sequence(&mut self, ui: &mut egui::Ui) {
        egui::Panel::left("sequence").resizable(true).default_size(224.0).size_range(190.0..=330.0).frame(egui::Frame::new().fill(panel()).inner_margin(14)).show(ui,|ui|{crate::theme::paint_glass(ui.painter(), ui.clip_rect());
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.add_space(4.0);eyebrow(ui,"CUT SEQUENCE");
            ui.horizontal(|ui|{ui.heading(&self.doc.title);ui.label(RichText::new(format!("{} cuts",self.doc.tiers.len())).small().color(muted()));});
            self.symmetry_button(ui);
            self.source_import_button(ui);
            self.sequence_order_controls(ui);
            ui.add_space(4.0);ui.separator();
            let footer_height = if self.selected.is_some() { 74.0 } else { 0.0 };
            let mut edit=None; let mut delete=None; let mut split=None;
            let mut frost=None;
            let mut details_anchor=None;
            let tiers_clip=ui.clip_rect();
            egui::ScrollArea::vertical().id_salt("tiers").max_height((ui.available_height()-footer_height).max(45.0)).auto_shrink([false,false]).show(ui,|ui|{
                if self.doc.tiers.is_empty(){
                    ui.add_space(20.0);ui.label(RichText::new("Your first cut starts here").strong());
                    ui.label(RichText::new("Choose an angle and depth on the right. Amber facets preview the material you are about to cut.").color(muted()));
                }
                let order:Vec<usize>=if self.workspace.instructions {
                    self.doc.instruction_tiers().map(|(index, _)|index).collect()
                } else {(0..self.doc.tiers.len()).collect()};
                for (position,i) in order.iter().copied().enumerate(){
                    let tier=&self.doc.tiers[i];
                    let active=self.doc.solid.faces.iter().filter(|f|f.tier==Some(i)).count();
                    let selected=self.selected==Some(i);
                    let label=format!("{:02}   {}   {}°\n       {} facets · {:.4} mm",position+1,tier.name,self.angle_string(tier.spec.angle),active,tier.spec.offset*MM_PER_UNIT);
                    let mut label=if tier.error.is_some(){format!("INVALID · {label}")}else{label};
                    if tier.preform {label=format!("Preform · {label}");}
                    let label = if tier.hidden {RichText::new(format!("Hidden · {label}")).color(muted())} else {RichText::new(label)};
                    let row=ui.add_sized([ui.available_width(),40.0],crate::controls::RaisedButton::selectable(selected,label)).on_hover_text(if selected {"Close this tier's details window."} else {"Open this tier's details in a window."});
                    popout_mark(ui.painter(),row.rect,if selected {ui.visuals().text_color()} else {muted()});
                    if row.clicked(){self.selected=if selected{None}else{Some(i)}}
                    if selected {details_anchor=Some((position,row.rect));}
                }
                if self.preview.is_some(){ui.add_space(10.0);ui.label(RichText::new("+ Pending cut").color(amber()));}
            });
            if let Some((index,tier))=self.selected.and_then(|i|self.doc.tiers.get(i).map(|t|(i,t))) {
                ui.separator();
                ui.horizontal(|ui| {
                    let source = tier.has_source_geometry();
                    if ui.raised_button(if source {"Review source"} else {"Edit tier"}).part_hover(crate::terms::TIER, &[crate::terms::Part::Tier(index)]).clicked() { edit=Some(index); }
                    ui.menu_button("Tier actions", |ui| {
                        let frost_all = !tier.facets.iter().all(|facet| facet.frosted);
                        let label = if frost_all { "Frost tier" } else { "Polish tier" };
                        if ui.add_enabled(self.editing.edit_id.is_none() && self.editing.pick.is_none() && !self.editing.frost_pick, crate::controls::RaisedButton::new(label)).on_hover_text(crate::terms::FROST).clicked() {
                            frost = Some((tier.id, frost_all));
                            ui.close();
                        }
                        if ui.raised_button("Delete tier").clicked() { delete=Some(tier.id);ui.close(); }
                        ui.add_enabled_ui(!source, |ui| {
                            ui.menu_button("Make facet independent", |ui| {
                                egui::ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                                    for facet in &tier.facets {
                                        if ui.raised_button(format!("Tooth {}",format_index(facet.tooth,tier.spec.gear))).clicked() { split=Some((tier.id,facet.id));ui.close(); }
                                    }
                                });
                            });
                        });
                    });
                });
            }
            self.tier_properties_controls(ui);
            if let (Some(index),Some((position,row)))=(self.selected,details_anchor) && !self.tier_details_window(ui.ctx(),index,position,row,tiers_clip) {self.selected=None;}
            if let Some(i)=edit {self.begin_edit(i);}
            if let Some(id)=delete {match self.doc.delete_tier(id){Err(e)=>self.status=e,Ok(reparented)=>{self.selected=None;self.reset_preview();self.status=format!("Tier deleted; {reparented} meet(s) re-parented to the preceding construction tier. {} invalid tier(s) need repair/deletion.",self.doc.invalid_count());}}}
            if let Some((id,facet))=split {match self.doc.split_facet(id,facet){Ok(_)=>{self.reset_preview();self.status="Facet made independent as one undoable edit.".into();},Err(e)=>self.status=e}}
            if let Some((id,frosted))=frost { self.apply_finish(id,None,frosted); }
        });
    }
    /// The selected tier's details, in a small window beside its row in the
    /// sequence panel. Returns false when the user closes it.
    fn tier_details_window(
        &self,
        ctx: &egui::Context,
        index: usize,
        position: usize,
        row: egui::Rect,
        panel: egui::Rect,
    ) -> bool {
        let Some(tier) = self.doc.tiers.get(index) else {
            return true;
        };
        let active = self
            .doc
            .solid
            .faces
            .iter()
            .filter(|f| f.tier == Some(index))
            .count();
        let top = row
            .top()
            .clamp(panel.top(), (panel.bottom() - 160.0).max(panel.top()));
        let mut open = true;
        egui::Window::new(format!("Tier {:02} · {}", position + 1, tier.name))
            .id(egui::Id::new("tier_details"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(260.0)
            .current_pos(egui::pos2(panel.right() + 8.0, top))
            .show(ctx, |ui| {
                ui.set_max_width(280.0);
                egui::Grid::new("tier_details_grid")
                    .num_columns(2)
                    .spacing(egui::vec2(12.0, 4.0))
                    .show(ui, |ui| {
                        ui.label(RichText::new("Side").color(muted()));
                        ui.label(match tier.spec.side {
                            Side::Crown => "Crown",
                            Side::Pavilion => "Pavilion",
                        });
                        ui.end_row();
                        ui.label(RichText::new("Cut angle").color(muted()))
                            .on_hover_text(crate::terms::CUT_ANGLE);
                        ui.label(format!("{}°", self.angle_string(tier.spec.angle)));
                        ui.end_row();
                        ui.label(RichText::new("Depth").color(muted()))
                            .on_hover_text(crate::terms::DEPTH);
                        ui.label(format!("{:.4} mm", tier.spec.offset * MM_PER_UNIT));
                        ui.end_row();
                        ui.label(RichText::new("Facets").color(muted()))
                            .on_hover_text(crate::terms::FACETS);
                        ui.label(format!("{active} visible of {}", tier.facets.len()));
                        ui.end_row();
                    });
                ui.separator();
                if tier.has_source_geometry() {
                    ui.label(
                        RichText::new("Preserved source directions · review gear before editing")
                            .color(amber()),
                    );
                } else {
                    let indices = tier
                        .facets
                        .iter()
                        .map(|f| {
                            format_index(
                                if self.workspace.instructions {
                                    self.doc.instruction_tooth(f.tooth, tier.spec.gear)
                                } else {
                                    f.tooth
                                },
                                tier.spec.gear,
                            )
                        })
                        .collect::<Vec<_>>()
                        .join(" · ");
                    ui.label(
                        RichText::new(format!("Index on gear {}", tier.spec.gear)).color(muted()),
                    )
                    .on_hover_text(crate::terms::INDEX);
                    ui.label(RichText::new(indices).color(accent()));
                }
                if !tier.instructions.is_empty() {
                    ui.separator();
                    ui.label(&tier.instructions);
                }
                let finished = tier.facets.iter().filter(|facet| facet.frosted).count();
                if finished > 0 {
                    ui.label(format!(
                        "Frosted: {finished} / {} facets",
                        tier.facets.len()
                    ))
                    .on_hover_text(crate::terms::FROST);
                }
                if let Some(e) = &tier.error {
                    ui.colored_label(amber(), e);
                }
                ui.add_space(2.0);
                ui.label(
                    RichText::new("Edit tier and Tier actions are below the cut sequence.")
                        .small()
                        .color(muted()),
                );
            });
        open
    }
    /// Toggle one facet in the pending finish pick and rebuild the preview.
    fn toggle_pending_finish(&mut self, tier: u64, facet: u64, frosted: bool) {
        let pending = &mut self.editing.frost_pending;
        if let Some(i) = pending.iter().position(|p| p.0 == tier && p.1 == facet) {
            pending.remove(i);
        } else {
            pending.push((tier, facet, frosted));
        }
        self.editing.frost_draft = (!pending.is_empty()).then(|| {
            let mut draft = self.doc.working_copy();
            // The picks come from this design, so they always apply.
            let _ = draft.set_finishes(pending);
            draft
        });
        let n = pending.len();
        self.status = if n == 0 {
            "No facets chosen. Click facets to change their finish.".into()
        } else {
            format!(
                "{n} facet{} chosen. Click more, then Apply finish or Cancel.",
                if n == 1 { "" } else { "s" }
            )
        };
    }
    fn end_frost_pick(&mut self) {
        self.editing.frost_pick = false;
        self.editing.frost_pending.clear();
        self.editing.frost_draft = None;
    }
    fn apply_pending_finishes(&mut self) {
        let pending = std::mem::take(&mut self.editing.frost_pending);
        self.end_frost_pick();
        match self.doc.set_finishes(&pending) {
            Ok(n) => {
                self.invalidate();
                let frosted = pending.iter().filter(|p| p.2).count();
                let polished = pending.len() - frosted;
                let parts: Vec<String> = [(frosted, "frosted"), (polished, "polished")]
                    .into_iter()
                    .filter(|(count, _)| *count > 0)
                    .map(|(count, word)| {
                        format!("{count} facet{} {word}", if count == 1 { "" } else { "s" })
                    })
                    .collect();
                self.status = if n == 0 {
                    "Finish unchanged.".into()
                } else {
                    format!("{}. One undo step.", parts.join(", "))
                };
            }
            Err(error) => self.status = error,
        }
    }
    fn apply_finish(&mut self, tier: u64, facet: Option<u64>, frosted: bool) {
        match self.doc.set_frosting(tier, facet, frosted) {
            Ok(()) => {
                self.invalidate();
                let target = if facet.is_some() { "Facet" } else { "Tier" };
                let finish = if frosted { "frosted" } else { "polished" };
                self.status = format!("{target} {finish}.");
            }
            Err(error) => self.status = error,
        }
    }
    fn tier_properties_controls(&mut self, ui: &mut egui::Ui) {
        let Some(tier) = self.selected.and_then(|index| self.doc.tiers.get(index)) else {
            return;
        };
        let (id, hidden, mut preform) = (tier.id, tier.hidden, tier.preform);
        ui.add_enabled_ui(self.editing.edit_id.is_none() && self.editing.pick.is_none(), |ui| {
            ui.horizontal(|ui| {
                let label = if hidden { "Show tier" } else { "Hide tier" };
                if ui.raised_button(label).on_hover_text("Changes the shaded and optical previews. Construction, measurements and exports use all committed cuts.").clicked() {
                    match self.doc.set_tier_hidden(id, !hidden) {
                        Ok(()) => {
                            self.invalidate();
                            self.status = if hidden { "Tier shown in previews." } else { "Tier hidden in previews." }.into();
                        }
                        Err(error) => self.status = error,
                    }
                }
                if ui.checkbox(&mut preform, "Preform").on_hover_text("Keep this tier in the instructions even when all its facets have been cut away.").changed() {
                    self.status = match self.doc.set_tier_preform(id, preform) {
                        Ok(()) if preform => "Preform kept in the cutting instructions.".into(),
                        Ok(()) => "Preform flag cleared.".into(),
                        Err(error) => error,
                    };
                }
            });
        });
    }
    fn cutting(&mut self, ui: &mut egui::Ui) {
        egui::Panel::right("cutting")
            .resizable(false)
            .exact_size(MAST_PANEL_WIDTH)
            .frame(
                egui::Frame::new()
                    .fill(panel())
                    .inner_margin(egui::Margin::symmetric(14, 10)),
            )
            .show(ui, |ui| {
                crate::theme::paint_glass(ui.painter(), ui.clip_rect());
                ui.spacing_mut().item_spacing.y = 3.;
                let message_height = ui
                    .painter()
                    .layout(
                        self.preview_message.clone(),
                        egui::TextStyle::Small.resolve(ui.style()),
                        muted(),
                        ui.available_width(),
                    )
                    .size()
                    .y;
                let controls_height = (ui.available_height() - message_height - 266.0).max(65.0);
                egui::ScrollArea::vertical()
                    .id_salt("cut_controls")
                    .max_height(controls_height)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        eyebrow(ui, "MAST CONTROLS");
                        self.edit_controls(ui);
                        ui.horizontal(|ui| {
                            if ui
                                .raised_selectable_label(
                                    self.spec.side == Side::Pavilion,
                                    "Pavilion",
                                )
                                .part_hover(crate::terms::PAVILION, &[crate::terms::Part::Pavilion])
                                .clicked()
                            {
                                self.spec.side = Side::Pavilion;
                            }
                            if ui
                                .raised_selectable_label(self.spec.side == Side::Crown, "Crown")
                                .part_hover(crate::terms::CROWN, &[crate::terms::Part::Crown])
                                .clicked()
                            {
                                self.spec.side = Side::Crown;
                            }
                        });
                        ui.separator();
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Cut angle").strong())
                                .on_hover_text(crate::terms::CUT_ANGLE);
                            ui.add(
                                egui::TextEdit::singleline(&mut self.angle_text)
                                    .id_salt("angle_field")
                                    .desired_width(80.0)
                                    .font(egui::TextStyle::Heading),
                            );
                            ui.label("°");
                        });
                        let mut angle = self
                            .angle_text
                            .parse::<f64>()
                            .ok()
                            .filter(|v| v.is_finite())
                            .unwrap_or(self.spec.angle);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().slider_width = 45.0;
                            ui.spacing_mut().item_spacing.x = 3.0;
                            if ui
                                .add(
                                    egui::Slider::new(&mut angle, 0.0..=90.0)
                                        .show_value(false)
                                        .step_by(0.01),
                                )
                                .changed()
                            {
                                self.angle_text = self.angle_string(angle);
                            }
                            if ui.raised_small_button("− 0.01°").clicked() {
                                self.angle_text = self.angle_string((angle - 0.01).max(0.0));
                            }
                            if ui.raised_small_button("+ 0.01°").clicked() {
                                self.angle_text = self.angle_string((angle + 0.01).min(90.0));
                            }
                            if ui.raised_small_button("45°").clicked() {
                                self.angle_text = "45.00".into()
                            }
                        });
                    });
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Depth (mm)").strong())
                        .on_hover_text(crate::terms::DEPTH);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.offset_text)
                            .id_salt("offset_field")
                            .desired_width(92.0)
                            .font(egui::TextStyle::Heading),
                    );
                    if ui.input(|i| i.modifiers.shift) {
                        ui.label(RichText::new("Fine active").small().color(accent()));
                    }
                });
                let offset = self
                    .offset_text
                    .parse::<f64>()
                    .ok()
                    .filter(|v| v.is_finite())
                    .unwrap_or(self.spec.offset * MM_PER_UNIT);
                if let Some(value) =
                    self.depth_slider
                        .show(ui, offset, self.doc.depth_limit() * MM_PER_UNIT)
                {
                    self.offset_text = format!("{value:.4}");
                }
                ui.label(
                    RichText::new("Shift+drag for fine depth. Lower values cut deeper.")
                        .small()
                        .color(muted()),
                );
                ui.separator();
                self.refresh_preview();
                let ready = if self.editing.edit_id.is_some() {
                    self.editing.candidate.is_some()
                } else {
                    self.preview.is_some()
                } && !self.symmetry_blocks_cut()
                    && self.transform_scene().is_none()
                    && !self.importing.open
                    && self.editing.pick.is_none()
                    && !self.editing.frost_pick;
                ui.label(
                    RichText::new(if self.importing.open {
                        "Import review. Open, apply or close it before cutting."
                    } else if self.transform_scene().is_some() {
                        "Transform preview. Apply or cancel it before cutting."
                    } else if self.symmetry_blocks_cut() {
                        "Symmetry-check view. Apply/close the check before cutting."
                    } else {
                        &self.preview_message
                    })
                    .small()
                    .color(if ready || self.parse_fields().is_err() {
                        amber()
                    } else {
                        muted()
                    }),
                );
                let reset_width = 82.0;
                let cut_width = ui.available_width() - reset_width - ui.spacing().item_spacing.x;
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            ready,
                            crate::controls::RaisedButton::new(
                                RichText::new(if self.editing.edit_id.is_some() {
                                    "APPLY TIER EDIT"
                                } else {
                                    "CUT"
                                })
                                .strong()
                                .size(14.0),
                            )
                            .fill(if ready {
                                Color32::from_rgb(36, 105, 95)
                            } else {
                                Color32::from_rgb(36, 43, 52)
                            })
                            .min_size(Vec2::new(cut_width, 36.0)),
                        )
                        .clicked()
                    {
                        self.commit();
                    }
                    if ui
                        .add_sized(
                            [reset_width, 36.0],
                            crate::controls::RaisedButton::new("Reset"),
                        )
                        .on_hover_text("Reset the pending cut preview")
                        .clicked()
                    {
                        self.reset_preview()
                    }
                });
                ui.separator();
                let height = ui.available_width() * 0.82;
                let (optics, scene) = self.optical_scene();
                optics.dock(ui, scene, height);
            });
    }
    fn viewport(&mut self, ui: &mut egui::Ui) {
        let optical_expanded = self.optics.expanded
            && self.import_scene_document().is_none()
            && self.transform_scene().is_none()
            && self.symmetry_scene().is_none()
            && self.editing.pick.is_none()
            && !self.editing.frost_pick;
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(crate::theme::current().stage.1)
                    .inner_margin(0),
            )
            .show(ui, |ui| {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add_space(14.0);
                    if optical_expanded {
                        ui.label(RichText::new("GEM RENDER").small().color(muted()));
                        if ui.raised_button("Return to dock").clicked(){self.optics.expanded=false;}
                    }else{
                    ui.label(RichText::new("DESIGN").small().color(muted()));
                    ui.add_space(4.0);
                    if ui.raised_small_button("Isometric").clicked() {
                        self.camera = Camera::default()
                    }
                    if ui.raised_small_button("Crown").part_hover(format!("View from above.\n\n{}", crate::terms::CROWN), &[crate::terms::Part::Crown]).clicked() {
                        self.camera.yaw = 0.0;
                        self.camera.elevation = std::f64::consts::FRAC_PI_2
                    }
                    if ui.raised_small_button("Pavilion").part_hover(format!("View from below.\n\n{}", crate::terms::PAVILION), &[crate::terms::Part::Pavilion]).clicked() {
                        self.camera.yaw = 0.0;
                        self.camera.elevation = -std::f64::consts::FRAC_PI_2
                    }
                    if ui.raised_small_button("Front").clicked() {
                        self.camera.yaw = 0.0;
                        self.camera.elevation = 0.0
                    }
                    let may_pick = self.editing.pick.is_none()
                        && self.editing.edit_id.is_none()
                        && !self.importing.open
                        && !self.workspace.transforms_open
                        && self.symmetry_scene().is_none()
                        && self.doc.display_solid().faces.iter().any(|face| face.tier.is_some());
                    if !may_pick || (!self.editing.frost_pick && !self.editing.frost_pending.is_empty()) {
                        self.end_frost_pick();
                    }
                    if self.editing.frost_pick {
                        let n = self.editing.frost_pending.len();
                        if ui.add_enabled(n > 0, crate::controls::RaisedButton::new(format!("Apply finish ({n})")).small())
                            .on_hover_text("Change every chosen facet's finish. One undo step.")
                            .clicked()
                        {
                            self.apply_pending_finishes();
                        }
                        if ui.add(crate::controls::RaisedButton::new("Cancel").small())
                            .on_hover_text("Leave every facet's finish as it was. Esc also cancels.")
                            .clicked()
                        {
                            self.end_frost_pick();
                            self.status = "Finish pick canceled.".into();
                        }
                    } else if ui.add_enabled(may_pick, crate::controls::RaisedButton::new("Frost Facets").small())
                        .on_hover_text(format!("Click facets to switch them between polished and frosted, then Apply finish. The views preview the result.\n\n{}", crate::terms::FROST))
                        .clicked()
                    {
                        self.end_frost_pick();
                        self.editing.frost_pick = true;
                        self.status = "Click facets to change their finish, then Apply finish or Cancel.".into();
                    }
                    }
                });
                if !optical_expanded || !self.optics.expanded {ui.horizontal(|ui| {
                    ui.add_space(14.0);
                    ui.checkbox(&mut self.filled, "Solid");
                    ui.checkbox(&mut self.wire, "Edges");
                    ui.checkbox(&mut self.hidden, "Hidden edges");
                    ui.checkbox(&mut self.ghost, "Before cut");
                    ui.checkbox(&mut self.show_cutting_plane, "Cutting plane");
                    ui.checkbox(&mut self.show_index_guides,"Index guides").on_hover_text("Last directional tier cuts, quarter/three-quarter and halfway marks; crosses are between real teeth. Shown on the rim and Crown/Pavilion index ring.");
                }); }
                let size = ui.available_size();
                let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
                if optical_expanded && self.optics.expanded {
                    let(optics,scene)=self.optical_scene();optics.expanded_view(ui,rect,&response,scene);
                    return;
                }
                self.orbit_gesture.update_ui(&mut self.camera,rect,ui);
                if response.hovered() {
                    let delta = ui.input(|i| i.smooth_scroll_delta.y);
                    if delta != 0.0 {
                        self.camera.zoom_by(delta)
                    }
                }
                if response.double_clicked() {
                    self.camera = Camera::default()
                }
                self.camera.extent = self
                    .import_scene_document()
                    .map(|d| d.view_extent())
                    .or_else(|| {
                        self.workspace
                            .transform
                            .as_ref()
                            .filter(|_| self.transform_scene().is_some())
                            .map(|p| p.document.view_extent())
                    })
                    .unwrap_or_else(|| self.doc.view_extent());
                let meet_hover = self.handle_pick(ui, rect, &response);
                if self.editing.frost_pick && response.clicked() && let Some(point) = response.interact_pointer_pos() {
                    let target = viewport::pick_face(self.doc.display_solid(), self.camera, rect, point)
                        .and_then(|face| self.doc.facet_for_face(face))
                        .map(|(tier, facet)| (tier.id, facet.id, !facet.frosted));
                    if let Some((tier, facet, frosted)) = target {
                        self.toggle_pending_finish(tier, facet, frosted);
                    } else {
                        self.status = "Click inside a visible cut facet to change its finish.".into();
                    }
                }
                let solid = if self.editing.frost_pick {
                    // The pending finishes, previewed; geometry is unchanged.
                    self.editing
                        .frost_draft
                        .as_ref()
                        .map(Document::display_solid)
                        .unwrap_or_else(|| self.doc.display_solid())
                } else {
                    self.preview
                        .as_ref()
                        .map(Preview::display_solid)
                        .unwrap_or_else(|| self.doc.display_solid())
                };
                let solid = if self.editing.pick.is_some() {
                    self.doc
                        .stage_solid(self.meet_pick_stage())
                        .unwrap_or(solid)
                } else {
                    solid
                };
                let checking = self.symmetry_scene().is_some();
                let solid = self.symmetry_scene().unwrap_or(solid);
                let transforming = self.transform_scene().is_some();
                let solid = self.transform_scene().unwrap_or(solid);
                let importing = self.import_scene_document().is_some();
                let solid = self
                    .import_scene_document()
                    .map(Document::display_solid)
                    .unwrap_or(solid);
                let pending = self
                    .preview
                    .as_ref()
                    .filter(|_| {
                        !transforming
                            && !importing
                            && self.editing.pick.is_none()
                            && !self.editing.frost_pick
                            && (!checking || self.symmetry_has_pending())
                    })
                    .map(|_| {
                        if self.editing.edit_id.is_some() {
                            self.selected.unwrap_or(0)
                        } else {
                            self.doc.tiers.len()
                        }
                    });
                let index_guides=if self.show_index_guides && !importing && !transforming && !checking && self.editing.pick.is_none() && !self.editing.frost_pick {gemcraft::index_marks::last_tier_guides(&self.doc,self.active_gear())}else{None};
                viewport::paint(
                    ui,
                    rect,
                    viewport::ViewScene {
                        camera: self.camera,
                        solid,
                        pending,
                        selected: self.selected,
                        filled: self.filled,
                        wire: self.wire,
                        hidden: self.hidden,
                        ghost: if self.ghost && pending.is_some() {
                            Some(self.doc.display_solid())
                        } else {
                            None
                        },
                        gear: self.active_gear(),
                        index_guides: index_guides.as_ref(),
                        index_drag: if self.editing.frost_pick { None } else { self.index_drag_preview() },
                        cut: if !self.show_cutting_plane {
                            None
                        } else if self.editing.pick.is_some() {
                            meet_hover.zip(self.meet_orientation()).map(|(point, (mut spec, normal))| {
                                spec.offset = normal.dot(point);
                                spec
                            })
                        } else if !self.editing.frost_pick
                            && !transforming
                            && !importing
                            && (!checking || self.symmetry_has_pending())
                        {
                            self.parse_fields().ok()
                        } else {
                            None
                        },
                    },
                );
                self.paint_meets(ui, rect, meet_hover);
                self.symmetry_markers(ui, rect);
                let painter = ui.painter_at(rect);
                crate::theme::outlined_text(&painter,
                    if checking {
                        rect.right_top() + egui::vec2(-18.0, 16.0)
                    } else {
                        rect.left_top() + egui::vec2(18.0, 16.0)
                    },
                    if checking {
                        egui::Align2::RIGHT_TOP
                    } else {
                        egui::Align2::LEFT_TOP
                    },
                    if importing {
                        "IMPORT REVIEW · SOURCE / PROPOSAL NOT APPLIED"
                    } else if transforming {
                        if self
                            .workspace
                            .transform
                            .as_ref()
                            .is_some_and(|p| !p.document.is_valid())
                        {
                            "PARTIAL TRANSFORM PREVIEW · INVALID TIERS EXCLUDED"
                        } else {
                            "TRANSFORM PREVIEW · NOT APPLIED"
                        }
                    } else if self.symmetry_preview().is_some() {
                        "PROPOSED REPAIR · NOT APPLIED"
                    } else if checking {
                        "SYMMETRY CHECK · ORIGINAL GEOMETRY"
                    } else if self.editing.frost_pick {
                        "CLICK FACETS TO TOGGLE THEIR FINISH · APPLY OR CANCEL"
                    } else if self.editing.pick.is_some() {
                        "REFERENCE GEOMETRY · PICK A MEET"
                    } else if self
                        .editing
                        .candidate
                        .as_ref()
                        .is_some_and(|d| !d.is_valid())
                        || !self.doc.is_valid()
                    {
                        "PARTIAL GEOMETRY · INVALID TIERS EXCLUDED"
                    } else if self.doc.has_hidden_tiers() {
                        if std::ptr::eq(self.doc.display_solid(), &self.doc.solid) || self.preview.as_ref().is_some_and(|p| p.display_override.is_none()) {
                            "VISIBILITY PREVIEW UNAVAILABLE · FULL GEOMETRY"
                        } else if pending.is_some() {"PENDING CUT · HIDDEN TIERS OMITTED"} else {"VISIBILITY PREVIEW · HIDDEN TIERS OMITTED"}
                    } else if pending.is_some() {
                        "PENDING CUT"
                    } else {
                        "COMMITTED GEOMETRY"
                    },
                    egui::FontId::monospace(10.0),
                    if pending.is_some() { crate::theme::current().stage_amber } else { crate::theme::current().stage_muted },
                );
                crate::theme::outlined_text(&painter,
                    rect.right_bottom() - egui::vec2(16.0, 18.0),
                    egui::Align2::RIGHT_BOTTOM,
                    "Drag to orbit  ·  Wheel to zoom  ·  Double-click to reset",
                    egui::FontId::proportional(11.0),
                    crate::theme::current().stage_muted,
                );
                let metrics = format!(
                    "{} faces   /   {} vertices   /   {:.2}% rough retained",
                    solid.faces.len(),
                    solid.vertices().len(),
                    solid.volume()
                        / self
                            .import_scene_document()
                            .map(|d| d.rough_volume())
                            .or_else(|| self
                                .workspace
                                .transform
                                .as_ref()
                                .filter(|_| self.transform_scene().is_some())
                                .map(|p| p.document.rough_volume()))
                            .unwrap_or_else(|| self.doc.rough_volume())
                        * 100.0
                );
                crate::theme::outlined_text(&painter,
                    rect.left_top() + egui::vec2(18.0, 34.0),
                    egui::Align2::LEFT_TOP,
                    metrics,
                    egui::FontId::proportional(12.0),
                    crate::theme::current().stage_muted,
                );
            });
    }
    fn dialogs(&mut self, ctx: &egui::Context) {
        if self.gear_dialog {
            let mut open = true;
            egui::Window::new("Change index gear")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(
                        "Existing cuts keep their original gear, teeth and geometry. The pending index snaps to the nearest tooth on the new gear.",
                    );
                    ui.horizontal_wrapped(|ui| {
                        for &gear in gemcraft::gears::STANDARD_GEARS {
                            if ui
                                .raised_selectable_label(
                                    self.gear_text == gear.to_string(),
                                    gear.to_string(),
                                )
                                .clicked()
                            {
                                self.gear_text = gear.to_string()
                            }
                        }
                    });
                    ui.label("Available standard gears only · maximum 360 teeth");
                    let value = self
                        .gear_text
                        .parse::<u32>()
                        .ok()
                        .filter(|g| gemcraft::gears::is_supported(*g));
                    if let Some(g) = value {
                        let mut candidate = self.spec;
                        candidate.remap_gear(g).expect("Validated gear input");
                        ui.label(format!("Pending cut: index {} / {g}, symmetry {}.",format_index(candidate.index,g),candidate.symmetry));
                        if candidate.symmetry != self.spec.symmetry {
                            ui.label(RichText::new("Symmetry will reset to 1 so every cut lands on a real tooth.").color(amber()));
                        }
                    }
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(value.is_some(), crate::controls::RaisedButton::new("Apply gear"))
                            .clicked()
                        {
                            let g = value.unwrap();
                            self.spec.remap_gear(g).expect("Validated gear input");
                            let _ = self.doc.change_gear(g);
                            self.sync_fields();
                            self.invalidate();
                            self.gear_dialog = false;
                            self.status =
                                format!("Gear {g}: pending index {}, symmetry {}. Existing cuts retain their original gear and geometry.",format_index(self.spec.index,g),self.spec.symmetry);
                        }
                        if ui.raised_button("Cancel").clicked() {
                            self.gear_dialog = false
                        }
                    });
                });
            if !open {
                self.gear_dialog = false
            }
        }
        self.document_dialogs(ctx);
        self.symmetry_dialog(ctx);
        self.workspace_dialogs(ctx);
        self.import_dialog(ctx);
        if let Some(path) = self.design_library.window(ctx, &self.optics.settings) {
            let action = match self.design_library.stone_type() {
                Some(preset) => editing::Action::OpenAs(path, preset),
                None => editing::Action::OpenPath(path),
            };
            self.request_action(action, ctx);
        }
        if let Some(folder) = self.design_library.remember.take() {
            self.workspace.preferences.design_library_folder = Some(folder);
            self.persist_preferences();
        }
        self.agent_connection_window(ctx);
        if let Some((name, bytes)) = self.datavue.window(ctx) {
            self.request_action(
                editing::Action::DataVue(name, std::sync::Arc::new(bytes)),
                ctx,
            );
        }
        if let Some(path) = self.datavue.remember.take() {
            self.workspace.preferences.datavue_folder = Some(path);
            self.persist_preferences();
        }
        if self.help {
            self.help_view.window(ctx, &mut self.help, &self.gpu);
        }
    }
    fn agent_connection_window(&mut self, ctx: &egui::Context) {
        egui::Window::new("Local MCP connection").open(&mut self.agent_window).resizable(true).show(ctx, |ui| {
            if let Some(bridge) = &self.agent_bridge {
                ui.label("Use the copied connection code as the MCP server's --desktop argument.");
                if ui.raised_button("Copy connection code").clicked() {
                    ctx.copy_text(bridge.connection_code().to_owned());
                }
                if ui.raised_button("Disconnect desktop session").clicked() {
                    self.agent_bridge = None;
                }
            } else {
                ui.label("Connect a local MCP client to inspect this design and apply undoable cuts.");
                if ui.raised_button("Enable desktop session").clicked() {
                    match gemcraft::agent_bridge::Bridge::enable() {
                        Ok(bridge) => self.agent_bridge = Some(bridge),
                        Err(error) => self.status = error,
                    }
                }
            }
        });
    }

    fn poll_agent(&mut self, ctx: &egui::Context) {
        let Some(mut bridge) = self.agent_bridge.take() else {
            return;
        };
        bridge.poll(|request| {
            let revision = gemcraft::agent_bridge::revision(&self.doc)?;
            if request.operation.changes_design() {
                if request.expected_desktop_revision.as_deref() != Some(revision.as_str()) {
                    return Err("The desktop revision changed. Inspect the active design before editing it.".into());
                }
                if self.editing.pending_action.is_some() || self.editing.edit_id.is_some()
                    || self.editing.pick.is_some() || self.editing.frost_pick || self.preview.is_some()
                    || self.importing.open || self.workspace.transforms_open || self.symmetry_blocks_cut()
                {
                    return Err("Finish or clear the active desktop preview before applying MCP edits.".into());
                }
                let value = request.operation.run(&mut self.doc)?;
                self.selected = None;
                self.reset_preview();
                self.status = "Design updated through the local MCP connection.".into();
                return Ok(serde_json::json!({"design":value,"desktop_revision":gemcraft::agent_bridge::revision(&self.doc)?}));
            }
            let value = request.operation.run(&mut self.doc)?;
            Ok(serde_json::json!({"design":value,"desktop_revision":revision}))
        });
        self.agent_bridge = Some(bridge);
        ctx.request_repaint_after(std::time::Duration::from_millis(25));
    }
    fn diagnostics(&mut self, ctx: &egui::Context) {
        if !self.diagnostics {
            return;
        }
        let rect = ctx.content_rect();
        let report = serde_json::json!({"build":BUILD,"gpu":self.gpu,"tiers":self.doc.tiers,"committed_faces":self.doc.solid.faces.len(),"committed_vertices":self.doc.solid.vertices().len(),"volume":self.doc.solid.volume(),"closed":self.doc.solid.validate_closed().is_ok(),"gear":self.doc.gear,"can_undo":self.doc.can_undo(),"can_redo":self.doc.can_redo(),"preview_valid":self.preview.is_some(),"preview_faces":self.preview.as_ref().map(|p|p.solid.faces.len()),"preview_volume":self.preview.as_ref().map(|p|p.solid.volume()),"preview_message":self.preview_message,"angle_text":self.angle_text,"offset_text":self.offset_text,"index_text":self.index_text,"symmetry_text":self.symmetry_text,"camera":self.camera,"window_points":[rect.width(),rect.height()],"pixels_per_point":ctx.pixels_per_point(),"status":self.status});
        let mut report = report;
        report["invalid_tiers"] = self.doc.invalid_count().into();
        report["dirty"] = self.dirty().into();
        report["symmetry_check"] = self.symmetry_diagnostics();
        report["file_path"] = serde_json::json!(self.editing.path);
        report["pending_meets"] = serde_json::json!(self.editing.meets);
        report["rough_mm"] = serde_json::json!(self.doc.rough_mm);
        report["rough_frame"] = serde_json::json!(self.doc.rough_frame);
        report["design_information"] = serde_json::json!(self.doc.metadata);
        report["instruction_order"] = serde_json::json!(self.doc.instruction_order);
        report["instruction_warnings"] = serde_json::json!(self.doc.instruction_warnings());
        report["workspace"] = self.workspace_diagnostics();
        report["import_review"] = self.import_diagnostics();
        report["index_guides"] = serde_json::json!({"enabled":self.show_index_guides,"reference":gemcraft::index_marks::last_tier_guides(&self.doc,self.active_gear())});
        report["volume_mm3"] = (self.doc.solid.volume() * MM_PER_UNIT.powi(3)).into();
        report["depth_shift_held"] = ctx.input(|i| i.modifiers.shift).into();
        report["depth_slider_rect"] = serde_json::json!(self.depth_slider.rect.map(|r| [
            r.left(),
            r.top(),
            r.right(),
            r.bottom()
        ]));
        report["portable_directory"] = serde_json::json!(self.portable_dir);
        report["portable_error"] = serde_json::json!(self.portable_error);
        report["render_options"] = serde_json::json!({"solid":self.filled,"edges":self.wire,"hidden_edges":self.hidden,"before_cut":self.ghost,"cutting_plane":self.show_cutting_plane,"focus_view":self.focus});
        report["optics"] = self.optics.diagnostics();
        report["light_path"] = self.light_path.diagnostics();
        report["tilt"] = self.tilt.diagnostics();
        report["optimizer"] = self.optimizer.diagnostics();
        report["auto_optimizer"] = self.auto_optimizer.diagnostics();
        report["shared_material"] = serde_json::to_value(&self.stone).unwrap_or_default();
        report["size_yield"] = self.size_yield.diagnostics();
        report["cutting_assistant"] = self.cutting_assistant.diagnostics();
        report["export"] = self.exporting.diagnostics();
        report["printing"] = self.printing.diagnostics();
        report["cutting_plane"] = serde_json::json!(
            self.parse_fields()
                .ok()
                .filter(|_| self.show_cutting_plane
                    && self.transform_scene().is_none()
                    && self.import_scene_document().is_none()
                    && self.editing.pick.is_none()
                    && (self.symmetry_scene().is_none() || self.symmetry_has_pending()))
                .and_then(|s| { gemcraft::guides::cutting_plane(s, self.camera.extent).ok() })
        );
        let value = serde_json::to_string_pretty(&report).unwrap();
        if value != self.last_report {
            if let Some(ref dir) = self.portable_dir {
                let _ = gemcraft::persistence::atomic_write(
                    &dir.join("diagnostics.json"),
                    value.as_bytes(),
                    false,
                );
            }
            self.last_report = value;
        }
    }
}
impl eframe::App for GemCraft {
    fn raw_input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        let physical = if self.pointer_drag.active() {
            crate::pointer_drag::primary_down()
        } else {
            None
        };
        self.pointer_drag.process(input, physical);
        if self.pointer_drag.active() {
            ctx.request_repaint_after(std::time::Duration::from_millis(16));
        }
    }
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.draw(ui);
    }
}
impl GemCraft {
    fn draw(&mut self, ui: &mut egui::Ui) {
        self.frame_count += 1;
        let ctx = ui.ctx().clone();
        // Cheap when unchanged; follows the saved preference from the first frame.
        self.apply_theme_preference(&ctx);
        if std::mem::take(&mut self.optics.gpu_preference_changed) {
            self.workspace.preferences.render_gpu = self.optics.gpu_preference.clone();
            self.persist_preferences();
        }
        crate::theme::paint_backdrop(&ctx);
        self.poll_agent(&ctx);
        self.file_tick(&ctx);
        self.symmetry_tick(&ctx);
        self.workspace_tick(&ctx);
        self.import_tick(&ctx);
        self.sync_material();
        if ctx.input(|i| i.viewport().close_requested()) && !self.editing.allow_close {
            if self.dirty() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.request_action(editing::Action::Close, &ctx);
            } else {
                self.store_clean_session();
                self.editing.allow_close = true;
            }
        }
        let modal = self.gear_dialog
            || self.editing.pending_action.is_some()
            || self.editing.recovery.is_some()
            || self.workspace.modal()
            || self.importing.open
            || self.help;
        if !ctx.egui_wants_keyboard_input() && !modal {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::Z)) {
                self.undo()
            }
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::Y)) {
                self.redo()
            }
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::N)) {
                self.request_action(editing::Action::New, &ctx);
            }
            if !self.light_path.open
                && !self.tilt.open
                && !self.optimizer.open
                && !self.auto_optimizer.open
                && !self.size_yield.open
                && !self.cutting_assistant.open
                && !self.exporting.open
                && !self.printing.open
                && ctx.input(|i| i.key_pressed(egui::Key::Escape))
            {
                if self.editing.frost_pick {
                    self.end_frost_pick();
                    self.status = "Finish pick canceled.".into();
                } else if self.editing.pick.take().is_some() {
                    self.status = "Meetpoint pick canceled.".into();
                } else {
                    self.reset_preview();
                }
            }
        }
        if !modal
            && ctx.input_mut(|i| {
                i.consume_key(egui::Modifiers::CTRL | egui::Modifiers::SHIFT, egui::Key::S)
            })
        {
            self.save_native(true);
        }
        if !modal && ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::S)) {
            self.save_native(false);
        }
        if !modal && ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::O)) {
            self.request_action(editing::Action::Open, &ctx);
        }
        if modal {
            ui.disable();
        }
        self.top(ui);
        self.material_strip(ui);
        egui::Panel::bottom("status")
            .exact_size(32.0)
            .frame(
                egui::Frame::new()
                    .fill(crate::theme::current().chrome)
                    .inner_margin(egui::Margin::symmetric(16, 7)),
            )
            .show(ui, |ui| {
                crate::theme::paint_chrome(ui.painter(), ui.clip_rect());
                if let Some(ref e) = self.portable_error {
                    ui.label(
                        RichText::new(format!(
                            "Session-only mode: portable data folder is not writable. {e}"
                        ))
                        .small()
                        .color(amber()),
                    );
                } else {
                    ui.label(RichText::new(&self.status).small().color(muted()));
                }
            });
        if !self.focus {
            self.sequence(ui);
            self.cutting(ui);
        } else {
            self.refresh_preview();
            egui::Panel::right("focus_render")
                .resizable(true)
                .default_size(240.0)
                .size_range(220.0..=400.0)
                .show(ui, |ui| {
                    let (optics, scene) = self.optical_scene();
                    optics.dock(ui, scene, 200.0);
                });
        }
        self.viewport(ui);
        self.dialogs(&ctx);
        if !modal {
            self.optics.windows(&ctx);
            if let Some(m) = self.optics.assets.applied_material.take() {
                self.stone = m;
                self.sync_material();
            }
            self.optics.output_window(&ctx, &self.doc);
            self.light_path
                .window(&ctx, &self.doc, &self.optics.settings);
            self.tilt.window(&ctx, &self.doc, &self.optics.settings);
            self.size_yield.window(&ctx, &self.doc);
            self.exporting
                .window(&ctx, &self.doc, self.optics.settings.ior as f64);
            self.printing.window(
                &ctx,
                &self.doc,
                self.optics.settings.ior as f64,
                self.workspace.preferences.angle_decimals,
            );
            if let Some(request) = self.cutting_assistant.window(
                &ctx,
                &self.doc,
                self.editing.edit_id.is_none() && self.editing.pick.is_none(),
                self.workspace.preferences.angle_decimals,
            ) {
                self.apply_instruction_reorder(request);
            }
            if self.cutting_assistant.companion_frame(
                &ctx,
                &self.doc,
                self.workspace.preferences.angle_decimals,
                &mut self.workspace.preferences.bench_key,
            ) {
                self.persist_preferences();
            }
            self.auto_optimizer.import_progress =
                (self.importing.open, self.importing.preview_ready());
            // One shared material and lighting: tool previews show it, and
            // lighting changed in a tool goes back to it.
            self.auto_optimizer.follow_appearance(&self.optics.settings);
            let action = self.auto_optimizer.window(
                &ctx,
                &self.doc,
                self.editing.edit_id.is_none() && self.editing.pick.is_none(),
            );
            crate::optical_ui::copy_appearance(
                self.auto_optimizer.appearance(),
                &mut self.optics.settings,
            );
            if let Some(action) = action {
                match action {
                    crate::auto_optimizer_ui::Action::Apply(candidate) => {
                        self.apply_optimizer(candidate)
                    }
                    crate::auto_optimizer_ui::Action::Manual {
                        candidate,
                        ratios,
                        settings,
                    } => {
                        if gemcraft::optimizer::source_key(&self.doc) == candidate.source {
                            self.optimizer.open_suggestion(
                                &ctx,
                                &self.doc,
                                candidate.document,
                                ratios,
                                &settings,
                                &self.tilt,
                            );
                        }
                    }
                }
            }
            if std::mem::take(&mut self.auto_optimizer.review_import) {
                self.review_import();
            }
            self.optimizer.follow_appearance(&self.optics.settings);
            let candidate = self.optimizer.window(
                &ctx,
                &self.doc,
                self.editing.edit_id.is_none() && self.editing.pick.is_none(),
            );
            crate::optical_ui::copy_appearance(
                self.optimizer.appearance(),
                &mut self.optics.settings,
            );
            if let Some(candidate) = candidate {
                self.apply_optimizer(candidate);
            }
            if let Some(r) = self
                .auto_optimizer
                .preparation
                .take_request()
                .or_else(|| self.optimizer.preparation.take_request())
            {
                self.review_optimizer_preparation(r);
            }
        }
        self.diagnostics(&ctx);
    }
}
pub(crate) fn configure_ui(ctx: &egui::Context) {
    let theme = crate::theme::current();
    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    style.visuals = crate::theme::visuals(theme);
    style.spacing.item_spacing = Vec2::new(8.0, 9.0);
    style.spacing.button_padding = Vec2::new(11.0, 7.0);
    style
        .text_styles
        .insert(egui::TextStyle::Body, egui::FontId::proportional(14.0));
    style
        .text_styles
        .insert(egui::TextStyle::Button, egui::FontId::proportional(14.0));
    // One style serves both egui themes, so the system light/dark setting
    // never overrides the chosen interface theme.
    ctx.set_theme(egui::Theme::Dark);
    ctx.set_style_of(egui::Theme::Dark, style);
}
fn eyebrow(ui: &mut egui::Ui, s: &str) {
    ui.label(RichText::new(s).size(10.0).color(muted()));
}
fn authoring_gear_picker(ui: &mut egui::Ui, gear: &mut u32, salt: &str) -> bool {
    let mut changed = false;
    egui::ComboBox::from_id_salt(salt)
        .selected_text(gear.to_string())
        .show_ui(ui, |ui| {
            for &option in gemcraft::gears::STANDARD_GEARS {
                changed |= ui
                    .selectable_value(gear, option, option.to_string())
                    .changed();
            }
        });
    changed
}
fn format_index(v: u32, gear: u32) -> String {
    if v == 0 {
        gear.to_string()
    } else {
        v.to_string()
    }
}
/// The settings folder, without checking that it is writable.
pub(crate) fn preferences_dir() -> Option<PathBuf> {
    crate::paths::data_dir()
}
fn portable_directory() -> (Option<PathBuf>, Option<String>) {
    if let Some(dir) = preferences_dir() {
        let probe = dir.join(format!(".write-probe-{}", std::process::id()));
        let result = fs::create_dir_all(&dir)
            .and_then(|_| fs::write(&probe, b"GemCraft portable probe"))
            .and_then(|_| fs::remove_file(&probe));
        match result {
            Ok(()) => (Some(dir), None),
            Err(e) => (None, Some(e.to_string())),
        }
    } else {
        (
            None,
            Some("Cannot locate the application directory.".into()),
        )
    }
}

/// A small "opens in a window" mark at the right end of a row: a frame with an
/// arrow leaving its corner.
fn popout_mark(p: &egui::Painter, row: egui::Rect, color: Color32) {
    let c = egui::pos2(row.right() - 16.0, row.center().y);
    let stroke = egui::Stroke::new(1.2, color);
    let frame = egui::Rect::from_center_size(c + egui::vec2(-1.5, 1.5), egui::vec2(9.0, 9.0));
    p.line_segment([frame.left_top(), frame.left_bottom()], stroke);
    p.line_segment([frame.left_bottom(), frame.right_bottom()], stroke);
    p.line_segment(
        [
            frame.right_bottom(),
            frame.right_top() + egui::vec2(0.0, 3.0),
        ],
        stroke,
    );
    p.line_segment(
        [frame.left_top(), frame.left_top() + egui::vec2(3.0, 0.0)],
        stroke,
    );
    let tip = c + egui::vec2(5.0, -5.0);
    p.line_segment([c, tip], stroke);
    p.line_segment([tip, tip + egui::vec2(-3.5, 0.0)], stroke);
    p.line_segment([tip, tip + egui::vec2(0.0, 3.5)], stroke);
}

#[cfg(test)]
mod workflow_tests {
    use super::*;
    fn app() -> GemCraft {
        GemCraft::initial_state(None, None, "headless test".into(), false)
    }
    #[cfg(windows)]
    #[test]
    fn local_mcp_updates_only_the_reviewed_desktop_revision() {
        use gemcraft::{
            agent_api::DesignOperation,
            agent_bridge::{self, Bridge, Request},
        };
        use std::time::{Duration, Instant};
        let mut app = app();
        let ctx = egui::Context::default();
        let bridge = Bridge::enable().unwrap();
        let code = bridge.connection_code().to_owned();
        app.agent_bridge = Some(bridge);
        fn request(
            app: &mut GemCraft,
            ctx: &egui::Context,
            code: &str,
            operation: DesignOperation,
            expected_desktop_revision: Option<String>,
        ) -> Result<serde_json::Value, String> {
            let code = code.to_owned();
            let worker = std::thread::spawn(move || {
                agent_bridge::call(
                    &code,
                    &Request {
                        expected_desktop_revision,
                        operation,
                    },
                )
            });
            let deadline = Instant::now() + Duration::from_secs(6);
            while !worker.is_finished() && Instant::now() < deadline {
                app.poll_agent(ctx);
                std::thread::sleep(Duration::from_millis(15));
            }
            worker.join().unwrap()
        }
        let (endpoint, key) = code.split_once('#').unwrap();
        let invalid_key = format!(
            "{endpoint}#{}{}",
            if key.starts_with('0') { '1' } else { '0' },
            &key[1..]
        );
        assert!(
            request(&mut app, &ctx, &invalid_key, DesignOperation::Inspect, None)
                .unwrap_err()
                .contains("connection code")
        );
        let inspect = request(&mut app, &ctx, &code, DesignOperation::Inspect, None).unwrap();
        let token = inspect["desktop_revision"].as_str().unwrap().to_owned();
        let cut = || DesignOperation::CommitCut {
            spec: CutSpec {
                offset: 0.8,
                ..CutSpec::default()
            },
            meets: vec![],
        };
        assert!(
            request(&mut app, &ctx, &code, cut(), Some("stale".into()))
                .unwrap_err()
                .contains("revision changed")
        );
        let updated = request(&mut app, &ctx, &code, cut(), Some(token.clone())).unwrap();
        assert_ne!(updated["desktop_revision"], token);
        assert_eq!(updated["design"]["tiers"].as_array().unwrap().len(), 1);
        let current = updated["desktop_revision"].as_str().unwrap().to_owned();
        assert_eq!(
            request(&mut app, &ctx, &code, DesignOperation::Undo, Some(current)).unwrap()["design"]
                ["tiers"],
            serde_json::json!([])
        );
        // Workflow tools edit a snapshot and install it as one undo step.
        app.doc = gemcraft::optimizer::demo().working_copy();
        app.sync_material();
        let snapshot = request(&mut app, &ctx, &code, DesignOperation::Snapshot, None).unwrap();
        let token = snapshot["desktop_revision"].as_str().unwrap().to_owned();
        let copy = gemcraft::persistence::decode(
            snapshot["design"]["gemcraft"].as_str().unwrap().as_bytes(),
        )
        .unwrap();
        let mut gpu = gemcraft::agent_tools::Gpu::default();
        let edited = gemcraft::agent_tools::run(
            &copy,
            "design_set_material",
            &serde_json::json!({"preset":"Quartz"}),
            &mut gpu,
        )
        .unwrap()
        .design
        .unwrap();
        let edited = gemcraft::agent_tools::run(
            &edited,
            "design_edit_tier",
            &serde_json::json!({"tier_id":copy.tiers[0].id,"name":"Agent tier"}),
            &mut gpu,
        )
        .unwrap()
        .design
        .unwrap();
        let install = || DesignOperation::Install {
            gemcraft: gemcraft::agent_api::snapshot(&edited).unwrap(),
        };
        assert!(
            request(&mut app, &ctx, &code, install(), Some("stale".into()))
                .unwrap_err()
                .contains("revision changed")
        );
        let installed = request(&mut app, &ctx, &code, install(), Some(token)).unwrap();
        assert_eq!(installed["design"]["tiers"][0]["name"], "Agent tier");
        app.sync_material();
        assert_eq!(app.stone.name, "Quartz");
        assert!(app.doc.undo());
        assert_eq!(app.doc.tiers[0].name, copy.tiers[0].name);
        assert_eq!(app.doc.material(), copy.material());
        drop(app.agent_bridge.take());
        assert!(
            agent_bridge::call(
                &code,
                &Request {
                    expected_desktop_revision: None,
                    operation: DesignOperation::Inspect,
                }
            )
            .is_err()
        );
    }
    #[test]
    fn tier_actions_and_viewport_pick_change_only_the_targeted_finish() {
        let size = Vec2::new(1264.0, 680.0);
        let ctx = egui::Context::default();
        let mut app = app();
        app.doc = gemcraft::optimizer::demo().working_copy();
        app.selected = Some(2);
        app.offset_text = "1.7500".into();
        for _ in 0..3 {
            frame(&ctx, &mut app, size, vec![]);
        }
        let out = frame(&ctx, &mut app, size, vec![]);
        click(
            &ctx,
            &mut app,
            size,
            text_rect(&out, "Tier actions").center(),
        );
        let out = frame(&ctx, &mut app, size, vec![]);
        click(&ctx, &mut app, size, text_rect(&out, "Frost tier").center());
        assert!(app.doc.tiers[2].facets.iter().all(|facet| facet.frosted));
        assert!(app.doc.tiers[3].facets.iter().all(|facet| !facet.frosted));

        app.camera.elevation = std::f64::consts::FRAC_PI_2;
        let out = frame(&ctx, &mut app, size, vec![]);
        click(
            &ctx,
            &mut app,
            size,
            text_rect(&out, "Frost Facets").center(),
        );
        assert!(app.editing.frost_pick);
        let out = frame(&ctx, &mut app, size, vec![]);
        let viewport = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t)
                    if t.galley.text()
                        == "CLICK FACETS TO TOGGLE THEIR FINISH · APPLY OR CANCEL" =>
                {
                    Some(s.clip_rect)
                }
                _ => None,
            })
            .expect("Finish pick viewport prompt");
        // Picking stays on: each click toggles a facet in the pending set,
        // previewed in a draft while the design is unchanged.
        click(&ctx, &mut app, size, viewport.center());
        assert!(app.editing.frost_pick);
        assert_eq!(app.editing.frost_pending.len(), 1);
        assert!(!app.doc.tiers[3].facets[0].frosted);
        assert!(
            app.editing.frost_draft.as_ref().unwrap().tiers[3].facets[0].frosted,
            "the draft previews the pending finish"
        );
        assert_eq!(
            app.optical_scene().1.kind,
            crate::optical_ui::SceneKind::FinishPreview
        );
        click(&ctx, &mut app, size, viewport.center());
        assert!(app.editing.frost_pending.is_empty() && app.editing.frost_draft.is_none());
        click(&ctx, &mut app, size, viewport.center());
        let out = frame(&ctx, &mut app, size, vec![]);
        click(
            &ctx,
            &mut app,
            size,
            text_rect(&out, "Apply finish (1)").center(),
        );
        assert!(!app.editing.frost_pick);
        assert_eq!(app.status, "1 facet frosted. One undo step.");
        assert!(app.doc.tiers[3].facets[0].frosted);
        assert_eq!(app.offset_text, "1.7500");
        assert!(app.preview.is_some());
        assert!(app.doc.undo());
        assert!(!app.doc.tiers[3].facets[0].frosted);
        assert!(app.doc.tiers[2].facets.iter().all(|facet| facet.frosted));
        // Cancel leaves every finish as it was.
        let out = frame(&ctx, &mut app, size, vec![]);
        click(
            &ctx,
            &mut app,
            size,
            text_rect(&out, "Frost Facets").center(),
        );
        click(&ctx, &mut app, size, viewport.center());
        let out = frame(&ctx, &mut app, size, vec![]);
        click(&ctx, &mut app, size, text_rect(&out, "Cancel").center());
        assert!(!app.editing.frost_pick && app.editing.frost_pending.is_empty());
        assert!(!app.doc.tiers[3].facets[0].frosted);
    }
    #[test]
    fn detailed_preview_tracks_cut_controls_and_leaves_native_state_unchanged() {
        use crate::optical_ui::SceneKind;
        for size in [Vec2::new(1264., 680.), Vec2::new(5120., 1440.)] {
            let ctx = egui::Context::default();
            let mut a = app();
            let before = gemcraft::persistence::encode(&a.doc).unwrap();
            let saved = a.editing.saved.clone();
            for _ in 0..3 {
                frame(&ctx, &mut a, size, vec![]);
            }
            assert_eq!(a.optics.diagnostics()["scene_kind"], "Committed");
            a.offset_text = "4.0000".into();
            let out = frame(&ctx, &mut a, size, vec![]);
            assert!(a.preview.is_some());
            assert_eq!(a.optics.diagnostics()["scene_kind"], "PendingCut");
            assert_eq!(
                a.optics.diagnostics()["scene_volume"].as_f64().unwrap(),
                a.preview.as_ref().unwrap().solid.volume()
            );
            text_rect(&out, "Pending cut");
            a.show_cutting_plane = false;
            frame(&ctx, &mut a, size, vec![]);
            assert_eq!(a.optics.diagnostics()["scene_kind"], "PendingCut");
            a.show_cutting_plane = true;
            a.optics.expanded = true;
            let out = frame(&ctx, &mut a, size, vec![]);
            text_rect(&out, "OPTICAL · PENDING CUT");
            assert_eq!(a.optical_scene().1.kind, SceneKind::PendingCut);
            a.offset_text = "8.5000".into();
            frame(&ctx, &mut a, size, vec![]);
            assert!(a.preview.is_none());
            assert_eq!(a.optics.diagnostics()["scene_kind"], "Committed");
            assert_eq!(
                a.optics.diagnostics()["scene_volume"].as_f64().unwrap(),
                a.doc.solid.volume()
            );
            a.offset_text = "invalid".into();
            frame(&ctx, &mut a, size, vec![]);
            assert_eq!(a.optics.diagnostics()["scene_kind"], "Committed");
            a.reset_preview();
            a.optics.expanded = false;
            a.focus = true;
            a.offset_text = "4.0000".into();
            frame(&ctx, &mut a, size, vec![]);
            assert_eq!(a.optics.diagnostics()["scene_kind"], "PendingCut");
            a.reset_preview();
            frame(&ctx, &mut a, size, vec![]);
            assert_eq!(a.optics.diagnostics()["scene_kind"], "Committed");
            assert_eq!(gemcraft::persistence::encode(&a.doc).unwrap(), before);
            assert_eq!(a.editing.saved, saved);
            assert!(!a.doc.can_undo());
        }
    }
    #[test]
    fn index_drag_dial_is_smooth_upright_transient_and_does_not_touch_optical_render() {
        let event = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        fn has(out: &egui::FullOutput, text: &str) -> bool {
            out.shapes
                .iter()
                .any(|s| matches!(&s.shape,egui::Shape::Text(t)if t.galley.text()==text))
        }
        for size in [Vec2::new(1264., 680.), Vec2::new(5120., 1440.)] {
            let ctx = egui::Context::default();
            let mut a = app();
            a.doc = crate::index_dial::demo();
            a.spec = CutSpec {
                offset: 0.52,
                ..Default::default()
            };
            a.sync_fields();
            a.refresh_preview();
            let source = gemcraft::persistence::encode(&a.doc).unwrap();
            let optical = a.optics.diagnostics();
            for _ in 0..3 {
                frame(&ctx, &mut a, size, vec![]);
            }
            let out = frame(&ctx, &mut a, size, vec![]);
            assert!(!has(&out, "DRAGGING INDEX"));
            let start = a.index_gear.rect.unwrap().center();
            frame(
                &ctx,
                &mut a,
                size,
                vec![egui::Event::PointerMoved(start), event(start, true)],
            );
            let pos = start - egui::vec2(12.15 * 12., 0.);
            frame(&ctx, &mut a, size, vec![egui::Event::PointerMoved(pos)]);
            let out = frame(&ctx, &mut a, size, vec![]);
            assert!(has(&out, "DRAGGING INDEX"));
            let title = text_rect(&out, "Index 12");
            text_rect(&out, "1/2 between 96 and 24");
            let d = a.index_drag_preview().unwrap();
            assert_eq!(d.indices, vec![12, 36, 60, 84]);
            for s in &out.shapes {
                if let egui::Shape::Text(t) = &s.shape {
                    assert_eq!(t.angle, 0.);
                }
            }
            let before = d.motion.phase;
            let numeral_before = text_rect(&out, "24").center();
            let pos = pos - egui::vec2(0.5, 0.);
            frame(&ctx, &mut a, size, vec![egui::Event::PointerMoved(pos)]);
            let after = a.index_drag_preview().unwrap();
            assert_ne!(after.motion.phase, before);
            assert_eq!(a.index_text, "12");
            let moved = frame(&ctx, &mut a, size, vec![]);
            let numeral_after = text_rect(&moved, "24").center();
            assert!(
                numeral_before.distance(numeral_after) > 0.01,
                "Dial numerals must move before the authored tooth changes"
            );
            assert!(
                numeral_before.distance(numeral_after) < 4.,
                "A sub-tooth motion must not jump the dial"
            );
            let cam = Camera {
                extent: a.doc.view_extent(),
                ..a.camera
            };
            let view = out
                .shapes
                .iter()
                .filter_map(|s| {
                    if let egui::Shape::Text(t) = &s.shape {
                        (t.galley.text() == "DRAGGING INDEX").then_some(s.clip_rect)
                    } else {
                        None
                    }
                })
                .next()
                .unwrap();
            let stone = a
                .preview
                .as_ref()
                .map(|p| &p.solid)
                .unwrap_or(&a.doc.solid)
                .vertices()
                .into_iter()
                .map(|v| viewport::project(cam, view, v))
                .fold(egui::Rect::NOTHING, |r, p| {
                    r.union(egui::Rect::from_min_max(p, p))
                });
            assert!(!title.intersects(stone));
            a.optics.expanded = true;
            let out = frame(&ctx, &mut a, size, vec![]);
            assert!(!has(&out, "DRAGGING INDEX"));
            a.optics.expanded = false;
            frame(&ctx, &mut a, size, vec![event(pos, false)]);
            let out = frame(&ctx, &mut a, size, vec![]);
            assert!(!has(&out, "DRAGGING INDEX"));
            assert!(a.index_drag_preview().is_none());
            assert_eq!(gemcraft::persistence::encode(&a.doc).unwrap(), source);
            assert_eq!(a.optics.diagnostics()["camera"], optical["camera"]);
            assert_eq!(a.optics.diagnostics()["ior"], optical["ior"]);
        }
    }
    #[test]
    fn feedback_background_picker_and_captured_drags_work_at_both_sizes() {
        fn captured(
            ctx: &egui::Context,
            a: &mut GemCraft,
            size: Vec2,
            events: Vec<egui::Event>,
            physical: Option<bool>,
        ) -> egui::FullOutput {
            let mut raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                events,
                ..Default::default()
            };
            a.pointer_drag.process(&mut raw, physical);
            let mut out = ctx.run_ui(raw, |ui| a.draw(ui));
            out.textures_delta.clear();
            out
        }
        let press = |pos| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        };
        for size in [Vec2::new(1264., 680.), Vec2::new(5120., 1440.)] {
            let ctx = egui::Context::default();
            let mut a = app();
            for _ in 0..3 {
                frame(&ctx, &mut a, size, vec![]);
            }
            let source = gemcraft::persistence::encode(&a.doc).unwrap();
            let start = a.optics.dock_rect.unwrap().center();
            let before = a.optics.diagnostics()["camera"]["yaw"].as_f64().unwrap();
            captured(
                &ctx,
                &mut a,
                size,
                vec![egui::Event::PointerMoved(start), press(start)],
                Some(true),
            );
            captured(
                &ctx,
                &mut a,
                size,
                vec![
                    egui::Event::PointerGone,
                    egui::Event::PointerMoved(egui::pos2(-120., -25.)),
                ],
                Some(true),
            );
            let moved = a.optics.diagnostics()["camera"]["yaw"].as_f64().unwrap();
            assert_ne!(before, moved);
            captured(&ctx, &mut a, size, vec![], Some(false));
            captured(
                &ctx,
                &mut a,
                size,
                vec![egui::Event::PointerMoved(egui::pos2(-180., -35.))],
                Some(false),
            );
            assert_eq!(
                moved,
                a.optics.diagnostics()["camera"]["yaw"].as_f64().unwrap()
            );
            let out = frame(&ctx, &mut a, size, vec![]);
            let start = text_rect(&out, "96").center();
            let before = a.index_text.clone();
            captured(
                &ctx,
                &mut a,
                size,
                vec![egui::Event::PointerMoved(start), press(start)],
                Some(true),
            );
            captured(
                &ctx,
                &mut a,
                size,
                vec![
                    egui::Event::PointerGone,
                    egui::Event::PointerMoved(egui::pos2(-180., -35.)),
                ],
                Some(true),
            );
            assert_ne!(a.index_text, before);
            let moved = a.index_text.clone();
            captured(&ctx, &mut a, size, vec![], Some(false));
            captured(
                &ctx,
                &mut a,
                size,
                vec![egui::Event::PointerMoved(egui::pos2(-240., -35.))],
                Some(false),
            );
            assert_eq!(a.index_text, moved);
            a.optics.settings_open = true;
            for _ in 0..3 {
                frame(&ctx, &mut a, size, vec![]);
            }
            let original = a.optics.settings.clone();
            let out = frame(&ctx, &mut a, size, vec![]);
            text_rect(&out, "Background color");
            click(&ctx, &mut a, size, text_rect(&out, "Grey").center());
            let mut expected = original.clone();
            expected.background_color_srgb = [128; 3];
            assert_eq!(a.optics.settings, expected);
            let out = frame(&ctx, &mut a, size, vec![]);
            click(&ctx, &mut a, size, text_rect(&out, "Black").center());
            expected.background_color_srgb = [0; 3];
            assert_eq!(a.optics.settings, expected);
            let out = frame(&ctx, &mut a, size, vec![]);
            click(&ctx, &mut a, size, text_rect(&out, "Bench mat").center());
            assert_eq!(a.optics.settings, original);
            let picker = a.optics.background_rect.unwrap().center();
            click(&ctx, &mut a, size, picker);
            assert_eq!(gemcraft::persistence::encode(&a.doc).unwrap(), source);
        }
    }
    #[test]
    fn m4_panels_buttons_collection_import_and_sizer_work_at_both_sizes() {
        for size in [Vec2::new(1264., 680.), Vec2::new(5120., 1440.)] {
            let ctx = egui::Context::default();
            let mut a = app();
            a.doc = gemcraft::optimizer::demo().working_copy();
            a.initialize_files();
            let source = gemcraft::persistence::encode(&a.doc).unwrap();
            for _ in 0..3 {
                frame(&ctx, &mut a, size, vec![]);
            }
            let out = frame(&ctx, &mut a, size, vec![]);
            click(&ctx, &mut a, size, text_rect(&out, "Save image…").center());
            for _ in 0..3 {
                frame(&ctx, &mut a, size, vec![]);
            }
            assert!(a.optics.outputs.open);
            assert_eq!(a.optics.outputs.kind, crate::outputs_ui::Kind::Image);
            let out = frame(&ctx, &mut a, size, vec![]);
            text_rect(&out, "Create output");
            click(&ctx, &mut a, size, text_rect(&out, "Close output").center());
            assert!(!a.optics.outputs.open);
            let out = frame(&ctx, &mut a, size, vec![]);
            click(&ctx, &mut a, size, text_rect(&out, "Record orbit").center());
            let rect = a.optics.dock_rect.unwrap();
            let start = rect.center();
            let end = start + egui::vec2(30., 10.);
            frame(
                &ctx,
                &mut a,
                size,
                vec![
                    egui::Event::PointerMoved(start),
                    egui::Event::PointerButton {
                        pos: start,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                    egui::Event::PointerMoved(end),
                    egui::Event::PointerButton {
                        pos: end,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
            assert!(a.optics.outputs.open);
            assert_eq!(a.optics.outputs.kind, crate::outputs_ui::Kind::Recorded);
            assert_eq!(a.optics.outputs.recorded.len(), 2);
            assert_ne!(
                a.optics.outputs.recorded[0].yaw,
                a.optics.outputs.recorded[1].yaw
            );
            a.optics.outputs.open = false;
            a.optics.assets.open = true;
            let library_path = std::env::temp_dir().join(format!(
                "gemcraft-library-ui-{}-{}.json",
                std::process::id(),
                size.x
            ));
            if library_path.exists() {
                fs::remove_file(&library_path).unwrap();
            }
            a.optics.assets.path = library_path.to_string_lossy().into_owned();
            for _ in 0..3 {
                frame(&ctx, &mut a, size, vec![]);
            }
            let out = frame(&ctx, &mut a, size, vec![]);
            click(
                &ctx,
                &mut a,
                size,
                text_rect(&out, "Add current material").center(),
            );
            assert_eq!(a.optics.assets.library.materials.len(), 1);
            let out = frame(&ctx, &mut a, size, vec![]);
            click(&ctx, &mut a, size, text_rect(&out, "Save library").center());
            assert_eq!(
                gemcraft::assets::Library::decode(&fs::read(&library_path).unwrap())
                    .unwrap()
                    .materials
                    .len(),
                1
            );
            let out = frame(&ctx, &mut a, size, vec![]);
            click(&ctx, &mut a, size, text_rect(&out, "Load library").center());
            assert_eq!(a.optics.assets.library.materials.len(), 1);
            fs::remove_file(library_path).unwrap();
            a.optics.assets.open = false;
            a.help = true;
            for _ in 0..3 {
                frame(&ctx, &mut a, size, vec![]);
            }
            let out = frame(&ctx, &mut a, size, vec![]);
            text_rect(&out, "Find in all topics");
            a.help = false;
            a.datavue.open = true;
            a.datavue.folder = std::env::current_dir()
                .unwrap()
                .join("tests/fixtures/datavue")
                .to_string_lossy()
                .into_owned();
            for _ in 0..3 {
                frame(&ctx, &mut a, size, vec![]);
            }
            let out = frame(&ctx, &mut a, size, vec![]);
            click(
                &ctx,
                &mut a,
                size,
                text_rect(&out, "Load collection").center(),
            );
            for _ in 0..50 {
                std::thread::sleep(std::time::Duration::from_millis(5));
                frame(&ctx, &mut a, size, vec![]);
            }
            let out = frame(&ctx, &mut a, size, vec![]);
            click(
                &ctx,
                &mut a,
                size,
                text_rect(&out, "Remember this collection folder").center(),
            );
            assert!(a.workspace.preferences.datavue_folder.is_some());
            let out = frame(&ctx, &mut a, size, vec![]);
            click(
                &ctx,
                &mut a,
                size,
                text_rect(&out, "01.001   Synthetic square").center(),
            );
            let out = frame(&ctx, &mut a, size, vec![]);
            click(
                &ctx,
                &mut a,
                size,
                text_rect(&out, "Open in import review").center(),
            );
            assert!(a.importing.open);
            for _ in 0..30 {
                std::thread::sleep(std::time::Duration::from_millis(5));
                a.import_tick(&ctx);
            }
            assert!(a.import_scene_document().is_some());
            a.importing.open = false;
            a.datavue.open = false;
            let out = frame(&ctx, &mut a, size, vec![]);
            click(&ctx, &mut a, size, text_rect(&out, "File").center());
            let out = frame(&ctx, &mut a, size, vec![]);
            click(
                &ctx,
                &mut a,
                size,
                text_rect(&out, "Print size chart PDF…").center(),
            );
            for _ in 0..3 {
                frame(&ctx, &mut a, size, vec![]);
            }
            assert!(a.printing.sizer);
            assert!(a.printing.diagnostics()["bytes"].as_u64().unwrap() > 100);
            assert_eq!(gemcraft::persistence::encode(&a.doc).unwrap(), source);
            a.printing.open = false;
            a.doc
                .commit(CutSpec {
                    angle: 0.,
                    offset: 0.3,
                    ..Default::default()
                })
                .unwrap();
            a.request_action(
                editing::Action::DataVue(
                    "fixture.asc".into(),
                    std::sync::Arc::new(
                        include_bytes!("../tests/fixtures/interchange/off_tooth.asc").to_vec(),
                    ),
                ),
                &ctx,
            );
            assert!(a.editing.pending_action.is_some());
            assert!(!a.importing.open);
        }
    }
    #[test]
    fn print_widgets_create_both_layouts_backup_cancel_and_preserve_native_state() {
        use gemcraft::printing::{self, Layout, Options};
        fn path_input(ctx: &egui::Context, app: &mut GemCraft, size: Vec2, path: &std::path::Path) {
            click(ctx, app, size, app.printing.filename_rect.unwrap().center());
            let modifiers = egui::Modifiers::CTRL | egui::Modifiers::COMMAND;
            frame_modifiers(
                ctx,
                app,
                size,
                vec![egui::Event::Key {
                    key: egui::Key::A,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers,
                }],
                modifiers,
            );
            frame(
                ctx,
                app,
                size,
                vec![egui::Event::Text(path.to_string_lossy().into_owned())],
            );
            frame(ctx, app, size, vec![]);
        }
        for size in [Vec2::new(1264., 680.), Vec2::new(5120., 1440.)] {
            let dir = std::env::temp_dir().join(format!(
                "gemcraft-print-ui-{}-{}",
                std::process::id(),
                size.x
            ));
            fs::create_dir_all(&dir).unwrap();
            let ctx = egui::Context::default();
            configure_ui(&ctx);
            let mut app = app();
            app.doc = gemcraft::optimizer::demo().working_copy();
            app.initialize_files();
            app.workspace.preferences.print_layout = Layout::Classic;
            for _ in 0..3 {
                frame(&ctx, &mut app, size, vec![]);
            }
            let source = gemcraft::persistence::encode(&app.doc).unwrap();
            let saved = app.editing.saved.clone();
            let optics = app.optics.settings.clone();
            let camera = serde_json::to_value(app.camera).unwrap();
            let pending = (
                app.angle_text.clone(),
                app.offset_text.clone(),
                app.index_text.clone(),
            );
            let out = frame(&ctx, &mut app, size, vec![]);
            click(&ctx, &mut app, size, text_rect(&out, "File").center());
            let out = frame(&ctx, &mut app, size, vec![]);
            click(&ctx, &mut app, size, text_rect(&out, "Print PDF…").center());
            for _ in 0..3 {
                frame(&ctx, &mut app, size, vec![]);
            }
            assert!(app.printing.open);
            assert_eq!(app.printing.layout, Layout::Classic);
            for layout in [Layout::Modern, Layout::Classic] {
                let out = frame(&ctx, &mut app, size, vec![]);
                click(
                    &ctx,
                    &mut app,
                    size,
                    text_rect(&out, layout.name()).center(),
                );
                for _ in 0..2 {
                    frame(&ctx, &mut app, size, vec![]);
                }
                let out = frame(&ctx, &mut app, size, vec![]);
                click(
                    &ctx,
                    &mut app,
                    size,
                    text_rect(&out, "Abbreviate facet annotations").center(),
                );
                assert_eq!(
                    app.printing.abbreviated_annotations,
                    layout == Layout::Modern
                );
                let path = dir.join(format!("{}.pdf", layout.name()));
                path_input(&ctx, &mut app, size, &path);
                let out = frame(&ctx, &mut app, size, vec![]);
                text_rect(&out, "Cancel");
                click(&ctx, &mut app, size, text_rect(&out, "Create PDF").center());
                assert_eq!(
                    fs::read(&path)
                        .unwrap_or_else(|e| panic!("{e}: {}", app.printing.diagnostics())),
                    printing::encode(
                        &app.doc,
                        Options {
                            layout,
                            ior: optics.ior as f64,
                            angle_decimals: 2,
                            abbreviated_annotations: app.printing.abbreviated_annotations,
                        }
                    )
                    .unwrap()
                    .bytes
                );
            }
            let out = frame(&ctx, &mut app, size, vec![]);
            text_rect(&out, "Open created PDF");
            let path = dir.join("Classic.pdf");
            fs::write(&path, b"old PDF").unwrap();
            let out = frame(&ctx, &mut app, size, vec![]);
            click(
                &ctx,
                &mut app,
                size,
                text_rect(&out, "Replace existing file (previous file becomes .bak)").center(),
            );
            let out = frame(&ctx, &mut app, size, vec![]);
            click(&ctx, &mut app, size, text_rect(&out, "Create PDF").center());
            let bak = gemcraft::persistence::backup_path(&path);
            assert_eq!(fs::read(&bak).unwrap(), b"old PDF");
            let absent = dir.join("cancelled.pdf");
            path_input(&ctx, &mut app, size, &absent);
            let out = frame(&ctx, &mut app, size, vec![]);
            click(&ctx, &mut app, size, text_rect(&out, "Cancel").center());
            assert!(!app.printing.open && !absent.exists());
            assert_eq!(gemcraft::persistence::encode(&app.doc).unwrap(), source);
            assert_eq!(app.editing.saved, saved);
            assert_eq!(app.optics.settings, optics);
            assert_eq!(serde_json::to_value(app.camera).unwrap(), camera);
            assert_eq!(
                (
                    app.angle_text.clone(),
                    app.offset_text.clone(),
                    app.index_text.clone()
                ),
                pending
            );
            assert!(!app.doc.can_undo() && !app.dirty());
            assert!(app.editing.path.is_none());
            assert_eq!(app.workspace.preferences.print_layout, Layout::Classic);
            for path in [dir.join("Modern.pdf"), path, bak] {
                fs::remove_file(path).unwrap();
            }
            fs::remove_dir(dir).unwrap();
        }
    }
    #[test]
    fn export_widgets_write_all_formats_and_preserve_native_state_at_both_sizes() {
        use gemcraft::exports::{self, Format};
        fn path_input(ctx: &egui::Context, app: &mut GemCraft, size: Vec2, path: &std::path::Path) {
            click(
                ctx,
                app,
                size,
                app.exporting.filename_rect.unwrap().center(),
            );
            frame_modifiers(
                ctx,
                app,
                size,
                vec![egui::Event::Key {
                    key: egui::Key::A,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::CTRL | egui::Modifiers::COMMAND,
                }],
                egui::Modifiers::CTRL | egui::Modifiers::COMMAND,
            );
            frame(
                ctx,
                app,
                size,
                vec![egui::Event::Text(path.to_string_lossy().into_owned())],
            );
            frame(ctx, app, size, vec![]);
        }
        fn choose(ctx: &egui::Context, app: &mut GemCraft, size: Vec2, format: Format) {
            if app.exporting.format != format {
                let out = frame(ctx, app, size, vec![]);
                click(
                    ctx,
                    app,
                    size,
                    text_rect(&out, app.exporting.format.name()).center(),
                );
                let out = frame(ctx, app, size, vec![]);
                click(ctx, app, size, text_rect(&out, format.name()).center());
            }
            for _ in 0..3 {
                frame(ctx, app, size, vec![]);
            }
        }
        for size in [Vec2::new(1264., 680.), Vec2::new(5120., 1440.)] {
            let dir = std::env::temp_dir().join(format!(
                "gemcraft-export-ui-{}-{}",
                std::process::id(),
                size.x
            ));
            std::fs::create_dir_all(&dir).unwrap();
            let ctx = egui::Context::default();
            let mut app = app();
            app.doc = gemcraft::optimizer::demo().working_copy();
            app.initialize_files();
            for _ in 0..3 {
                frame(&ctx, &mut app, size, vec![]);
            }
            let before = gemcraft::persistence::encode(&app.doc).unwrap();
            let saved = app.editing.saved.clone();
            let optics = app.optics.settings.clone();
            let camera = serde_json::to_value(app.camera).unwrap();
            let pending = (
                app.angle_text.clone(),
                app.offset_text.clone(),
                app.index_text.clone(),
            );
            let out = frame(&ctx, &mut app, size, vec![]);
            click(&ctx, &mut app, size, text_rect(&out, "File").center());
            let out = frame(&ctx, &mut app, size, vec![]);
            click(&ctx, &mut app, size, text_rect(&out, "Export…").center());
            for _ in 0..3 {
                frame(&ctx, &mut app, size, vec![]);
            }
            assert!(app.exporting.open);
            for format in Format::ALL {
                choose(&ctx, &mut app, size, format);
                let path = dir.join(format!("stone.{}", format.extension()));
                path_input(&ctx, &mut app, size, &path);
                let out = frame(&ctx, &mut app, size, vec![]);
                text_rect(&out, "Cancel");
                click(
                    &ctx,
                    &mut app,
                    size,
                    text_rect(&out, "Export file").center(),
                );
                assert!(
                    path.is_file(),
                    "Export was not written for {format:?}: {}",
                    app.exporting.diagnostics()
                );
                assert_eq!(
                    std::fs::read(&path).unwrap(),
                    exports::encode(&app.doc, format, optics.ior as f64)
                        .unwrap()
                        .bytes
                );
            }
            choose(&ctx, &mut app, size, Format::Obj);
            let path = dir.join("stone.obj");
            std::fs::write(&path, b"prior OBJ export").unwrap();
            path_input(&ctx, &mut app, size, &path);
            let out = frame(&ctx, &mut app, size, vec![]);
            click(
                &ctx,
                &mut app,
                size,
                text_rect(&out, "Replace existing file (previous file becomes .bak)").center(),
            );
            let out = frame(&ctx, &mut app, size, vec![]);
            click(
                &ctx,
                &mut app,
                size,
                text_rect(&out, "Export file").center(),
            );
            assert_eq!(
                std::fs::read(gemcraft::persistence::backup_path(&path)).unwrap(),
                b"prior OBJ export"
            );
            let absent = dir.join("cancelled.obj");
            path_input(&ctx, &mut app, size, &absent);
            let out = frame(&ctx, &mut app, size, vec![]);
            click(&ctx, &mut app, size, text_rect(&out, "Cancel").center());
            assert!(!app.exporting.open && !absent.exists());
            assert_eq!(gemcraft::persistence::encode(&app.doc).unwrap(), before);
            assert_eq!(app.editing.saved, saved);
            assert_eq!(app.optics.settings, optics);
            assert_eq!(serde_json::to_value(app.camera).unwrap(), camera);
            assert_eq!(
                (
                    app.angle_text.clone(),
                    app.offset_text.clone(),
                    app.index_text.clone()
                ),
                pending
            );
            assert!(!app.doc.can_undo() && !app.dirty());
            assert!(app.editing.path.is_none());
            for format in Format::ALL {
                std::fs::remove_file(dir.join(format!("stone.{}", format.extension()))).unwrap();
            }
            std::fs::remove_file(dir.join("stone.obj.bak")).unwrap();
            std::fs::remove_dir(dir).unwrap();
        }
    }
    #[test]
    fn cutting_assistant_navigation_and_camera_preserve_authoring_at_both_sizes() {
        for size in [Vec2::new(1264., 680.), Vec2::new(5120., 1440.)] {
            let ctx = egui::Context::default();
            let mut app = app();
            app.doc = gemcraft::optimizer::demo().working_copy();
            for _ in 0..3 {
                frame(&ctx, &mut app, size, vec![]);
            }
            let bytes = gemcraft::persistence::encode(&app.doc).unwrap();
            let settings = app.optics.settings.clone();
            let camera = serde_json::to_value(app.camera).unwrap();
            let pending = (
                app.angle_text.clone(),
                app.offset_text.clone(),
                app.index_text.clone(),
            );
            let out = frame(&ctx, &mut app, size, vec![]);
            click(&ctx, &mut app, size, text_rect(&out, "Tools").center());
            let out = frame(&ctx, &mut app, size, vec![]);
            click(
                &ctx,
                &mut app,
                size,
                text_rect(&out, "Cutting Assistant…").center(),
            );
            for _ in 0..3 {
                frame(&ctx, &mut app, size, vec![]);
            }
            assert!(app.cutting_assistant.open);
            assert_eq!(app.cutting_assistant.diagnostics()["count"], 0);
            let out = frame(&ctx, &mut app, size, vec![]);
            text_rect(&out, "Close");
            click(&ctx, &mut app, size, text_rect(&out, "Next Facet").center());
            assert_eq!(app.cutting_assistant.diagnostics()["count"], 1);
            let before = app.cutting_assistant.diagnostics()["camera"].clone();
            let start = app.cutting_assistant.canvas.unwrap().center();
            let end = start + egui::vec2(40., 20.);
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
                    egui::Event::PointerMoved(end),
                    egui::Event::PointerButton {
                        pos: end,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
            assert_ne!(app.cutting_assistant.diagnostics()["camera"], before);
            frame(
                &ctx,
                &mut app,
                size,
                vec![
                    egui::Event::PointerMoved(start),
                    egui::Event::MouseWheel {
                        phase: egui::TouchPhase::Move,
                        unit: egui::MouseWheelUnit::Point,
                        delta: egui::vec2(0., 100.),
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
            assert!(
                app.cutting_assistant.diagnostics()["camera"]["zoom"]
                    .as_f64()
                    .unwrap()
                    > 1.
            );
            for (label, count) in [
                ("Next Tier", 8),
                ("Next Tier", 16),
                ("Prev. Tier", 8),
                ("Prev. Facet", 7),
                ("Begin", 0),
                ("End", 25),
                ("Prev. Facet", 25),
            ] {
                let out = frame(&ctx, &mut app, size, vec![]);
                click(&ctx, &mut app, size, text_rect(&out, label).center());
                assert_eq!(app.cutting_assistant.diagnostics()["count"], count);
            }
            let first = app.doc.instruction_order[0];
            let pos = app.cutting_assistant.rows[&first].center();
            click(&ctx, &mut app, size, pos);
            assert_eq!(app.cutting_assistant.diagnostics()["count"], 8);
            let out = frame(&ctx, &mut app, size, vec![]);
            click(&ctx, &mut app, size, text_rect(&out, "Close").center());
            assert!(!app.cutting_assistant.open);
            assert_eq!(gemcraft::persistence::encode(&app.doc).unwrap(), bytes);
            assert_eq!(app.optics.settings, settings);
            assert_eq!(serde_json::to_value(app.camera).unwrap(), camera);
            assert_eq!(
                (
                    app.angle_text.clone(),
                    app.offset_text.clone(),
                    app.index_text.clone()
                ),
                pending
            );
            assert!(!app.doc.can_undo());
        }
    }
    #[test]
    fn cutting_assistant_drag_updates_only_saved_instruction_order_with_one_undo_step() {
        for size in [Vec2::new(1264., 680.), Vec2::new(5120., 1440.)] {
            let ctx = egui::Context::default();
            let mut app = app();
            app.doc = gemcraft::optimizer::demo().working_copy();
            app.cutting_assistant.open_from(&app.doc);
            for _ in 0..4 {
                frame(&ctx, &mut app, size, vec![]);
            }
            let order = app.doc.instruction_order.clone();
            let tiers = app.doc.tiers.clone();
            let bytes = gemcraft::persistence::encode(&app.doc).unwrap();
            let source = std::sync::Arc::new(bytes.clone());
            let volume = app.doc.solid.volume();
            let pending = (
                app.angle_text.clone(),
                app.offset_text.clone(),
                app.index_text.clone(),
            );
            let start = app.cutting_assistant.handles[&order[0]].center();
            let target = app.cutting_assistant.rows[&order[2]];
            let end = target.center() + egui::vec2(0., target.height() * 0.3);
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
            frame(&ctx, &mut app, size, vec![egui::Event::PointerMoved(end)]);
            frame(&ctx, &mut app, size, vec![]);
            assert!(
                egui::DragAndDrop::has_any_payload(&ctx),
                "Drag payload was not started: {start:?} -> {end:?}"
            );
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
            frame(&ctx, &mut app, size, vec![]);
            let expected = vec![order[1], order[2], order[0], order[3]];
            assert_eq!(app.doc.instruction_order, expected);
            assert_eq!(app.doc.tiers, tiers);
            assert_eq!(app.doc.solid.volume(), volume);
            assert!(app.doc.can_undo() && app.dirty());
            assert_eq!(
                (
                    app.angle_text.clone(),
                    app.offset_text.clone(),
                    app.index_text.clone()
                ),
                pending
            );
            assert_eq!(app.cutting_assistant.diagnostics()["count"], 0);
            app.apply_instruction_reorder(crate::cutting_assistant_ui::Reorder {
                order: order.clone(),
                source,
            });
            assert_eq!(
                app.doc.instruction_order, expected,
                "Reject stale source payload"
            );
            assert_eq!(
                gemcraft::persistence::decode(&gemcraft::persistence::encode(&app.doc).unwrap())
                    .unwrap()
                    .instruction_order,
                expected
            );
            assert!(app.doc.undo());
            assert_eq!(gemcraft::persistence::encode(&app.doc).unwrap(), bytes);
            assert!(!app.doc.can_undo());
            assert!(app.doc.redo());
            assert_eq!(app.doc.instruction_order, expected);
            app.editing.pick = Some(editing::Pick::Vertex);
            app.apply_instruction_reorder(crate::cutting_assistant_ui::Reorder {
                order: order.clone(),
                source: std::sync::Arc::new(gemcraft::persistence::encode(&app.doc).unwrap()),
            });
            assert_eq!(
                app.doc.instruction_order, expected,
                "An active meet pick blocks reorder"
            );
            app.editing.pick = None;
            let mut a = app.doc.authoring();
            for tier in &mut a.tiers {
                tier.instructions = "Long cutting note\n".repeat(40);
            }
            app.doc = Document::from_authoring(a).unwrap();
            for _ in 0..3 {
                frame(&ctx, &mut app, size, vec![]);
            }
            let id = app.doc.instruction_order[0];
            let rect = app.cutting_assistant.rows[&id];
            let unchanged = gemcraft::persistence::encode(&app.doc).unwrap();
            frame(
                &ctx,
                &mut app,
                size,
                vec![
                    egui::Event::PointerMoved(rect.min + egui::vec2(100., 10.)),
                    egui::Event::MouseWheel {
                        phase: egui::TouchPhase::Move,
                        unit: egui::MouseWheelUnit::Point,
                        delta: egui::vec2(0., -500.),
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
            for _ in 0..10 {
                frame(&ctx, &mut app, size, vec![]);
            }
            assert!(
                app.cutting_assistant.rows[&id].top() < rect.top() - 10.,
                "Long instruction lists must scroll"
            );
            assert_eq!(gemcraft::persistence::encode(&app.doc).unwrap(), unchanged);
        }
    }
    #[test]
    fn size_yield_widgets_link_dimensions_mass_and_sg_without_mutating_the_workspace() {
        fn replace(ctx: &egui::Context, app: &mut GemCraft, size: Vec2, field: &str, value: &str) {
            let pos = app.size_yield.fields[field].center();
            click(ctx, app, size, pos);
            frame_modifiers(
                ctx,
                app,
                size,
                vec![egui::Event::Key {
                    key: egui::Key::A,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::CTRL,
                }],
                egui::Modifiers::CTRL,
            );
            frame(
                ctx,
                app,
                size,
                vec![
                    egui::Event::Text(value.into()),
                    egui::Event::Key {
                        key: egui::Key::Enter,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
            frame(ctx, app, size, vec![]);
        }
        for size in [Vec2::new(1264., 680.), Vec2::new(5120., 1440.)] {
            let ctx = egui::Context::default();
            let mut app = app();
            app.doc = gemcraft::optimizer::demo().working_copy();
            app.stone = gemcraft::material::GemMaterial::preset(0, [255; 3]).unwrap();
            for _ in 0..3 {
                frame(&ctx, &mut app, size, vec![]);
            }
            let bytes = gemcraft::persistence::encode(&app.doc).unwrap();
            let settings = app.optics.settings.clone();
            let camera = serde_json::to_value(app.camera).unwrap();
            let pending = (
                app.angle_text.clone(),
                app.offset_text.clone(),
                app.index_text.clone(),
            );
            let out = frame(&ctx, &mut app, size, vec![]);
            click(&ctx, &mut app, size, text_rect(&out, "Tools").center());
            let out = frame(&ctx, &mut app, size, vec![]);
            click(
                &ctx,
                &mut app,
                size,
                text_rect(&out, "Size / Yield Calculator…").center(),
            );
            for _ in 0..3 {
                frame(&ctx, &mut app, size, vec![]);
            }
            assert!(app.size_yield.open);
            let out = frame(&ctx, &mut app, size, vec![]);
            text_rect(&out, "Weight");
            text_rect(&out, "Specific gravity");
            text_rect(&out, "Close");
            replace(&ctx, &mut app, size, "Width", "16");
            let doubled = app.size_yield.diagnostics()["values"].clone();
            assert_eq!(doubled["width"], 16.);
            assert_eq!(doubled["length"], 16.);
            app.stone = gemcraft::material::GemMaterial::preset(1, app.stone.color).unwrap();
            frame(&ctx, &mut app, size, vec![]);
            let preset = app.size_yield.diagnostics()["values"].clone();
            assert_eq!(preset["width"], 16.);
            assert_eq!(preset["sg"], 2.76);
            assert!(
                (preset["weight_ct"].as_f64().unwrap() / doubled["weight_ct"].as_f64().unwrap()
                    - 2.76 / 2.65)
                    .abs()
                    < 1e-10
            );
            app.stone.specific_gravity = Some(3.1);
            app.stone.custom_sg = true;
            frame(&ctx, &mut app, size, vec![]);
            assert_eq!(app.size_yield.diagnostics()["values"]["sg"], 3.1);
            let target = app.size_yield.diagnostics()["values"]["weight_ct"]
                .as_f64()
                .unwrap()
                / 8.;
            replace(&ctx, &mut app, size, "Weight", &target.to_string());
            assert!(
                (app.size_yield.diagnostics()["values"]["width"]
                    .as_f64()
                    .unwrap()
                    - 8.)
                    .abs()
                    < 1e-8
            );
            let out = frame(&ctx, &mut app, size, vec![]);
            click(&ctx, &mut app, size, text_rect(&out, "%W").center());
            let out = frame(&ctx, &mut app, size, vec![]);
            click(&ctx, &mut app, size, text_rect(&out, "mm").center());
            for _ in 0..2 {
                frame(&ctx, &mut app, size, vec![]);
            }
            assert_eq!(app.size_yield.diagnostics()["girdle_unit"], "mm");
            let old_g = app.size_yield.diagnostics()["values"]["components"]["girdle"]
                .as_f64()
                .unwrap();
            replace(&ctx, &mut app, size, "Girdle", &(old_g * 1.25).to_string());
            assert!(
                (app.size_yield.diagnostics()["values"]["width"]
                    .as_f64()
                    .unwrap()
                    - 10.)
                    .abs()
                    < 1e-7
            );
            let out = frame(&ctx, &mut app, size, vec![]);
            click(
                &ctx,
                &mut app,
                size,
                text_rect(&out, "Use design size").center(),
            );
            assert_eq!(app.size_yield.diagnostics()["values"]["width"], 8.);
            assert_eq!(app.size_yield.diagnostics()["values"]["sg"], 3.1);
            let out = frame(&ctx, &mut app, size, vec![]);
            click(&ctx, &mut app, size, text_rect(&out, "Close").center());
            assert!(!app.size_yield.open);
            assert_ne!(gemcraft::persistence::encode(&app.doc).unwrap(), bytes);
            assert_eq!(app.doc.solid, gemcraft::optimizer::demo().solid);
            assert_eq!(app.doc.material(), app.stone);
            let mut expected = settings;
            app.stone.apply_optics(&mut expected);
            assert_eq!(app.optics.settings, expected);
            assert_eq!(serde_json::to_value(app.camera).unwrap(), camera);
            assert_eq!(
                (
                    app.angle_text.clone(),
                    app.offset_text.clone(),
                    app.index_text.clone()
                ),
                pending
            );
            assert!(app.doc.can_undo());
        }
    }
    #[test]
    fn background_light_guide_keeps_the_default_view_clear_and_appears_when_orbiting() {
        for size in [Vec2::new(1264., 680.), Vec2::new(5120., 1440.)] {
            let ctx = egui::Context::default();
            let mut a = app();
            a.doc = gemcraft::optimizer::demo().working_copy();
            a.optics.expanded = true;
            a.sync_material();
            let source = gemcraft::optimizer::source_key(&a.doc);
            for _ in 0..3 {
                frame(&ctx, &mut a, size, vec![]);
            }
            assert_eq!(a.optics.light_guide.diagnostics()["shown"], false);
            assert!(a.optics.light_guide.handle.is_none());
            let light = a.optics.settings.clone();
            let camera = a.optics.diagnostics()["camera"].clone();
            let start = a.optics.light_guide.rect.unwrap().center();
            let event = |pos, pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            frame(
                &ctx,
                &mut a,
                size,
                vec![egui::Event::PointerMoved(start), event(start, true)],
            );
            frame(
                &ctx,
                &mut a,
                size,
                vec![event(start + egui::vec2(70., -220.), false)],
            );
            assert_ne!(a.optics.diagnostics()["camera"], camera);
            assert_eq!(a.optics.light_guide.diagnostics()["shown"], true);
            assert_eq!(a.optics.settings, light);
            assert_eq!(gemcraft::optimizer::source_key(&a.doc), source);
            assert!(!a.doc.can_undo());
        }
    }
    #[test]
    fn light_guide_drags_change_main_lighting_without_camera_geometry_or_history_changes() {
        for size in [Vec2::new(1264., 680.), Vec2::new(5120., 1440.)] {
            for expanded in [false, true] {
                let ctx = egui::Context::default();
                let mut a = app();
                a.doc = gemcraft::optimizer::demo().working_copy();
                a.optics.expanded = expanded;
                a.optics.settings.light_azimuth = 30.;
                a.optics.settings.light_elevation = -30.;
                a.sync_material();
                let source = gemcraft::optimizer::source_key(&a.doc);
                let pending = a.spec;
                let cut_camera = serde_json::to_value(a.camera).unwrap();
                for _ in 0..3 {
                    frame(&ctx, &mut a, size, vec![]);
                }
                let camera = a.optics.diagnostics()["camera"].clone();
                let original = a.optics.settings.clone();
                let start = a
                    .optics
                    .light_guide
                    .grab_point
                    .expect("visible background lamp");
                let event = |pos, pressed| egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                };
                frame(
                    &ctx,
                    &mut a,
                    size,
                    vec![egui::Event::PointerMoved(start), event(start, true)],
                );
                frame(
                    &ctx,
                    &mut a,
                    size,
                    vec![egui::Event::PointerMoved(start + egui::vec2(35., 10.))],
                );
                let end = egui::pos2(-180., -50.);
                frame(
                    &ctx,
                    &mut a,
                    size,
                    vec![egui::Event::PointerGone, egui::Event::PointerMoved(end)],
                );
                frame(&ctx, &mut a, size, vec![event(end, false)]);
                assert_ne!(
                    a.optics.settings.light_direction(),
                    original.light_direction()
                );
                assert!(a.optics.settings.validate().is_ok());
                assert_eq!(a.optics.diagnostics()["camera"], camera);
                let light = a.optics.settings.clone();
                frame(
                    &ctx,
                    &mut a,
                    size,
                    vec![egui::Event::PointerMoved(end - egui::vec2(100., 100.))],
                );
                assert_eq!(a.optics.settings, light);
                assert_eq!(gemcraft::optimizer::source_key(&a.doc), source);
                assert_eq!(a.spec, pending);
                assert_eq!(serde_json::to_value(a.camera).unwrap(), cut_camera);
                assert!(!a.doc.can_undo());
                let rect = a.optics.light_guide.rect.unwrap();
                let start = egui::pos2(rect.left() + 5., rect.bottom() - 5.);
                frame(
                    &ctx,
                    &mut a,
                    size,
                    vec![egui::Event::PointerMoved(start), event(start, true)],
                );
                frame(
                    &ctx,
                    &mut a,
                    size,
                    vec![event(start + egui::vec2(25., -10.), false)],
                );
                assert_ne!(a.optics.diagnostics()["camera"], camera);
                assert_eq!(a.optics.settings, light);
            }
        }
    }
    #[test]
    fn light_guide_in_detached_optimizer_moves_the_shared_light_and_keeps_the_result() {
        let size = Vec2::new(1264., 680.);
        let ctx = egui::Context::default();
        let host = crate::test_viewport::Host::install(&ctx, Vec2::new(1600., 1000.));
        let mut a = app();
        a.doc = gemcraft::optimizer::demo().working_copy();
        a.sync_material();
        a.optics.settings.light_azimuth = 90.;
        a.optics.settings.light_elevation = -53.13;
        let appearance = a.optics.settings.clone();
        a.auto_optimizer.open_from(&appearance);
        a.auto_optimizer.seed_review(&a.doc);
        for _ in 0..3 {
            frame(&ctx, &mut a, size, vec![]);
        }
        let before = a.auto_optimizer.diagnostics();
        let source = gemcraft::optimizer::source_key(&a.doc);
        let p = before["preview"]["light_guide"]["grab_point"]
            .as_array()
            .unwrap();
        let start = egui::pos2(p[0].as_f64().unwrap() as f32, p[1].as_f64().unwrap() as f32);
        let event = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        *host.events.borrow_mut() = vec![egui::Event::PointerMoved(start), event(start, true)];
        frame(&ctx, &mut a, size, vec![]);
        *host.events.borrow_mut() = vec![egui::Event::PointerMoved(start + egui::vec2(70., -20.))];
        frame(&ctx, &mut a, size, vec![]);
        *host.events.borrow_mut() = vec![event(start + egui::vec2(70., -20.), false)];
        frame(&ctx, &mut a, size, vec![]);
        for _ in 0..3 {
            frame(&ctx, &mut a, size, vec![]);
        }
        let after = a.auto_optimizer.diagnostics();
        assert_ne!(
            before["preview"]["light_azimuth"],
            after["preview"]["light_azimuth"]
        );
        assert_eq!(before["preview"]["camera"], after["preview"]["camera"]);
        assert_eq!(before["suggestion"], after["suggestion"]);
        // Lighting is shared: the main render follows the light moved here,
        // while the material stays the main strip's.
        assert_eq!(
            after["preview"]["light_azimuth"],
            serde_json::json!(a.optics.settings.light_azimuth)
        );
        assert_ne!(a.optics.settings.light_azimuth, appearance.light_azimuth);
        assert_eq!(a.optics.settings.ior, appearance.ior);
        assert_eq!(
            a.optics.settings.stone_color_srgb,
            appearance.stone_color_srgb
        );
        assert_eq!(gemcraft::optimizer::source_key(&a.doc), source);
        assert!(!a.doc.can_undo());
    }
    #[test]
    fn optimizer_native_viewport_resizes_independently_and_preview_controls_preserve_suggestion() {
        let size = Vec2::new(1264., 680.);
        let ctx = egui::Context::default();
        let host = crate::test_viewport::Host::install(&ctx, Vec2::new(1400., 950.));
        let mut a = app();
        a.doc = gemcraft::optimizer::demo().working_copy();
        a.sync_material();
        let source = gemcraft::optimizer::source_key(&a.doc);
        let appearance = a.optics.settings.clone();
        a.auto_optimizer.open_from(&appearance);
        a.auto_optimizer.seed_review(&a.doc);
        for _ in 0..4 {
            frame(&ctx, &mut a, size, vec![]);
        }
        assert_eq!(a.auto_optimizer.diagnostics()["native_viewport"], true);
        let builder = host.builder.borrow().clone().unwrap();
        assert_eq!(builder.resizable, Some(true));
        assert_eq!(builder.maximize_button, Some(true));
        assert!(builder.max_inner_size.is_none());
        let old = a.auto_optimizer.preview_rect.unwrap();
        host.size.set(Vec2::new(2200., 1200.));
        for _ in 0..3 {
            frame(&ctx, &mut a, size, vec![]);
        }
        let bigger = a.auto_optimizer.preview_rect.unwrap();
        assert!(bigger.width() > old.width() + 500. && bigger.height() > old.height() + 150.);
        assert!(bigger.right() > size.x && bigger.bottom() > size.y);
        let mut child = host.output.borrow_mut().take().unwrap();
        child.textures_delta.clear();
        text_rect(&child, "Angle and depth changes");
        assert!(child.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text().starts_with("Angle ") && t.galley.text().contains(" to "))));
        assert!(
            !child
                .shapes
                .iter()
                .any(|s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text().contains('→')))
        );
        let fire = text_rect(&child, "Spotlights for fire").center();
        let input = |pos, pressed| {
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ]
        };
        *host.events.borrow_mut() = input(fire, true);
        frame(&ctx, &mut a, size, vec![]);
        *host.events.borrow_mut() = input(fire, false);
        frame(&ctx, &mut a, size, vec![]);
        // A preset chosen in the tool is the shared lighting.
        assert_eq!(
            crate::optical_ui::LightingPreset::current(&a.optics.settings),
            Some(crate::optical_ui::LightingPreset::Fire)
        );
        let rect = a.auto_optimizer.appearance_rects[2].unwrap();
        let start = egui::pos2(rect.left() + 10., rect.center().y);
        let end = start + egui::vec2(70., 0.);
        *host.events.borrow_mut() = input(start, true);
        frame(&ctx, &mut a, size, vec![]);
        *host.events.borrow_mut() = vec![egui::Event::PointerMoved(end)];
        frame(&ctx, &mut a, size, vec![]);
        *host.events.borrow_mut() = input(end, false);
        frame(&ctx, &mut a, size, vec![]);
        assert_ne!(
            a.auto_optimizer.diagnostics()["preview"]["light_azimuth"],
            appearance.light_azimuth
        );
        for _ in 0..3 {
            frame(&ctx, &mut a, size, vec![]);
        }
        assert_eq!(
            a.auto_optimizer.diagnostics()["suggestion"]["improved"],
            true
        );
        assert_ne!(a.optics.settings.light_azimuth, appearance.light_azimuth);
        assert_eq!(a.optics.settings.ior, appearance.ior);
        assert_eq!(gemcraft::optimizer::source_key(&a.doc), source);
        assert!(!a.doc.can_undo());
        host.close.set(true);
        frame(&ctx, &mut a, size, vec![]);
        assert!(!a.auto_optimizer.open);
        assert_eq!(gemcraft::optimizer::source_key(&a.doc), source);
        assert!(!a.doc.can_undo());
    }
    #[test]
    fn auto_optimizer_review_buttons_reject_apply_and_manual_handoff_at_both_sizes() {
        for size in [Vec2::new(1264., 680.), Vec2::new(5120., 1440.)] {
            for choice in ["reject", "apply", "manual"] {
                let ctx = egui::Context::default();
                let mut app = app();
                app.doc = gemcraft::optimizer::demo().working_copy();
                let key = gemcraft::optimizer::source_key(&app.doc);
                let pending = app.spec;
                let optics = app.optics.settings.clone();
                let camera = serde_json::to_value(app.camera).unwrap();
                let out = frame(&ctx, &mut app, size, vec![]);
                click(&ctx, &mut app, size, text_rect(&out, "Tools").center());
                let out = frame(&ctx, &mut app, size, vec![]);
                click(
                    &ctx,
                    &mut app,
                    size,
                    text_rect(&out, "Optimize for…").center(),
                );
                assert!(app.auto_optimizer.open);
                app.auto_optimizer.seed_review(&app.doc);
                for _ in 0..3 {
                    frame(&ctx, &mut app, size, vec![]);
                }
                let rect = match choice {
                    "apply" => app.auto_optimizer.apply_rect,
                    "manual" => app.auto_optimizer.manual_rect,
                    _ => app.auto_optimizer.reject_rect,
                }
                .unwrap();
                assert!(egui::Rect::from_min_size(egui::Pos2::ZERO, size).contains_rect(rect));
                click(&ctx, &mut app, size, rect.center());
                assert!(!app.auto_optimizer.open);
                if choice == "manual" {
                    assert!(app.optimizer.open);
                    assert_eq!(gemcraft::optimizer::source_key(&app.doc), key);
                    assert_eq!(app.spec, pending);
                    for _ in 0..3 {
                        frame(&ctx, &mut app, size, vec![]);
                    }
                    let out = frame(&ctx, &mut app, size, vec![]);
                    click(
                        &ctx,
                        &mut app,
                        size,
                        text_rect(&out, "Apply candidate").center(),
                    );
                }
                if choice == "reject" {
                    assert_eq!(gemcraft::optimizer::source_key(&app.doc), key);
                    assert_eq!(app.spec, pending);
                    assert!(!app.doc.can_undo());
                } else {
                    assert_ne!(gemcraft::optimizer::source_key(&app.doc), key);
                    assert!(app.doc.can_undo());
                    app.undo();
                    assert_eq!(gemcraft::optimizer::source_key(&app.doc), key);
                    assert!(!app.doc.can_undo());
                }
                assert_eq!(app.optics.settings, optics);
                assert_eq!(serde_json::to_value(app.camera).unwrap(), camera);
            }
        }
    }
    #[test]
    fn optimizer_preparation_review_opens_exact_tier_draft_and_requires_explicit_apply() {
        for size in [Vec2::new(1264., 680.), Vec2::new(5120., 1440.)] {
            for manual in [false, true] {
                let ctx = egui::Context::default();
                let mut a = app();
                let mut authored = gemcraft::optimizer::demo().authoring();
                authored.tiers[2].spec.index = 6;
                for f in &mut authored.tiers[2].facets {
                    f.tooth = (f.tooth + 6) % 96;
                }
                a.doc = Document::from_authoring(authored).unwrap().working_copy();
                a.sync_material();
                let before = gemcraft::optimizer::source_key(&a.doc);
                let optics = a.optics.settings.clone();
                if manual {
                    a.optimizer.open_from(&optics, &a.tilt);
                } else {
                    a.auto_optimizer.open_from(&optics);
                }
                for _ in 0..3 {
                    frame(&ctx, &mut a, size, vec![]);
                }
                let r = if manual {
                    a.optimizer.preparation.find_rect
                } else {
                    a.auto_optimizer.preparation.find_rect
                }
                .unwrap();
                click(&ctx, &mut a, size, r.center());
                for _ in 0..200 {
                    frame(&ctx, &mut a, size, vec![]);
                    let d = if manual {
                        a.optimizer.preparation.diagnostics()
                    } else {
                        a.auto_optimizer.preparation.diagnostics()
                    };
                    if d["running"] == false && d["edits"].as_array().is_some_and(|v| !v.is_empty())
                    {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(2));
                }
                // The results scroll themselves into view: one frame to request
                // the scroll and one to lay out at the new offset.
                for _ in 0..2 {
                    frame(&ctx, &mut a, size, vec![]);
                }
                let r = if manual {
                    a.optimizer.preparation.review_rect
                } else {
                    a.auto_optimizer.preparation.review_rect
                }
                .expect("verified review button");
                assert!(
                    egui::Rect::from_min_size(egui::Pos2::ZERO, size).contains_rect(r),
                    "review button {r:?} off screen at {size:?}, manual {manual}"
                );
                assert_eq!(gemcraft::optimizer::source_key(&a.doc), before);
                assert!(!a.doc.can_undo());
                click(&ctx, &mut a, size, r.center());
                assert!(!a.optimizer.open && !a.auto_optimizer.open);
                assert_eq!(a.editing.edit_id, Some(a.doc.tiers[2].id));
                assert!(a.editing.rotate_ids);
                frame(&ctx, &mut a, size, vec![]);
                let draft = a.editing.candidate.as_ref().expect("review draft");
                assert!(gemcraft::optimizer::girdle_band(draft).is_ok());
                let exact = draft.solid.clone();
                assert_eq!(gemcraft::optimizer::source_key(&a.doc), before);
                assert!(!a.doc.can_undo());
                a.apply_edit();
                assert_eq!(a.doc.solid, exact);
                assert!(gemcraft::optimizer::girdle_band(&a.doc).is_ok());
                a.undo();
                assert_eq!(gemcraft::optimizer::source_key(&a.doc), before);
                assert!(!a.doc.can_undo());
                assert_eq!(a.optics.settings, optics);
            }
        }
    }
    #[test]
    fn optimizer_preparation_rejects_a_stale_review_without_opening_an_edit() {
        let mut a = app();
        let mut authored = gemcraft::optimizer::demo().authoring();
        authored.tiers[2].spec.index = 6;
        for f in &mut authored.tiers[2].facets {
            f.tooth = (f.tooth + 6) % 96;
        }
        a.doc = Document::from_authoring(authored).unwrap().working_copy();
        let source = gemcraft::optimizer::source_key(&a.doc);
        let mut r = gemcraft::optimizer_readiness::search(
            &a.doc,
            &std::sync::atomic::AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
        let mut material = a.doc.material();
        material.ior = 1.8;
        a.doc.set_material(material, true).unwrap();
        let before = gemcraft::optimizer::source_key(&a.doc);
        a.review_optimizer_preparation(crate::optimizer_ready_ui::ReviewRequest {
            source,
            edit: r.edits.remove(0),
            verified: true,
        });
        assert!(a.editing.edit_id.is_none());
        assert_eq!(gemcraft::optimizer::source_key(&a.doc), before);
        assert!(a.status.contains("stale"));
    }
    #[test]
    fn optimizer_cancel_and_explicit_apply_are_isolated_and_undoable() {
        for size in [Vec2::new(1264., 680.), Vec2::new(5120., 1440.)] {
            let ctx = egui::Context::default();
            let mut app = app();
            app.doc = gemcraft::optimizer::demo().working_copy();
            let bytes = gemcraft::optimizer::source_key(&app.doc);
            let optics = app.optics.settings.clone();
            let camera = serde_json::to_value(app.camera).unwrap();
            let pending = app.spec;
            let out = frame(&ctx, &mut app, size, vec![]);
            click(&ctx, &mut app, size, text_rect(&out, "Tools").center());
            let out = frame(&ctx, &mut app, size, vec![]);
            click(
                &ctx,
                &mut app,
                size,
                text_rect(&out, "Manual Optimizer…").center(),
            );
            for _ in 0..3 {
                frame(&ctx, &mut app, size, vec![]);
            }
            assert!(app.optimizer.open);
            let out = frame(&ctx, &mut app, size, vec![]);
            click(&ctx, &mut app, size, text_rect(&out, "Cancel").center());
            assert!(!app.optimizer.open);
            assert_eq!(gemcraft::optimizer::source_key(&app.doc), bytes);
            assert_eq!(app.spec, pending);
            assert_eq!(serde_json::to_value(app.camera).unwrap(), camera);
            assert_eq!(app.optics.settings, optics);
            assert!(!app.doc.can_undo());
            let source = app.doc.working_copy();
            let draft = || {
                gemcraft::optimizer::candidate(
                    &source,
                    gemcraft::optimizer::Ratios {
                        pavilion: 0.9,
                        crown: 1.1,
                    },
                )
                .unwrap()
            };
            app.apply_optimizer(crate::optimizer_ui::ApplyCandidate {
                document: draft(),
                source: vec![],
            });
            assert_eq!(gemcraft::optimizer::source_key(&app.doc), bytes);
            let document = draft();
            let changed = gemcraft::optimizer::source_key(&document);
            app.apply_optimizer(crate::optimizer_ui::ApplyCandidate {
                document,
                source: bytes.clone(),
            });
            assert_eq!(gemcraft::optimizer::source_key(&app.doc), changed);
            assert_eq!(app.optics.settings, optics);
            app.undo();
            assert_eq!(gemcraft::optimizer::source_key(&app.doc), bytes);
            assert!(!app.doc.can_undo());
            app.redo();
            assert_eq!(gemcraft::optimizer::source_key(&app.doc), changed);
        }
    }
    #[test]
    fn optimizer_range_bars_follow_shared_material_at_both_sizes() {
        fn drag(ctx: &egui::Context, app: &mut GemCraft, size: Vec2, a: egui::Pos2, b: egui::Pos2) {
            frame(
                ctx,
                app,
                size,
                vec![
                    egui::Event::PointerMoved(a),
                    egui::Event::PointerButton {
                        pos: a,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
            frame(ctx, app, size, vec![egui::Event::PointerMoved(b)]);
            frame(
                ctx,
                app,
                size,
                vec![egui::Event::PointerButton {
                    pos: b,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                }],
            );
        }
        for size in [Vec2::new(1264., 680.), Vec2::new(5120., 1440.)] {
            let ctx = egui::Context::default();
            configure_ui(&ctx);
            let mut app = app();
            app.doc = gemcraft::optimizer::demo().working_copy();
            app.initialize_files();
            let source = gemcraft::persistence::encode(&app.doc).unwrap();
            let saved = app.editing.saved.clone();
            let optics = app.optics.settings.clone();
            let camera = serde_json::to_value(app.camera).unwrap();
            let pending = app.spec;
            app.optimizer.open_from(&optics, &app.tilt);
            for _ in 0..4 {
                frame(&ctx, &mut app, size, vec![]);
            }
            let out = frame(&ctx, &mut app, size, vec![]);
            text_rect(&out, "Pavilion range");
            text_rect(&out, "Crown range");
            let pt = app.optimizer.pavilion_bar.track.unwrap();
            let ct = app.optimizer.crown_bar.track.unwrap();
            for r in [pt, ct] {
                assert!(r.left() > 0. && r.right() < size.x && r.bottom() < size.y);
            }
            let pavilion = |v: f64| {
                egui::pos2(
                    pt.left() + ((v - 0.5) / 1.5) as f32 * pt.width(),
                    pt.center().y,
                )
            };
            let crown = |v: f64| {
                egui::pos2(
                    ct.center().x,
                    ct.bottom() - ((v - 0.5) / 1.5) as f32 * ct.height(),
                )
            };
            drag(&ctx, &mut app, size, pavilion(0.8), pavilion(0.9));
            assert_eq!(
                app.optimizer.diagnostics()["pavilion_range"],
                serde_json::json!([0.9, 1.2])
            );
            drag(&ctx, &mut app, size, pavilion(1.05), pavilion(1.15));
            let r = app.optimizer.diagnostics()["pavilion_range"].clone();
            assert!(
                (r[0].as_f64().unwrap() - 1.).abs() < 1e-6
                    && (r[1].as_f64().unwrap() - 1.3).abs() < 1e-6
            );
            drag(&ctx, &mut app, size, crown(1.2), crown(1.6));
            assert_eq!(
                app.optimizer.diagnostics()["crown_range"],
                serde_json::json!([0.8, 1.6])
            );
            drag(&ctx, &mut app, size, pavilion(1.), pavilion(1.8));
            let r = app.optimizer.diagnostics()["pavilion_range"].clone();
            assert!((r[1].as_f64().unwrap() - r[0].as_f64().unwrap() - 0.01).abs() < 1e-6);
            app.stone = gemcraft::material::GemMaterial::preset(7, app.stone.color).unwrap();
            frame(&ctx, &mut app, size, vec![]);
            assert_eq!(app.optimizer.diagnostics()["shared_ior"], 2.42f32);
            assert_eq!(app.optimizer.diagnostics()["material"], "Diamond");
            assert_eq!(app.optimizer.diagnostics()["ready_cells"], 0);
            app.stone.ior += 0.035;
            frame(&ctx, &mut app, size, vec![]);
            assert_eq!(app.optimizer.diagnostics()["shared_ior"], app.stone.ior);
            let out = frame(&ctx, &mut app, size, vec![]);
            click(&ctx, &mut app, size, text_rect(&out, "Cancel").center());
            assert_ne!(gemcraft::persistence::encode(&app.doc).unwrap(), source);
            assert_eq!(app.doc.solid, gemcraft::optimizer::demo().solid);
            assert_eq!(app.doc.material(), app.stone);
            assert_eq!(app.editing.saved, saved);
            let mut expected = optics;
            app.stone.apply_optics(&mut expected);
            assert_eq!(app.optics.settings, expected);
            assert_eq!(serde_json::to_value(app.camera).unwrap(), camera);
            assert_eq!(app.spec, pending);
            assert!(app.doc.can_undo() && app.dirty());
        }
    }
    #[test]
    fn tilt_tool_opens_and_controls_preserve_authoring_at_baseline_and_ultrawide() {
        for size in [Vec2::new(1264., 680.), Vec2::new(5120., 1440.)] {
            let ctx = egui::Context::default();
            let mut app = app();
            let bytes = gemcraft::persistence::encode(&app.doc).unwrap();
            let optics = app.optics.settings.clone();
            let camera = serde_json::to_value(app.camera).unwrap();
            let pending = (
                app.angle_text.clone(),
                app.offset_text.clone(),
                app.index_text.clone(),
            );
            let out = frame(&ctx, &mut app, size, vec![]);
            click(&ctx, &mut app, size, text_rect(&out, "Tools").center());
            let out = frame(&ctx, &mut app, size, vec![]);
            click(
                &ctx,
                &mut app,
                size,
                text_rect(&out, "Tilt Performance…").center(),
            );
            for _ in 0..3 {
                frame(&ctx, &mut app, size, vec![]);
            }
            assert!(app.tilt.open);
            let out = frame(&ctx, &mut app, size, vec![]);
            text_rect(&out, "Tilt X");
            text_rect(&out, "Tilt Y");
            text_rect(&out, "No authored table");
            click(
                &ctx,
                &mut app,
                size,
                text_rect(&out, "Table Values").center(),
            );
            assert_eq!(app.tilt.diagnostics()["table_values"], true);
            assert_eq!(gemcraft::persistence::encode(&app.doc).unwrap(), bytes);
            assert_eq!(app.optics.settings, optics);
            assert_eq!(serde_json::to_value(app.camera).unwrap(), camera);
            assert_eq!(
                (
                    app.angle_text.clone(),
                    app.offset_text.clone(),
                    app.index_text.clone()
                ),
                pending
            );
            assert!(!app.doc.can_undo());
        }
    }
    #[test]
    fn light_path_tools_fire_shortcuts_views_and_orbit_are_isolated_at_both_layouts() {
        for size in [Vec2::new(1264.0, 680.0), Vec2::new(5120.0, 1440.0)] {
            let ctx = egui::Context::default();
            let mut app = app();
            let bytes = gemcraft::persistence::encode(&app.doc).unwrap();
            let camera = serde_json::to_value(app.camera).unwrap();
            let pending = app.offset_text.clone();
            let optical = app.optics.diagnostics()["camera"].clone();
            let tooth = app.index_text.clone();
            let out = frame(&ctx, &mut app, size, vec![]);
            let pos = text_rect(&out, "Tools").center();
            click(&ctx, &mut app, size, pos);
            let out = frame(&ctx, &mut app, size, vec![]);
            let pos = text_rect(&out, "Light Path Viewer…").center();
            click(&ctx, &mut app, size, pos);
            for _ in 0..3 {
                frame(&ctx, &mut app, size, vec![]);
            }
            assert!(app.light_path.open);
            let out = frame(&ctx, &mut app, size, vec![]);
            let pos = text_rect(&out, "Fire Ray").center();
            click(&ctx, &mut app, size, pos);
            assert_eq!(app.light_path.diagnostics()["armed"], true);
            let center = app.light_path.canvas.unwrap().center();
            click(&ctx, &mut app, size, center);
            assert_eq!(app.light_path.diagnostics()["rays"], 1);
            assert_eq!(
                app.light_path.diagnostics()["armed"],
                false,
                "Placement is one-shot"
            );
            // Direct Ctrl-click bypasses arming and must not orbit either camera.
            for pressed in [true, false] {
                frame_modifiers(
                    &ctx,
                    &mut app,
                    size,
                    vec![
                        egui::Event::PointerMoved(center + egui::vec2(12., 0.)),
                        egui::Event::PointerButton {
                            pos: center + egui::vec2(12., 0.),
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::CTRL,
                        },
                    ],
                    egui::Modifiers::CTRL,
                );
            }
            assert_eq!(app.light_path.diagnostics()["rays"], 2);
            let before = app.light_path.diagnostics()["camera"].clone();
            let end = center + egui::vec2(60., 30.);
            frame(
                &ctx,
                &mut app,
                size,
                vec![
                    egui::Event::PointerMoved(center),
                    egui::Event::PointerButton {
                        pos: center,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
            frame(
                &ctx,
                &mut app,
                size,
                vec![
                    egui::Event::PointerMoved(end),
                    egui::Event::PointerButton {
                        pos: end,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
            assert_ne!(app.light_path.diagnostics()["camera"], before);
            for label in [
                "Front View",
                "Side View",
                "Top View",
                "Show transmission angle",
            ] {
                let out = frame(&ctx, &mut app, size, vec![]);
                let pos = text_rect(&out, label).center();
                click(&ctx, &mut app, size, pos);
            }
            assert_eq!(
                app.light_path.diagnostics()["show_transmission_angle"],
                true
            );
            frame_modifiers(
                &ctx,
                &mut app,
                size,
                vec![egui::Event::Key {
                    key: egui::Key::D,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::CTRL,
                }],
                egui::Modifiers::CTRL,
            );
            assert_eq!(app.light_path.diagnostics()["rays"], 0);
            assert_eq!(gemcraft::persistence::encode(&app.doc).unwrap(), bytes);
            assert!(!app.doc.can_undo());
            assert_eq!(app.offset_text, pending);
            assert_eq!(
                app.index_text, tooth,
                "Viewer input must not select a tooth underneath it"
            );
            assert_eq!(serde_json::to_value(app.camera).unwrap(), camera);
            assert_eq!(app.optics.diagnostics()["camera"], optical);
        }
    }
    #[test]
    fn persistent_render_dock_expands_and_settings_preserve_pending_cut_and_history() {
        for size in [Vec2::new(1264.0, 680.0), Vec2::new(5120.0, 1440.0)] {
            let ctx = egui::Context::default();
            let mut app = app();
            app.doc = gemcraft::persistence::decode(include_bytes!(
                "../assets/examples/Meetpoint Demo.gemcraft"
            ))
            .unwrap();
            app.offset_text = "2.0000".into();
            let before = gemcraft::persistence::encode(&app.doc).unwrap();
            let pending = app.offset_text.clone();
            for _ in 0..3 {
                frame(&ctx, &mut app, size, vec![]);
            }
            let out = frame(&ctx, &mut app, size, vec![]);
            text_rect(&out, "GEM RENDER");
            let dock = app.optics.dock_rect.unwrap();
            assert!(
                app.optics.settings_dock_rect.unwrap().top() >= dock.bottom(),
                "Settings icon belongs below the dock image"
            );
            assert!(
                dock.min.x >= size.x - 264.0 && dock.max.x <= size.x && dock.max.y < size.y - 32.0,
                "Dock must stay within the right panel: {dock:?}"
            );
            assert!(text_rect(&out, "CUT").bottom() < dock.top());
            assert!(text_rect(&out, "Save image…").bottom() < size.y - 32.0);
            assert!(text_rect(&out, "Record orbit").bottom() < size.y - 32.0);
            assert!(
                !out.shapes
                    .iter()
                    .any(|s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="Index")),
                "The redundant index field label must be absent"
            );
            let target = text_rect(&out, "Expand").center();
            click(&ctx, &mut app, size, target);
            assert!(app.optics.expanded);
            for _ in 0..2 {
                frame(&ctx, &mut app, size, vec![]);
            }
            let out = frame(&ctx, &mut app, size, vec![]);
            text_rect(&out, "GEM RENDER");
            let target = app.optics.settings_dock_rect.unwrap().center();
            click(&ctx, &mut app, size, target);
            assert!(app.optics.settings_open);
            for _ in 0..2 {
                frame(&ctx, &mut app, size, vec![]);
            }
            let out = frame(&ctx, &mut app, size, vec![]);
            text_rect(&out, "Quality and speed");
            let target = text_rect(&out, "Quality and speed").center();
            click(&ctx, &mut app, size, target);
            for _ in 0..3 {
                frame(&ctx, &mut app, size, vec![]);
            }
            let out = frame(&ctx, &mut app, size, vec![]);
            let target = text_rect(&out, "Fast").center();
            click(&ctx, &mut app, size, target);
            assert_eq!(
                app.optics.quality,
                gemcraft::optical_gpu::RenderQuality::FAST
            );
            assert_eq!(gemcraft::persistence::encode(&app.doc).unwrap(), before);
            assert_eq!(app.offset_text, pending);
            assert!(!app.doc.can_undo());
            let out = frame(&ctx, &mut app, size, vec![]);
            assert!(
                app.optics.settings_open,
                "Settings must stay open after choosing a quality preset"
            );
            let target = text_rect(&out, "Done").center();
            click(&ctx, &mut app, size, target);
            assert!(!app.optics.settings_open);
            let out = frame(&ctx, &mut app, size, vec![]);
            let target = text_rect(&out, "Return to dock").center();
            assert_eq!(
                ctx.layer_id_at(target).unwrap().order,
                egui::Order::Background,
                "Expanded render must remain in the main viewport after closing Settings"
            );
            let main_camera = app.camera;
            let optical_camera = app.optics.diagnostics()["camera"].clone();
            let start = target + egui::vec2(80.0, 150.0);
            let end = start + egui::vec2(25.0, 20.0);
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
                    egui::Event::PointerMoved(end),
                    egui::Event::PointerButton {
                        pos: end,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
            assert_eq!(app.camera.yaw, main_camera.yaw);
            assert_eq!(app.camera.elevation, main_camera.elevation);
            assert_ne!(
                app.optics.diagnostics()["camera"],
                optical_camera,
                "Dragging the expanded image should rotate only the optical camera"
            );
            let out = frame(&ctx, &mut app, size, vec![]);
            let target = text_rect(&out, "Return to dock").center();
            click(&ctx, &mut app, size, target);
            assert!(!app.optics.expanded);
            app.focus = true;
            frame(&ctx, &mut app, size, vec![]);
            let out = frame(&ctx, &mut app, size, vec![]);
            text_rect(&out, "GEM RENDER");
            assert_eq!(app.offset_text, pending);
            assert_eq!(gemcraft::persistence::encode(&app.doc).unwrap(), before);
            app.focus = false;
            app.optics.expanded = true;
            app.editing.pick = Some(editing::Pick::Vertex);
            frame(&ctx, &mut app, size, vec![]);
            let out = frame(&ctx, &mut app, size, vec![]);
            text_rect(&out, "REFERENCE GEOMETRY · PICK A MEET");
        }
    }
    #[test]
    fn selected_tier_actions_leave_room_for_the_cut_list_in_the_default_window() {
        let ctx = egui::Context::default();
        let size = Vec2::new(1264.0, 680.0);
        let mut app = app();
        for i in 0..8 {
            app.doc
                .commit(CutSpec {
                    angle: 0.,
                    offset: 0.9 - f64::from(i) * 0.1,
                    ..Default::default()
                })
                .unwrap();
        }
        app.selected = Some(0);
        for _ in 0..3 {
            frame(&ctx, &mut app, size, vec![]);
        }
        let out = frame(&ctx, &mut app, size, vec![]);
        let visible = out.shapes.iter().filter(|item| {
            matches!(&item.shape, egui::Shape::Text(text) if text.galley.text().contains("facets ·") && item.clip_rect.contains_rect(text.galley.rect.translate(text.pos.to_vec2())))
        }).count();
        assert!(visible >= 4, "Only {visible} fully visible tier rows");
        assert!(text_rect(&out, "Hide tier").bottom() < size.y - 32.0);
        let menu = text_rect(&out, "Tier actions").center();
        click(&ctx, &mut app, size, menu);
        let out = frame(&ctx, &mut app, size, vec![]);
        text_rect(&out, "Delete tier");
        text_rect(&out, "Make facet independent");
    }
    #[test]
    fn material_definitions_show_on_hover_and_native_properties_restore_in_ui() {
        let ctx = egui::Context::default();
        let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
        style.interaction.tooltip_delay = 0.;
        style.interaction.tooltip_grace_time = 0.;
        style.interaction.show_tooltips_only_when_still = false;
        ctx.set_style_of(egui::Theme::Dark, style);
        let size = Vec2::new(1264., 680.);
        let mut a = app();
        for _ in 0..3 {
            frame(&ctx, &mut a, size, vec![]);
        }
        for (rect, definition) in [
            (a.material_bar.ri_rect.unwrap(), "Refractive index (RI)"),
            (a.material_bar.dispersion_rect.unwrap(), "B–G dispersion"),
            (a.material_bar.sg_rect.unwrap(), "Specific gravity (SG)"),
        ] {
            frame(
                &ctx,
                &mut a,
                size,
                vec![egui::Event::PointerMoved(rect.center())],
            );
            for _ in 0..3 {
                frame(&ctx, &mut a, size, vec![]);
            }
            let out = frame(&ctx, &mut a, size, vec![]);
            assert!(out.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text().contains(definition))),"Missing hover definition {definition}");
        }
        let mut doc = gemcraft::optimizer::demo().working_copy();
        let mut material = gemcraft::material::GemMaterial::preset(7, [100, 150, 200]).unwrap();
        material.specific_gravity = Some(3.6);
        material.custom_sg = true;
        doc.set_material(material.clone(), true).unwrap();
        a.doc =
            gemcraft::persistence::decode(&gemcraft::persistence::encode(&doc).unwrap()).unwrap();
        for _ in 0..3 {
            frame(&ctx, &mut a, size, vec![]);
        }
        assert_eq!(a.stone, material);
        assert_eq!(a.optics.settings.ior, material.ior);
        assert_eq!(a.optics.settings.dispersion_bg, material.dispersion_bg);
        assert_eq!(a.optics.settings.stone_color_srgb, material.color);
        a.size_yield.open_from(&a.doc);
        frame(&ctx, &mut a, size, vec![]);
        assert_eq!(a.size_yield.diagnostics()["values"]["sg"], 3.6);
    }
    #[test]
    fn main_material_strip_and_custom_sg_feed_all_tools_at_both_sizes() {
        for size in [Vec2::new(1264., 680.), Vec2::new(5120., 1440.)] {
            let ctx = egui::Context::default();
            let mut a = app();
            a.doc = gemcraft::optimizer::demo().working_copy();
            let source = gemcraft::optimizer::source_key(&a.doc);
            let pending = a.spec;
            for _ in 0..3 {
                frame(&ctx, &mut a, size, vec![]);
            }
            for r in [
                a.material_bar.preset_rect,
                a.material_bar.ri_rect,
                a.material_bar.dispersion_rect,
                a.material_bar.color_rect,
                a.material_bar.sg_rect,
                a.material_bar.library_rect,
            ] {
                assert!(
                    egui::Rect::from_min_size(egui::Pos2::ZERO, size).contains_rect(r.unwrap())
                );
            }
            let p = a.material_bar.preset_rect.unwrap().center();
            click(&ctx, &mut a, size, p);
            let out = frame(&ctx, &mut a, size, vec![]);
            click(&ctx, &mut a, size, text_rect(&out, "Diamond").center());
            assert!(!a.optics.settings_open);
            assert_eq!(a.stone.ior, 2.42);
            assert_eq!(a.stone.dispersion_bg, 0.044);
            assert_eq!(a.stone.specific_gravity, Some(3.52));
            assert_eq!(a.optics.settings.ior, a.stone.ior);
            assert_eq!(a.optimizer.diagnostics()["shared_ior"], 2.42f32);
            assert_eq!(a.auto_optimizer.diagnostics()["shared_ior"], 2.42f32);
            let out = frame(&ctx, &mut a, size, vec![]);
            click(&ctx, &mut a, size, text_rect(&out, "Override").center());
            for _ in 0..2 {
                frame(&ctx, &mut a, size, vec![]);
            }
            let p = a.material_bar.sg_rect.unwrap().center();
            click(&ctx, &mut a, size, p);
            let modifiers = egui::Modifiers::CTRL | egui::Modifiers::COMMAND;
            frame_modifiers(
                &ctx,
                &mut a,
                size,
                vec![egui::Event::Key {
                    key: egui::Key::A,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers,
                }],
                modifiers,
            );
            frame(
                &ctx,
                &mut a,
                size,
                vec![
                    egui::Event::Text("3.6".into()),
                    egui::Event::Key {
                        key: egui::Key::Enter,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
            assert_eq!(a.stone.specific_gravity, Some(3.6));
            assert_eq!(a.optics.settings.ior, 2.42);
            a.size_yield.open_from(&a.doc);
            frame(&ctx, &mut a, size, vec![]);
            assert_eq!(a.size_yield.diagnostics()["values"]["sg"], 3.6);
            assert_ne!(gemcraft::optimizer::source_key(&a.doc), source);
            assert_eq!(a.doc.material(), a.stone);
            assert_eq!(a.doc.solid, gemcraft::optimizer::demo().solid);
            assert_eq!(a.spec, pending);
            assert!(a.doc.can_undo());
            a.size_yield.open = false;
            a.stone.name = "Long custom material "
                .repeat(6)
                .chars()
                .take(128)
                .collect();
            for _ in 0..3 {
                frame(&ctx, &mut a, size, vec![]);
            }
            for r in [
                a.material_bar.preset_rect,
                a.material_bar.library_rect,
                a.material_bar.sg_rect,
            ] {
                assert!(
                    egui::Rect::from_min_size(egui::Pos2::ZERO, size).contains_rect(r.unwrap())
                );
            }
        }
    }
    #[test]
    fn material_presets_custom_ri_and_stone_color_are_independent_of_lighting_and_design() {
        for size in [Vec2::new(1264.0, 680.0), Vec2::new(5120.0, 1440.0)] {
            let ctx = egui::Context::default();
            let mut app = app();
            let before = gemcraft::persistence::encode(&app.doc).unwrap();
            for _ in 0..3 {
                frame(&ctx, &mut app, size, vec![]);
            }
            let gear = app.optics.settings_dock_rect.unwrap();
            assert!(gear.bottom() < size.y - 25.0);
            click(&ctx, &mut app, size, gear.center());
            assert!(app.optics.settings_open);
            for _ in 0..3 {
                frame(&ctx, &mut app, size, vec![]);
            }
            let out = frame(&ctx, &mut app, size, vec![]);
            text_rect(&out, "Material");
            text_rect(&out, "Color");
            text_rect(&out, "Azimuth");
            text_rect(&out, "Elevation");
            text_rect(&out, "Intensity");
            for removed in [
                "Polished dielectric",
                "Absorption / mm (linear RGB)",
                "Radius °",
                "Exposure EV",
            ] {
                assert!(
                    !out.shapes.iter().any(
                        |s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()==removed)
                    )
                );
            }
            app.stone.color = [64, 128, 255];
            let light = (
                app.optics.settings.light_azimuth,
                app.optics.settings.light_elevation,
                app.optics.settings.light_color,
                app.optics.settings.light_intensity,
            );
            let target = text_rect(&out, "Corundum (ruby / sapphire)").center();
            click(&ctx, &mut app, size, target);
            for _ in 0..3 {
                frame(&ctx, &mut app, size, vec![]);
            }
            let out = frame(&ctx, &mut app, size, vec![]);
            let target = text_rect(&out, "Diamond").center();
            click(&ctx, &mut app, size, target);
            assert_eq!(app.optics.settings.ior, 2.42);
            assert_eq!(app.optics.settings.dispersion_bg, 0.044);
            assert!(app.optics.material.is_some());
            assert_eq!(app.optics.settings.stone_color_srgb, [64, 128, 255]);
            frame(&ctx, &mut app, size, vec![]);
            let start = app.material_bar.ri_rect.unwrap().center();
            let end = start + egui::vec2(40.0, 0.0);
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
            assert_ne!(
                app.optics.settings.ior, 2.42,
                "The numeric RI field must accept a custom adjustment"
            );
            assert!(
                app.optics.material.is_none(),
                "A custom RI must clear the preset label"
            );
            assert_eq!(
                light,
                (
                    app.optics.settings.light_azimuth,
                    app.optics.settings.light_elevation,
                    app.optics.settings.light_color,
                    app.optics.settings.light_intensity
                )
            );
            assert_ne!(gemcraft::persistence::encode(&app.doc).unwrap(), before);
            assert_eq!(app.doc.solid, gemcraft::geometry::Solid::cube());
            assert_eq!(app.doc.material(), app.stone);
            assert!(app.doc.can_undo());
        }
    }
    fn frame(
        ctx: &egui::Context,
        app: &mut GemCraft,
        size: Vec2,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        frame_modifiers(ctx, app, size, events, egui::Modifiers::NONE)
    }
    fn frame_modifiers(
        ctx: &egui::Context,
        app: &mut GemCraft,
        size: Vec2,
        mut events: Vec<egui::Event>,
        modifiers: egui::Modifiers,
    ) -> egui::FullOutput {
        configure_ui(ctx);
        events.insert(0, egui::Event::ModifiersChanged(modifiers));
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
    fn click(ctx: &egui::Context, app: &mut GemCraft, size: Vec2, pos: egui::Pos2) {
        frame(
            ctx,
            app,
            size,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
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
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
    }
    fn text_rect(output: &egui::FullOutput, text: &str) -> egui::Rect {
        output
            .shapes
            .iter()
            .find_map(|shape| {
                if let egui::Shape::Text(t) = &shape.shape
                    && t.galley.text() == text
                {
                    let rect = t.galley.rect.translate(t.pos.to_vec2());
                    assert!(
                        shape.clip_rect.contains_rect(rect),
                        "{text} clipped: {rect:?} vs {:?}",
                        shape.clip_rect
                    );
                    return Some(rect);
                }
                None
            })
            .unwrap_or_else(|| panic!("Missing visible text: {text}"))
    }
    #[test]
    fn display_rounding_does_not_change_authoritative_angle_or_depth() {
        let mut app = app();
        app.spec.angle = 43.123456789;
        app.spec.offset = 0.7123456789;
        app.sync_fields();
        let parsed = app.parse_fields().unwrap();
        assert_eq!(parsed.angle, app.spec.angle);
        assert_eq!(parsed.offset, app.spec.offset);
        app.angle_text = "44.01".into();
        app.offset_text = "3.5001".into();
        assert_eq!(app.parse_fields().unwrap().angle, 44.01);
        assert_eq!(app.parse_fields().unwrap().offset, 3.5001 / MM_PER_UNIT);
    }
    #[test]
    fn lap_is_visible_before_contact_follows_controls_and_can_be_hidden() {
        let ctx = egui::Context::default();
        let size = Vec2::new(1264.0, 680.0);
        let mut app = app();
        let before = app.doc.solid.clone();
        for _ in 0..3 {
            frame(&ctx, &mut app, size, vec![]);
        }
        let output = frame(&ctx, &mut app, size, vec![]);
        text_rect(&output, "Lap plane · Index 96 · 45.00° · 8.7500 mm");
        assert!(
            app.preview.is_none(),
            "A lap must show even before it touches the stone"
        );
        app.index_text = "24".into();
        app.angle_text = "60.00".into();
        app.offset_text = "5.0000".into();
        let output = frame(&ctx, &mut app, size, vec![]);
        text_rect(&output, "Lap plane · Index 24 · 60.00° · 5.0000 mm");
        assert!(app.preview.is_some());
        app.show_cutting_plane = false;
        let output = frame(&ctx, &mut app, size, vec![]);
        assert!(!output.shapes.iter().any(
            |s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text().starts_with("Lap plane"))
        ));
        assert_eq!(app.doc.solid, before);
        assert!(app.doc.tiers.is_empty());
    }
    #[test]
    fn cut_and_apply_remain_visible_at_baseline_and_ultrawide() {
        for size in [Vec2::new(1264.0, 680.0), Vec2::new(5120.0, 1440.0)] {
            let ctx = egui::Context::default();
            let mut app = app();
            app.offset_text = "5.0000".into();
            for _ in 0..3 {
                frame(&ctx, &mut app, size, vec![]);
            }
            let output = frame(&ctx, &mut app, size, vec![]);
            assert!(
                egui::Rect::from_min_size(egui::Pos2::ZERO, size)
                    .contains_rect(app.depth_slider.rect.unwrap())
            );
            text_rect(&output, "Depth (mm)");
            text_rect(&output, "− 0.01°");
            text_rect(&output, "+ 0.01°");
            text_rect(&output, "45°");
            text_rect(
                &output,
                "Shift+drag for fine depth. Lower values cut deeper.",
            );
            let rect = text_rect(&output, "CUT");
            assert!(rect.bottom() < size.y);
            app.commit();
            app.begin_edit(0);
            for _ in 0..3 {
                frame(&ctx, &mut app, size, vec![]);
            }
            let output = frame(&ctx, &mut app, size, vec![]);
            assert!(text_rect(&output, "APPLY TIER EDIT").bottom() < size.y);
            assert!(
                egui::Rect::from_min_size(egui::Pos2::ZERO, size)
                    .contains_rect(app.depth_slider.rect.unwrap())
            );
            let (_, _, a, b) = app
                .doc
                .edge_refs(0)
                .into_iter()
                .find(|(a, b, _, _)| (a.z - b.z).abs() > 1.0)
                .unwrap();
            app.editing.meets = [0.25, 0.75]
                .into_iter()
                .map(|fraction| gemcraft::parametric::Meet {
                    stage: 0,
                    target: gemcraft::parametric::MeetTarget::Edge {
                        a: a.clone(),
                        b: b.clone(),
                        position: gemcraft::parametric::EdgePosition::Fraction(fraction),
                    },
                })
                .collect();
            app.invalidate();
            assert!(!app.editing.candidate.as_ref().unwrap().is_valid());
            for _ in 0..3 {
                frame(&ctx, &mut app, size, vec![]);
            }
            let output = frame(&ctx, &mut app, size, vec![]);
            assert!(text_rect(&output, "APPLY TIER EDIT").bottom() < size.y);
            text_rect(&output, "PARTIAL GEOMETRY · INVALID TIERS EXCLUDED");
        }
    }
    #[test]
    fn pointer_cut_and_history_restore_saved_state() {
        let ctx = egui::Context::default();
        let size = Vec2::new(1264.0, 680.0);
        let mut app = app();
        app.offset_text = "5.0000".into();
        for _ in 0..3 {
            frame(&ctx, &mut app, size, vec![]);
        }
        let output = frame(&ctx, &mut app, size, vec![]);
        let pos = text_rect(&output, "CUT").center();
        frame(
            &ctx,
            &mut app,
            size,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        frame(
            &ctx,
            &mut app,
            size,
            vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert_eq!(app.doc.tiers.len(), 1);
        frame(&ctx, &mut app, size, vec![]);
        assert!(app.dirty());
        app.undo();
        frame(&ctx, &mut app, size, vec![]);
        assert!(
            !app.dirty(),
            "Undo to the original document must clear the unsaved marker"
        );
        app.redo();
        frame(&ctx, &mut app, size, vec![]);
        assert!(app.dirty());
    }

    #[test]
    fn visible_depth_slider_shift_drag_moves_precisely_without_committing() {
        let ctx = egui::Context::default();
        let mut app = app();
        let size = Vec2::new(1264.0, 680.0);
        app.offset_text = "5.0000".into();
        for _ in 0..3 {
            frame(&ctx, &mut app, size, vec![]);
        }
        let start = app.depth_slider.rect.unwrap().center();
        let end = start + egui::vec2(20.0, 0.0);
        let shift = egui::Modifiers {
            shift: true,
            ..Default::default()
        };
        frame_modifiers(
            &ctx,
            &mut app,
            size,
            vec![
                egui::Event::PointerMoved(start),
                egui::Event::PointerButton {
                    pos: start,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: shift,
                },
            ],
            shift,
        );
        assert_eq!(app.offset_text, "5.0000");
        frame_modifiers(
            &ctx,
            &mut app,
            size,
            vec![egui::Event::PointerMoved(end)],
            shift,
        );
        frame_modifiers(
            &ctx,
            &mut app,
            size,
            vec![egui::Event::PointerButton {
                pos: end,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: shift,
            }],
            shift,
        );
        assert_eq!(app.offset_text, "5.0020");
        assert!(app.preview.is_some());
        assert!(app.doc.tiers.is_empty());
        assert!(!app.dirty());
    }
    fn native_depth_frame(
        ctx: &egui::Context,
        app: &mut GemCraft,
        time: f64,
        events: Vec<egui::Event>,
    ) {
        configure_ui(ctx);
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(1264.0, 680.0),
                )),
                time: Some(time),
                events,
                ..Default::default()
            },
            |ui| app.draw(ui),
        );
        output.textures_delta.clear();
    }
    #[test]
    fn shift_drag_from_handle_with_native_event_order_and_hover_delay() {
        let ctx = egui::Context::default();
        let mut app = app();
        app.offset_text = "5.0000".into();
        for n in 0..3 {
            native_depth_frame(&ctx, &mut app, n as f64 * 0.016, vec![]);
        }
        let rect = app.depth_slider.rect.unwrap();
        let limit = app.doc.depth_limit() * MM_PER_UNIT;
        let start = egui::pos2(
            rect.left() + 8.0 + (rect.width() - 16.0) * ((5.0 + limit) / (2.0 * limit)) as f32,
            rect.center().y,
        );
        native_depth_frame(&ctx, &mut app, 0.1, vec![egui::Event::PointerMoved(start)]);
        native_depth_frame(&ctx, &mut app, 1.5, vec![]);
        let shift = egui::Modifiers::SHIFT;
        native_depth_frame(
            &ctx,
            &mut app,
            1.6,
            vec![egui::Event::ModifiersChanged(shift)],
        );
        native_depth_frame(
            &ctx,
            &mut app,
            1.7,
            vec![egui::Event::PointerButton {
                pos: start,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: shift,
            }],
        );
        for (n, dx) in [5.0, 10.0, 20.0].into_iter().enumerate() {
            native_depth_frame(
                &ctx,
                &mut app,
                1.8 + n as f64 * 0.02,
                vec![egui::Event::PointerMoved(start + egui::vec2(dx, 0.0))],
            );
        }
        native_depth_frame(
            &ctx,
            &mut app,
            2.0,
            vec![egui::Event::PointerButton {
                pos: start + egui::vec2(20.0, 0.0),
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: shift,
            }],
        );
        assert_eq!(app.offset_text, "5.0020");
        let preview = app.preview.as_ref().unwrap();
        assert!((preview.spec.offset * MM_PER_UNIT - 5.002).abs() < 1e-10);
        let original = app
            .doc
            .preview(CutSpec {
                offset: 1.0,
                ..Default::default()
            })
            .unwrap();
        assert!((preview.solid.volume() - original.solid.volume()).abs() > 1e-6);
        assert!(app.doc.tiers.is_empty());
    }

    #[test]
    fn shift_drag_ignores_stale_snapshots_and_mouse_up_never_adds_a_coarse_jump() {
        let ctx = egui::Context::default();
        let mut app = app();
        app.offset_text = "5.0000".into();
        for n in 0..3 {
            native_depth_frame(&ctx, &mut app, n as f64 * 0.016, vec![]);
        }
        let rect = app.depth_slider.rect.unwrap();
        let limit = app.doc.depth_limit() * MM_PER_UNIT;
        let start = egui::pos2(
            rect.left() + 8.0 + (rect.width() - 16.0) * ((5.0 + limit) / (2.0 * limit)) as f32,
            rect.center().y,
        );
        native_depth_frame(
            &ctx,
            &mut app,
            0.1,
            vec![
                egui::Event::ModifiersChanged(egui::Modifiers::SHIFT),
                egui::Event::PointerMoved(start),
                egui::Event::PointerButton {
                    pos: start,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        assert_eq!(app.offset_text, "5.0000");
        native_depth_frame(
            &ctx,
            &mut app,
            0.2,
            vec![
                egui::Event::Key {
                    key: egui::Key::A,
                    physical_key: None,
                    pressed: false,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                },
                egui::Event::PointerMoved(start + egui::vec2(20.0, 0.0)),
            ],
        );
        assert_eq!(app.offset_text, "5.0020");
        native_depth_frame(
            &ctx,
            &mut app,
            0.3,
            vec![
                egui::Event::ModifiersChanged(egui::Modifiers::NONE),
                egui::Event::PointerButton {
                    pos: start + egui::vec2(21.0, 0.0),
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        assert_eq!(app.offset_text, "5.0021");
        assert!((app.preview.as_ref().unwrap().spec.offset * MM_PER_UNIT - 5.0021).abs() < 1e-10);
        assert!(app.doc.tiers.is_empty());
        assert!(!app.dirty());
    }
    #[test]
    fn pressing_and_releasing_shift_mid_drag_changes_speed_without_jumping() {
        let ctx = egui::Context::default();
        let mut app = app();
        app.offset_text = "5.0000".into();
        for n in 0..3 {
            native_depth_frame(&ctx, &mut app, n as f64 * 0.016, vec![]);
        }
        let rect = app.depth_slider.rect.unwrap();
        let limit = app.doc.depth_limit() * MM_PER_UNIT;
        let start = egui::pos2(
            rect.left() + 8.0 + (rect.width() - 16.0) * ((5.0 + limit) / (2.0 * limit)) as f32,
            rect.center().y,
        );
        native_depth_frame(
            &ctx,
            &mut app,
            0.1,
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
        native_depth_frame(
            &ctx,
            &mut app,
            0.2,
            vec![egui::Event::PointerMoved(start - egui::vec2(10.0, 0.0))],
        );
        let coarse = app.offset_text.parse::<f64>().unwrap();
        native_depth_frame(
            &ctx,
            &mut app,
            0.3,
            vec![egui::Event::ModifiersChanged(egui::Modifiers::SHIFT)],
        );
        assert_eq!(app.offset_text.parse::<f64>().unwrap(), coarse);
        native_depth_frame(
            &ctx,
            &mut app,
            0.4,
            vec![egui::Event::PointerMoved(start - egui::vec2(30.0, 0.0))],
        );
        let fine = app.offset_text.parse::<f64>().unwrap();
        assert!((fine - (coarse - 0.002)).abs() < 0.00011);
        native_depth_frame(
            &ctx,
            &mut app,
            0.5,
            vec![egui::Event::ModifiersChanged(egui::Modifiers::NONE)],
        );
        assert_eq!(app.offset_text.parse::<f64>().unwrap(), fine);
        native_depth_frame(
            &ctx,
            &mut app,
            0.6,
            vec![egui::Event::PointerMoved(start - egui::vec2(40.0, 0.0))],
        );
        let final_depth = app.offset_text.parse::<f64>().unwrap();
        assert!(fine - final_depth > 0.1);
        native_depth_frame(
            &ctx,
            &mut app,
            0.7,
            vec![egui::Event::PointerButton {
                pos: start - egui::vec2(40.0, 0.0),
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert_eq!(app.offset_text.parse::<f64>().unwrap(), final_depth);
        assert!(app.preview.is_some());
        assert!(!app.dirty());
        assert!(app.doc.tiers.is_empty());
    }
    #[test]
    fn linked_depth_requires_explicit_override_before_shift_drag_can_change_it() {
        fn drag(ctx: &egui::Context, app: &mut GemCraft, time: f64) {
            let rect = app.depth_slider.rect.unwrap();
            let value = app.offset_text.parse::<f64>().unwrap();
            let limit = app.doc.depth_limit() * MM_PER_UNIT;
            let start = egui::pos2(
                rect.left()
                    + 8.0
                    + (rect.width() - 16.0) * ((value + limit) / (2.0 * limit)) as f32,
                rect.center().y,
            );
            let end = start + egui::vec2(20.0, 0.0);
            native_depth_frame(
                ctx,
                app,
                time,
                vec![
                    egui::Event::ModifiersChanged(egui::Modifiers::SHIFT),
                    egui::Event::PointerMoved(start),
                    egui::Event::PointerButton {
                        pos: start,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::SHIFT,
                    },
                ],
            );
            native_depth_frame(ctx, app, time + 0.1, vec![egui::Event::PointerMoved(end)]);
            native_depth_frame(
                ctx,
                app,
                time + 0.2,
                vec![egui::Event::PointerButton {
                    pos: end,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::SHIFT,
                }],
            );
        }
        let ctx = egui::Context::default();
        let mut app = app();
        app.doc = gemcraft::persistence::load(
            &PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("assets/examples/Meetpoint Demo.gemcraft"),
        )
        .unwrap();
        app.begin_edit(1);
        for n in 0..3 {
            native_depth_frame(&ctx, &mut app, n as f64 * 0.016, vec![]);
        }
        let depth = app.offset_text.clone();
        let links = app.editing.meets.clone();
        assert!(!links.is_empty());
        drag(&ctx, &mut app, 0.1);
        assert_eq!(app.offset_text, depth);
        app.editing.override_depth = true;
        app.invalidate();
        drag(&ctx, &mut app, 0.5);
        assert!(
            (app.offset_text.parse::<f64>().unwrap() - depth.parse::<f64>().unwrap() - 0.002).abs()
                < 1e-9
        );
        let edited = app
            .editing
            .candidate
            .as_ref()
            .unwrap()
            .tiers
            .iter()
            .find(|t| Some(t.id) == app.editing.edit_id)
            .unwrap();
        assert!(edited.error.as_ref().unwrap().contains("Manual depth"));
        assert_eq!(edited.meets, links);
        assert_eq!(app.doc.tiers[1].meets, links);
    }
    #[test]
    fn open_meetpoint_panel_tracks_committed_cuts_and_picks_the_new_girdle_corner() {
        let ctx = egui::Context::default();
        let size = Vec2::new(1264.0, 680.0);
        let mut app = app();
        for _ in 0..3 {
            frame(&ctx, &mut app, size, vec![]);
        }
        let out = frame(&ctx, &mut app, size, vec![]);
        click(
            &ctx,
            &mut app,
            size,
            text_rect(&out, "Meetpoints (0)…").center(),
        );
        assert!(app.editing.meets_window);
        assert_eq!(app.meet_pick_stage(), 0);

        for (index, offset) in [(0, 0.8), (24, 0.7)] {
            app.spec = CutSpec {
                angle: 90.0,
                index,
                offset,
                symmetry: 1,
                ..Default::default()
            };
            app.sync_fields();
            app.invalidate();
            let out = frame(&ctx, &mut app, size, vec![]);
            click(&ctx, &mut app, size, text_rect(&out, "CUT").center());
            assert!(app.editing.meets_window);
            assert_eq!(app.meet_pick_stage(), app.doc.tiers.last().unwrap().id);
        }
        assert_eq!(app.doc.tiers.len(), 2);
        let parent = app.doc.tiers[1].id;
        app.spec.symmetry = 4;
        app.spec.offset = app.doc.depth_limit();
        app.sync_fields();
        app.invalidate();
        app.camera.yaw = 2.35;

        let out = frame(&ctx, &mut app, size, vec![]);
        text_rect(&out, "Latest committed geometry");
        text_rect(&out, &app.doc.stage_name(parent));
        click(
            &ctx,
            &mut app,
            size,
            text_rect(&out, "Pick vertex").center(),
        );
        let out = frame(&ctx, &mut app, size, vec![]);
        let viewport = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == "REFERENCE GEOMETRY · PICK A MEET" => {
                    Some(s.clip_rect)
                }
                _ => None,
            })
            .expect("Meetpoint picking viewport");
        let corner = app
            .doc
            .vertex_refs(parent)
            .into_iter()
            .find(|(p, _)| (p.x - 0.7).abs() < 1e-9 && (p.y - 0.8).abs() < 1e-9 && p.z > 0.0)
            .unwrap()
            .0;
        let point = viewport::project(app.camera, viewport, corner);
        click(&ctx, &mut app, size, point);
        assert_eq!(app.editing.meets.len(), 1);
        assert_eq!(app.editing.meets[0].stage, parent);
        assert!((app.doc.resolve_meet(&app.editing.meets[0]).unwrap() - corner).length() < 1e-8);
        let out = frame(&ctx, &mut app, size, vec![]);
        click(&ctx, &mut app, size, text_rect(&out, "CUT").center());
        assert_eq!(app.doc.tiers.len(), 3);
        assert_eq!(app.doc.tiers[2].meets[0].stage, parent);
        assert!((app.doc.tiers[2].spec.offset - app.doc.tiers[1].spec.offset).abs() < 1e-9);
        assert!(app.editing.meets_window);
        assert_eq!(app.meet_pick_stage(), app.doc.tiers[2].id);
    }

    #[test]
    fn viewport_edge_click_stores_a_percentage_meet_and_drives_depth() {
        let ctx = egui::Context::default();
        let mut app = app();
        app.doc
            .commit(CutSpec {
                angle: 90.0,
                offset: 0.8,
                ..Default::default()
            })
            .unwrap();
        app.editing.pick = Some(editing::Pick::Edge);
        app.camera.yaw = 2.35;
        let (a, b, _, _) = app
            .doc
            .edge_refs(app.meet_pick_stage())
            .into_iter()
            .find(|(a, b, _, _)| {
                (a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9 && a.x > 0.0 && a.y > 0.0
            })
            .unwrap();
        let target = a + (b - a) * 0.45;
        let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), Vec2::splat(600.0));
        let pos = viewport::project(app.camera, rect, target);
        for _ in 0..3 {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(rect),
                    ..Default::default()
                },
                |ui| {
                    ui.allocate_rect(rect, egui::Sense::click_and_drag());
                },
            );
            output.textures_delta.clear();
        }
        for pressed in [true, false] {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(rect),
                    events: vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                    ..Default::default()
                },
                |ui| {
                    let response = ui.allocate_rect(rect, egui::Sense::click_and_drag());
                    let _ = app.handle_pick(ui, rect, &response);
                },
            );
            output.textures_delta.clear();
        }
        assert_eq!(app.editing.meets.len(), 1);
        let actual = app.doc.resolve_meet(&app.editing.meets[0]).unwrap();
        assert!((actual - target).length() < 1e-6);
        assert!(matches!(
            app.editing.meets[0].target,
            gemcraft::parametric::MeetTarget::Edge {
                position: gemcraft::parametric::EdgePosition::Fraction(_),
                ..
            }
        ));
        app.spec = CutSpec {
            angle: 43.0,
            ..Default::default()
        };
        app.sync_fields();
        app.invalidate();
        assert!(app.preview.is_some());
        app.commit();
        assert_eq!(app.doc.tiers.len(), 2);
        assert_eq!(app.doc.tiers[1].meets.len(), 1);
        assert!(
            (app.doc.tiers[1].planes[0].normal.dot(target) - app.doc.tiers[1].spec.offset).abs()
                < 1e-6
        );
    }

    #[test]
    fn recovery_button_opens_an_unsaved_copy_with_relationships_and_no_history() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tmp")
            .join(format!("recovery-ui-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let mut original = GemCraft::initial_state(Some(dir.clone()), None, "test".into(), false);
        original
            .doc
            .commit(CutSpec {
                angle: 90.0,
                offset: 0.8,
                ..Default::default()
            })
            .unwrap();
        let stage = original.doc.tiers[0].id;
        let (_, _, a, b) = original
            .doc
            .edge_refs(stage)
            .into_iter()
            .find(|(a, b, _, _)| {
                (a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9 && a.x > 0.0 && a.y > 0.0
            })
            .unwrap();
        original
            .doc
            .commit_meets(
                CutSpec {
                    angle: 43.0,
                    ..Default::default()
                },
                vec![gemcraft::parametric::Meet {
                    stage,
                    target: gemcraft::parametric::MeetTarget::Edge {
                        a,
                        b,
                        position: gemcraft::parametric::EdgePosition::Fraction(0.35),
                    },
                }],
                false,
            )
            .unwrap();
        original.file_tick(&egui::Context::default());
        original.write_recovery();
        assert!(original.editing.recovery_error.is_none());
        let meets = original.doc.tiers[1].meets.clone();
        let second =
            GemCraft::initial_state(Some(dir.clone()), None, "second window".into(), false);
        assert!(second.editing.recovery_lock.is_none());
        assert!(
            second.editing.recovery.is_none(),
            "An active window's recovery must not be offered to another window"
        );
        drop(second);
        drop(original);
        let mut recovered = GemCraft::initial_state(Some(dir.clone()), None, "test".into(), false);
        assert!(recovered.editing.recovery.is_some());
        let ctx = egui::Context::default();
        let size = Vec2::new(1264.0, 680.0);
        for _ in 0..3 {
            frame(&ctx, &mut recovered, size, vec![]);
        }
        let output = frame(&ctx, &mut recovered, size, vec![]);
        let pos = text_rect(&output, "Recover").center();
        for pressed in [true, false] {
            frame(
                &ctx,
                &mut recovered,
                size,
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
        assert_eq!(recovered.doc.tiers.len(), 2);
        assert_eq!(recovered.doc.tiers[1].meets, meets);
        assert!(!recovered.doc.can_undo());
        assert!(recovered.editing.path.is_none());
        assert!(recovered.dirty());
        assert!(recovered.editing.recovery_lock.is_some());
        drop(recovered);
        fs::remove_file(dir.join("recovery.gemcraft")).unwrap();
        fs::remove_file(dir.join("recovery.lock")).unwrap();
        fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn undo_back_to_saved_state_removes_the_obsolete_recovery_snapshot() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tmp")
            .join(format!("clean-undo-recovery-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let mut app = GemCraft::initial_state(Some(dir.clone()), None, "test".into(), false);
        app.doc
            .commit(CutSpec {
                offset: 1.0,
                ..Default::default()
            })
            .unwrap();
        let ctx = egui::Context::default();
        app.file_tick(&ctx);
        app.write_recovery();
        assert!(dir.join("recovery.gemcraft").exists());
        app.undo();
        app.file_tick(&ctx);
        assert!(!app.dirty());
        assert!(!dir.join("recovery.gemcraft").exists());
        drop(app);
        fs::remove_file(dir.join("recovery.lock")).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn new_design_clears_the_pending_tier_transaction() {
        let mut app = app();
        app.doc
            .commit(CutSpec {
                offset: 1.0,
                ..Default::default()
            })
            .unwrap();
        let volume = app.doc.solid.volume();
        let parent = app.doc.tiers[0].id;
        let facet = app.doc.tiers[0].facets[0].id;
        app.doc.split_facet(parent, facet).unwrap();
        let teeth: Vec<_> = app.doc.tiers[0].facets.iter().map(|f| f.tooth).collect();
        app.begin_edit(0);
        assert!(app.editing.edit_id.is_some());
        let candidate = app.editing.candidate.as_ref().unwrap();
        assert!(candidate.is_valid());
        assert!((candidate.solid.volume() - volume).abs() < 1e-10);
        assert_eq!(
            candidate.tiers[0]
                .facets
                .iter()
                .map(|f| f.tooth)
                .collect::<Vec<_>>(),
            teeth
        );
        app.new_block();
        assert!(app.editing.edit_id.is_none());
        assert!(app.editing.meets.is_empty());
        assert!(app.doc.tiers.is_empty());
        assert!(!app.dirty());
        assert!(app.editing.candidate.is_none());
    }

    #[test]
    fn physical_rough_sizes_share_a_consistent_view_framing() {
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::splat(600.0));
        let mut positions = vec![];
        for mm in [0.1, 10.0, 1000.0] {
            let ctx = egui::Context::default();
            let mut app = app();
            app.doc.set_rough([mm; 3]).unwrap();
            frame(&ctx, &mut app, Vec2::new(1264.0, 680.0), vec![]);
            positions.push(viewport::project(
                app.camera,
                rect,
                gemcraft::geometry::Vec3::new(mm / 10.0, mm / 10.0, mm / 10.0),
            ));
        }
        assert!(positions[0].distance(positions[1]) < 1e-4);
        assert!(positions[1].distance(positions[2]) < 1e-4);
    }
    #[test]
    fn quarter_and_half_guides_render_on_rim_and_both_top_views_and_toggle_cleanly() {
        let ctx = egui::Context::default();
        let size = Vec2::new(1264., 680.);
        let mut app = app();
        app.offset_text = "5.0000".into();
        app.commit();
        app.index_text = "12".into();
        let before = gemcraft::persistence::encode(&app.doc).unwrap();
        for elevation in [std::f64::consts::FRAC_PI_2, -std::f64::consts::FRAC_PI_2] {
            app.camera.elevation = elevation;
            app.camera.yaw = 0.;
            for _ in 0..3 {
                frame(&ctx, &mut app, size, vec![]);
            }
            let out = frame(&ctx, &mut app, size, vec![]);
            for fraction in ["1/4", "1/2", "3/4"] {
                let count = out
                    .shapes
                    .iter()
                    .filter(
                        |s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()==fraction),
                    )
                    .count();
                assert!(
                    count >= 2,
                    "{fraction} should appear on both the rim and top-view ring"
                );
            }
            text_rect(&out, "Index guides");
            assert_eq!(gemcraft::persistence::encode(&app.doc).unwrap(), before);
        }
        let out = frame(&ctx, &mut app, size, vec![]);
        let target = text_rect(&out, "1/4").center();
        click(&ctx, &mut app, size, target);
        assert_eq!(app.index_text, "6");
        assert_eq!(gemcraft::persistence::encode(&app.doc).unwrap(), before);
        app.show_index_guides = false;
        let out = frame(&ctx, &mut app, size, vec![]);
        assert!(
            !out.shapes
                .iter()
                .any(|s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="1/2"))
        );
        app.show_index_guides = true;
        app.undo();
        assert!(gemcraft::index_marks::last_tier_guides(&app.doc, 96).is_none());
    }
    #[test]
    fn clicking_between_tooth_half_guide_leaves_the_selected_index_and_document_unchanged() {
        let ctx = egui::Context::default();
        let size = Vec2::new(1264., 680.);
        let mut app = app();
        app.doc.change_gear(77).unwrap();
        app.spec.remap_gear(77).unwrap();
        app.doc
            .commit(CutSpec {
                gear: 77,
                symmetry: 7,
                offset: 0.8,
                ..Default::default()
            })
            .unwrap();
        app.reset_preview();
        let before = gemcraft::persistence::encode(&app.doc).unwrap();
        let index = app.index_text.clone();
        for _ in 0..3 {
            frame(&ctx, &mut app, size, vec![]);
        }
        let out = frame(&ctx, &mut app, size, vec![]);
        let target = text_rect(&out, "1/2").center();
        click(&ctx, &mut app, size, target);
        assert_eq!(app.index_text, index);
        assert_eq!(gemcraft::persistence::encode(&app.doc).unwrap(), before);
    }
}
