use super::*;
use crate::controls::RaisedUi;
use gemcraft::{
    geometry::Vec3,
    parametric::{Document, EdgePosition, MM_PER_UNIT, Meet, MeetTarget},
    persistence,
};
use std::time::{Duration, Instant};

#[derive(Clone)]
pub(super) enum Action {
    New,
    Open,
    OpenPath(PathBuf),
    /// Open a library design as an `optics::MATERIALS` preset (its Stone type).
    OpenAs(PathBuf, usize),
    DataVue(String, std::sync::Arc<Vec<u8>>),
    Close,
}
#[derive(Clone, Copy)]
pub(super) enum Pick {
    Vertex,
    Edge,
}

pub(super) struct Editing {
    pub path: Option<PathBuf>,
    /// The material saved in the opened file, offered as "Use design default".
    pub design_material: Option<gemcraft::material::GemMaterial>,
    pub edit_id: Option<u64>,
    pub teeth: String,
    pub rotate_ids: bool,
    pub name: String,
    pub instructions: String,
    pub meets: Vec<Meet>,
    pub override_depth: bool,
    pub keep_links: bool,
    pub candidate: Option<Document>,
    pub pick: Option<Pick>,
    pub frost_pick: bool,
    /// Facets picked for a finish change: (tier id, facet id, frosted).
    pub frost_pending: Vec<(u64, u64, bool)>,
    /// The design with the pending finishes, shown while picking.
    pub frost_draft: Option<Document>,
    pub pick_stage: Option<u64>,
    pub pick_hidden: bool,
    pub meets_window: bool,
    pub pending_action: Option<Action>,
    pub allow_close: bool,
    pub rough_window: bool,
    pub rough_values: [f64; 3],
    pub recovery: Option<Document>,
    pub recovery_error: Option<String>,
    pub recovery_lock: Option<fs::File>,
    pub saved: Vec<u8>,
    pub current: Vec<u8>,
    pub revision: u64,
    pub recovery_revision: u64,
    pub last_recovery: Instant,
}
impl Default for Editing {
    fn default() -> Self {
        Self {
            path: None,
            design_material: None,
            edit_id: None,
            teeth: String::new(),
            rotate_ids: false,
            name: String::new(),
            instructions: String::new(),
            meets: vec![],
            override_depth: false,
            keep_links: true,
            candidate: None,
            pick: None,
            frost_pick: false,
            frost_pending: Vec::new(),
            frost_draft: None,
            pick_stage: None,
            pick_hidden: false,
            meets_window: false,
            pending_action: None,
            allow_close: false,
            rough_window: false,
            rough_values: [10.; 3],
            recovery: None,
            recovery_error: None,
            recovery_lock: None,
            saved: vec![],
            current: vec![],
            revision: u64::MAX,
            recovery_revision: u64::MAX,
            last_recovery: Instant::now(),
        }
    }
}

impl GemCraft {
    fn serialized_current(&mut self) -> Vec<u8> {
        match persistence::encode(&self.doc) {
            Ok(bytes) => bytes,
            Err(e) => {
                self.status = format!("Design cannot be saved/recovered yet: {e}");
                format!("!unsaved-native-error:{}", self.doc.revision).into_bytes()
            }
        }
    }
    pub(super) fn initialize_files(&mut self) {
        let bytes = persistence::encode(&self.doc).unwrap_or_default();
        self.editing.saved = bytes.clone();
        self.editing.current = bytes;
        self.editing.revision = self.doc.revision;
        if let Some(dir) = &self.portable_dir {
            let lock = fs::OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .open(dir.join("recovery.lock"));
            match lock.and_then(|file| {
                file.try_lock().map_err(std::io::Error::other)?;
                Ok(file)
            }) {
                Ok(file) => self.editing.recovery_lock = Some(file),
                Err(e) => {
                    let message = format!(
                        "Session recovery unavailable: another window may own this portable folder, or storage is unavailable ({e}). Native Save remains available."
                    );
                    self.status = message.clone();
                    self.editing.recovery_error = Some(message);
                    return;
                }
            }
            let path = dir.join("recovery.gemcraft");
            if path.exists() {
                match persistence::load(&path) {
                    Ok(d) => self.editing.recovery = Some(d),
                    Err(e) => {
                        self.status = format!("Could not read session recovery: {e}");
                        self.editing.recovery_error = Some(e);
                    }
                }
            }
        }
    }
    pub(super) fn dirty(&self) -> bool {
        self.editing.current != self.editing.saved
    }
    pub(super) fn file_tick(&mut self, ctx: &egui::Context) {
        if self.editing.revision != self.doc.revision {
            self.editing.current = self.serialized_current();
            self.editing.revision = self.doc.revision;
            if !self.dirty() {
                self.clear_recovery();
                self.editing.recovery_revision = self.doc.revision;
            }
        }
        if self.dirty()
            && self.editing.recovery_revision != self.doc.revision
            && self.editing.last_recovery.elapsed() > Duration::from_secs(30)
        {
            self.write_recovery();
        }
        if self.dirty() {
            ctx.request_repaint_after(Duration::from_secs(1));
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!(
            "{}{} — GemCraft {BUILD}",
            self.doc.title,
            if self.dirty() { " *" } else { "" }
        )));
    }
    pub(super) fn write_recovery(&mut self) {
        self.editing.last_recovery = Instant::now();
        if self.editing.current.starts_with(b"!") {
            self.editing.recovery_error = Some(
                "Current design cannot be encoded; the previous recovery snapshot was retained."
                    .into(),
            );
            return;
        }
        if self.editing.recovery_lock.is_none() {
            return;
        }
        if let Some(dir) = &self.portable_dir {
            match persistence::atomic_write(
                &dir.join("recovery.gemcraft"),
                &self.editing.current,
                false,
            ) {
                Ok(()) => {
                    self.editing.recovery_revision = self.doc.revision;
                    self.editing.recovery_error = None;
                }
                Err(e) => {
                    self.editing.recovery_error = Some(format!("Recovery write failed: {e}"));
                    self.status = format!(
                        "Recovery write failed: {e}. Save the design to a writable folder."
                    );
                }
            }
        }
    }
    pub(super) fn clear_recovery(&mut self) {
        if self.editing.recovery_lock.is_none() {
            return;
        }
        if let Some(dir) = &self.portable_dir {
            let _ = fs::remove_file(dir.join("recovery.gemcraft"));
        }
    }
    pub(super) fn file_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button("File", |ui| {
            if ui.raised_button("New design    Ctrl+N").clicked() {
                ui.close();
                self.request_action(Action::New, ui.ctx());
            }
            if ui.raised_button("Open…    Ctrl+O").clicked() {
                ui.close();
                self.request_action(Action::Open, ui.ctx());
            }
            if ui.raised_button("Save    Ctrl+S").clicked() {
                ui.close();
                self.save_native(false);
            }
            if ui.raised_button("Save as…    Ctrl+Shift+S").clicked() {
                ui.close();
                self.save_native(true);
            }
            if ui.raised_button("Export…").clicked() {
                self.exporting
                    .open_from(&self.doc, self.optics.settings.ior as f64);
                ui.close();
            }
            if ui.raised_button("DataVue collection…").clicked() {
                self.datavue.open = true;
                ui.close();
            }
            if ui.raised_button("Print PDF…").clicked() {
                self.printing.open_from(
                    &self.doc,
                    self.optics.settings.ior as f64,
                    self.workspace.preferences.angle_decimals,
                    self.workspace.preferences.print_layout,
                );
                ui.close();
            }
            if ui.raised_button("Print size chart PDF…").clicked() {
                self.printing.open_from(
                    &self.doc,
                    self.optics.settings.ior as f64,
                    self.workspace.preferences.angle_decimals,
                    self.workspace.preferences.print_layout,
                );
                self.printing.sizer = true;
                ui.close();
            }
            ui.separator();
            self.workspace_menu(ui);
            if self.doc.imported.is_some() && ui.raised_button("Import / gear review…").clicked()
            {
                ui.close();
                self.review_import();
            }
            if ui
                .raised_button("Rough dimensions…")
                .on_hover_text(crate::terms::ROUGH)
                .clicked()
            {
                ui.close();
                self.editing.rough_values = self.doc.rough_mm;
                self.editing.rough_window = true;
            }
            if ui
                .add_enabled(
                    self.dirty() && self.editing.recovery_lock.is_some(),
                    crate::controls::RaisedButton::new("Write recovery now"),
                )
                .clicked()
            {
                ui.close();
                self.write_recovery();
            }
            if ui
                .add_enabled(
                    self.editing.recovery_lock.is_some(),
                    crate::controls::RaisedButton::new("Recover session…"),
                )
                .clicked()
            {
                ui.close();
                if let Some(dir) = &self.portable_dir {
                    match persistence::load(&dir.join("recovery.gemcraft")) {
                        Ok(d) => self.editing.recovery = Some(d),
                        Err(e) => self.status = e,
                    }
                }
            }
            if let Some(error) = &self.editing.recovery_error {
                ui.colored_label(amber(), error);
            }
        });
    }
    pub(super) fn save_native(&mut self, save_as: bool) -> bool {
        let path = if save_as || self.editing.path.is_none() {
            rfd::FileDialog::new()
                .set_title("Save GemCraft design")
                .add_filter("GemCraft design", &["gemcraft"])
                .set_file_name("Untitled.gemcraft")
                .save_file()
        } else {
            self.editing.path.clone()
        };
        let Some(mut path) = path else {
            return false;
        };
        if path.extension().is_none() {
            path.set_extension("gemcraft");
        }
        if path.extension().is_some_and(|e| {
            ["gcs", "gem", "asc"]
                .iter()
                .any(|s| e.eq_ignore_ascii_case(s))
        }) {
            self.status="Native Save requires a .gemcraft filename. Source GCS/GEM/ASC files are not overwritten; choose Save as with a new native filename.".into();
            return false;
        }
        match persistence::save(&path, &self.doc) {
            Ok(()) => {
                self.editing.path = Some(path.clone());
                self.editing.current = persistence::encode(&self.doc).unwrap();
                self.editing.saved = self.editing.current.clone();
                self.editing.revision = self.doc.revision;
                self.clear_recovery();
                self.status = format!(
                    "Saved {}. Previous save retained as .bak when replaced.",
                    path.display()
                );
                self.remember_design(path);
                true
            }
            Err(e) => {
                self.status = e;
                false
            }
        }
    }
    pub(super) fn request_action(&mut self, action: Action, ctx: &egui::Context) {
        if matches!(action, Action::Open) && !self.workspace.preferences.system_open {
            self.show_design_browser();
            return;
        }
        if self.editing.revision != self.doc.revision {
            self.editing.current = self.serialized_current();
            self.editing.revision = self.doc.revision;
        }
        if self.dirty() {
            self.editing.pending_action = Some(action);
        } else {
            self.perform_action(action, ctx);
        }
    }
    fn perform_action(&mut self, action: Action, ctx: &egui::Context) {
        self.editing.pending_action = None;
        match action {
            Action::New => {
                self.clear_recovery();
                self.new_block();
            }
            Action::Close => {
                self.store_clean_session();
                self.clear_recovery();
                self.editing.allow_close = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Action::Open => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title("Open GemCraft design")
                    .add_filter(
                        "GemCraft / Gem Cut Studio / GemCad",
                        &["gemcraft", "gcs", "gem", "asc"],
                    )
                    .pick_file()
                {
                    self.open_native_path(path);
                }
            }
            Action::OpenPath(path) => self.open_native_path(path),
            Action::OpenAs(path, preset) => {
                self.open_native_path(path.clone());
                if self.editing.path.as_ref() == Some(&path)
                    && let Some(material) =
                        gemcraft::material::GemMaterial::preset(preset, self.doc.material().color)
                {
                    // One undo step back to the design's own material.
                    match self.doc.set_material(material, true) {
                        Ok(()) => {
                            self.status = format!(
                                "{} Material set to the library's Stone type, {}.",
                                self.status,
                                gemcraft::optics::MATERIALS[preset].name
                            )
                        }
                        Err(e) => self.status = e,
                    }
                }
            }
            Action::DataVue(name, bytes) => self.start_datavue_import(name, bytes),
        }
    }
    pub(super) fn open_native_path(&mut self, path: PathBuf) {
        if path.extension().is_some_and(|e| {
            ["gcs", "gem", "asc"]
                .iter()
                .any(|s| e.eq_ignore_ascii_case(s))
        }) {
            self.start_source_import(path);
            return;
        }
        match persistence::load(&path) {
            Ok(doc) => {
                self.clear_recovery();
                self.doc = doc;
                self.editing = Editing::default();
                self.editing.path = Some(path.clone());
                self.editing.design_material = Some(self.doc.material());
                self.initialize_files();
                self.camera = Camera::default();
                self.selected = None;
                self.spec = CutSpec::default();
                self.spec
                    .remap_gear(self.doc.gear)
                    .expect("Validated file gear");
                self.reset_preview();
                self.status = format!(
                    "Opened {}. {} invalid tier(s). Undo history starts fresh.",
                    path.display(),
                    self.doc.invalid_count()
                );
                self.remember_design(path);
            }
            Err(e) => self.status = e,
        }
    }
    pub(super) fn document_dialogs(&mut self, ctx: &egui::Context) {
        if let Some(action) = self.editing.pending_action.clone() {
            egui::Window::new("Unsaved design")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label("Save the current design and its relationships before continuing?");
                    ui.horizontal(|ui| {
                        if ui.raised_button("Save").clicked() && self.save_native(false) {
                            self.perform_action(action.clone(), ctx);
                        }
                        if ui.raised_button("Discard changes").clicked() {
                            self.perform_action(action, ctx);
                        }
                        if ui.raised_button("Cancel").clicked() {
                            self.editing.pending_action = None;
                        }
                    });
                });
        }
        if self.editing.recovery.is_some() {
            egui::Window::new("Recover unsaved session?").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER,Vec2::ZERO).show(ctx,|ui|{
                ui.label("A portable recovery file is available. Recovery opens an unsaved copy; the original saved design is not overwritten.");
                ui.horizontal(|ui|{
                    if ui.raised_button("Recover").clicked(){
                        self.doc=self.editing.recovery.take().unwrap();let lock=self.editing.recovery_lock.take();self.editing=Editing::default();self.editing.recovery_lock=lock;self.editing.saved=vec![];self.editing.current=persistence::encode(&self.doc).unwrap();self.editing.revision=self.doc.revision;
                        self.spec=CutSpec::default();self.selected=None;self.reset_preview();self.status="Recovered unsaved design. Use Save as to keep it.".into();
                    }
                    if ui.raised_button("Discard recovery").clicked(){self.editing.recovery=None;self.clear_recovery();self.restore_clean_session();}
                });
            });
        }
        if self.editing.rough_window {
            let mut open = true;
            egui::Window::new("Rough dimensions · millimeters").open(&mut open).resizable(false).show(ctx,|ui|{
                for (i,label) in ["Width X","Length Y","Height Z"].iter().enumerate(){ui.horizontal(|ui|{ui.label(*label);ui.add(egui::DragValue::new(&mut self.editing.rough_values[i]).speed(0.1).range(0.1..=1000.0).suffix(" mm"));});}
                ui.label("Changes the starting rough and regenerates stored cuts. This is not a whole-gem scale or angle optimization operation.");
                if ui.raised_button("Apply rough dimensions").clicked(){match self.doc.set_rough(self.editing.rough_values){Ok(())=>{self.reset_preview();self.editing.rough_window=false;self.status=format!("Rough changed. {} invalid tier(s) need repair/deletion.",self.doc.invalid_count());},Err(e)=>self.status=e}}
            });
            if !open {
                self.editing.rough_window = false;
            }
        }
        self.meet_window(ctx);
    }
    pub(super) fn begin_edit(&mut self, index: usize) {
        if self.doc.tiers[index].has_source_geometry() {
            self.review_import();
            return;
        }
        let tier = self.doc.tiers[index].clone();
        self.editing.edit_id = Some(tier.id);
        self.editing.rotate_ids = false;
        self.editing.teeth = tier
            .facets
            .iter()
            .map(|f| format_index(f.tooth, tier.spec.gear))
            .collect::<Vec<_>>()
            .join(", ");
        self.editing.name = tier.name;
        self.editing.instructions = tier.instructions;
        self.editing.meets = tier.meets;
        self.editing.override_depth = tier.override_depth;
        self.editing.keep_links = true;
        self.spec = tier.spec;
        self.spec.index = tier.facets[0].tooth;
        self.spec.symmetry = tier.facets.len() as u32;
        self.selected = Some(index);
        self.sync_fields();
        self.invalidate();
    }
    pub(super) fn active_gear(&self) -> u32 {
        if self.editing.edit_id.is_some() {
            self.spec.gear
        } else {
            self.doc.gear
        }
    }
    pub(super) fn clear_edit(&mut self) {
        self.editing.frost_pick = false;
        self.editing.edit_id = None;
        self.editing.rotate_ids = false;
        self.editing.candidate = None;
        self.editing.meets.clear();
        self.editing.pick = None;
        self.editing.override_depth = false;
        self.editing.keep_links = true;
    }
    pub(super) fn refresh_edit(&mut self, spec: CutSpec) {
        let parsed = self
            .editing
            .teeth
            .split([',', ' ', ';'])
            .filter(|s| !s.is_empty())
            .map(|s| {
                s.parse::<u32>()
                    .ok()
                    .filter(|v| *v <= spec.gear)
                    .map(|v| v % spec.gear)
                    .ok_or_else(|| {
                        "Indices must be whole tooth numbers within the tier's gear.".to_string()
                    })
            })
            .collect::<Result<Vec<_>, _>>();
        match parsed.and_then(|mut teeth| {
            if let Some(first) = teeth.first().copied() {
                let shift = (spec.index + spec.gear - first) % spec.gear;
                if shift != 0 {
                    self.editing.rotate_ids = true;
                    for t in &mut teeth {
                        *t = (*t + shift) % spec.gear;
                    }
                    self.editing.teeth = teeth
                        .iter()
                        .map(|t| format_index(*t, spec.gear))
                        .collect::<Vec<_>>()
                        .join(", ");
                }
            }
            let edit = if self.editing.rotate_ids {
                Document::edit_rotated_candidate
            } else {
                Document::edit_candidate
            };
            edit(
                &self.doc,
                self.editing.edit_id.unwrap(),
                spec,
                &teeth,
                if self.editing.keep_links {
                    self.editing.meets.clone()
                } else {
                    vec![]
                },
                self.editing.override_depth,
            )
        }) {
            Ok(candidate) => {
                let tier = candidate
                    .tiers
                    .iter()
                    .find(|t| Some(t.id) == self.editing.edit_id)
                    .unwrap();
                let solved = tier.spec;
                let error = tier.error.clone();
                let planes = tier.planes.clone();
                self.preview_message = error.unwrap_or_else(|| {
                    format!(
                        "Edit ready · {} dependent tier(s) invalid",
                        candidate.invalid_count()
                    )
                });
                self.preview = Some(Preview {
                    solid: candidate.solid.clone(),
                    display_override: candidate
                        .has_hidden_tiers()
                        .then(|| candidate.display_solid().clone()),
                    removed_volume: 0.0,
                    planes,
                    spec: solved,
                });
                self.spec = solved;
                if !self.editing.override_depth && !self.editing.meets.is_empty() {
                    self.offset_text = format!("{:.4}", solved.offset * MM_PER_UNIT);
                }
                self.preview_key = Some(self.spec);
                self.editing.candidate = Some(candidate);
            }
            Err(e) => {
                self.editing.candidate = None;
                self.preview = None;
                self.preview_message = e;
            }
        }
    }
    pub(super) fn apply_edit(&mut self) {
        if let Some(mut draft) = self.editing.candidate.take() {
            if let Some(t) = draft
                .tiers
                .iter_mut()
                .find(|t| Some(t.id) == self.editing.edit_id)
            {
                t.name = self.editing.name.clone();
                t.instructions = self.editing.instructions.clone();
            }
            let draft = match Document::from_authoring(draft.authoring()) {
                Ok(draft) => draft,
                Err(e) => {
                    self.status = e;
                    return;
                }
            };
            self.doc.apply_candidate(draft);
            let invalid = self.doc.invalid_count();
            self.clear_edit();
            self.reset_preview();
            self.status = if invalid == 0 {
                "Tier edit and dependent regeneration applied as one undo step.".into()
            } else {
                format!(
                    "Edit stored: {invalid} invalid tier(s) must be repaired or deleted. View shows partial geometry."
                )
            };
        }
    }
    pub(super) fn edit_controls(&mut self, ui: &mut egui::Ui) {
        if self.editing.edit_id.is_some() {
            ui.label(RichText::new("EDIT EXISTING TIER").strong().color(amber()));
            ui.add(
                egui::TextEdit::singleline(&mut self.editing.name)
                    .desired_width(ui.available_width())
                    .char_limit(128),
            );
            ui.label("Cutting notes");
            ui.add(
                egui::TextEdit::multiline(&mut self.editing.instructions)
                    .desired_width(ui.available_width())
                    .desired_rows(2)
                    .char_limit(8192),
            );
            ui.label("Integer teeth (explicit list)");
            if ui
                .add(
                    egui::TextEdit::singleline(&mut self.editing.teeth)
                        .desired_width(ui.available_width()),
                )
                .changed()
            {
                self.editing.rotate_ids = false;
                if let Some(first) = self
                    .editing
                    .teeth
                    .split([',', ' ', ';'])
                    .find(|s| !s.is_empty())
                    .and_then(|s| s.parse::<u32>().ok())
                {
                    self.index_text = format_index(first, self.spec.gear);
                }
                self.invalidate();
            }
        }
        if ui
            .raised_button(format!("Meetpoints ({})…", self.editing.meets.len()))
            .part_hover(crate::terms::MEETPOINT, &[crate::terms::Part::Meetpoints])
            .clicked()
        {
            self.editing.meets_window = true;
            self.editing.frost_pick = false;
        }
        if !self.editing.meets.is_empty() {
            let changed=ui.checkbox(&mut self.editing.override_depth,"Override calculated depth").changed()|ui.checkbox(&mut self.editing.keep_links,"Keep persistent links").on_hover_text("Uncheck for an explicit one-time snap; the resulting cut keeps only the calculated depth.").changed();
            if changed {
                self.invalidate();
            }
        }
    }
    fn meet_reference_stages(&self) -> impl Iterator<Item = u64> + Clone + '_ {
        std::iter::once(0)
            .chain(self.doc.tiers.iter().map(|tier| tier.id))
            .take_while(|&id| Some(id) != self.editing.edit_id)
            .filter(|&id| self.doc.stage_solid(id).is_some())
    }

    pub(super) fn meet_pick_stage(&self) -> u64 {
        let stages = self.meet_reference_stages();
        if let Some(pinned) = self.editing.pick_stage
            && stages.clone().any(|id| id == pinned)
        {
            return pinned;
        }
        stages.last().unwrap_or(0)
    }

    fn meet_window(&mut self, ctx: &egui::Context) {
        if !self.editing.meets_window {
            return;
        }
        let reference_stage = self.meet_pick_stage();
        if self
            .editing
            .pick_stage
            .is_some_and(|pinned| pinned != reference_stage)
        {
            self.editing.pick_stage = None;
        }
        let follow_label = if self.editing.edit_id.is_some() {
            "Before this tier"
        } else {
            "Latest committed geometry"
        };
        let stage_label = self.doc.stage_name(reference_stage);
        let mut open = true;
        let mast_left = ctx.content_rect().right() - MAST_PANEL_WIDTH;
        egui::Window::new("Meetpoint relationships").open(&mut open).default_width(310.0).default_pos(egui::pos2(mast_left - 337.0,180.0)).show(ctx,|ui|{
            ui.label("Vertex: the exact corner where several facets meet. Edge: a position along the line between two corners.");
            if let Some((spec, _)) = self.meet_orientation() {
                if spec.angle == 0.0 {
                    ui.label("The table or culet uses the target's height.").part_hover(
                        format!("{}\n\n{}", crate::terms::TABLE, crate::terms::CULET),
                        &[crate::terms::Part::Table, crate::terms::Part::Culet],
                    );
                } else {
                    ui.label(format!("Tooth {} on gear {} controls the meet. The other cuts share its depth.", format_index(spec.index, spec.gear), spec.gear));
                }
                ui.horizontal(|ui| {
                    if ui.raised_small_button("Face cut plane").on_hover_text("Look straight at the first facet's cutting plane.").clicked() {
                        self.align_meet_view(true);
                    }
                    if ui.raised_small_button("Cut profile").on_hover_text("Look across the cutting plane to see its slope and depth.").clicked() {
                        self.align_meet_view(false);
                    }
                });
            }
            let mut pick_stage = self.editing.pick_stage;
            egui::ComboBox::from_label("Reference geometry")
                .selected_text(if self.editing.pick_stage.is_some() { &stage_label } else { follow_label })
                .show_ui(ui, |ui| {
                ui.selectable_value(&mut pick_stage, None, follow_label)
                    .on_hover_text("Follow construction as cuts are committed, edited or undone.");
                for id in self.meet_reference_stages() {
                    ui.selectable_value(&mut pick_stage, Some(id), self.doc.stage_name(id));
                }
            });
            self.editing.pick_stage = pick_stage;
            if self.editing.pick_stage.is_none() {
                ui.small(self.doc.stage_name(self.meet_pick_stage()));
            }
            ui.horizontal(|ui|{
                if ui.add_enabled(self.editing.meets.len()<2,crate::controls::RaisedButton::new("Pick vertex")).clicked(){self.editing.pick=Some(Pick::Vertex);}
                if ui.add_enabled(self.editing.meets.len()<2,crate::controls::RaisedButton::new("Pick edge")).clicked(){self.editing.pick=Some(Pick::Edge);}
                if self.editing.pick.is_some()&&ui.raised_button("Stop picking").clicked(){self.editing.pick=None;}
            });
            if self.editing.pick.is_some(){
                ui.checkbox(&mut self.editing.pick_hidden,"Show hidden targets");
                ui.colored_label(amber(),"Hover a target to preview the cut plane. Click to use it.");
            }
            let orientation = self.meet_orientation();
            let mut remove=None;let mut changed=false;
            for (i,meet) in self.editing.meets.iter_mut().enumerate() {
                ui.separator();ui.horizontal(|ui|{ui.label(format!("Meet {} · {}",i+1,self.doc.stage_name(meet.stage)));if ui.raised_small_button("Delete link").clicked(){remove=Some(i);}});
                let kind = if matches!(meet.target, MeetTarget::Vertex(_)) { "Vertex" } else { "Edge" };
                ui.small(kind);
                let length = edge_length_mm(&self.doc, meet);
                if let MeetTarget::Edge {position,..}=&mut meet.target {
                    ui.horizontal(|ui|{
                        if ui.raised_selectable_label(matches!(position,EdgePosition::Fraction(_)),"% from A").clicked()
                            && let (Some(length), EdgePosition::Millimeters(mm)) = (length, *position) {
                            *position = EdgePosition::Fraction(mm / length);
                            changed = true;
                        }
                        if ui.raised_selectable_label(matches!(position,EdgePosition::Millimeters(_)),"mm from A").clicked()
                            && let (Some(length), EdgePosition::Fraction(fraction)) = (length, *position) {
                            *position = EdgePosition::Millimeters(fraction * length);
                            changed = true;
                        }
                    });
                    match position {
                        EdgePosition::Fraction(f)=>{let mut percent=*f*100.0;if ui.add(egui::DragValue::new(&mut percent).speed(0.1).range(0.0..=100.0).suffix(" %")).changed(){*f=percent/100.0;changed=true;}}
                        EdgePosition::Millimeters(mm)=>{changed|=ui.add(egui::DragValue::new(mm).speed(0.01).range(0.0..=length.unwrap_or(1000.0)).clamp_existing_to_range(false).suffix(" mm")).changed();}
                    }
                    if let Some(length) = length {
                        ui.horizontal_wrapped(|ui| {
                            for (label, fraction) in [("1/4", 0.25), ("1/3", 1.0/3.0), ("1/2", 0.5), ("2/3", 2.0/3.0), ("3/4", 0.75)] {
                                if ui.raised_small_button(label).clicked() {
                                    *position = match position {
                                        EdgePosition::Fraction(_) => EdgePosition::Fraction(fraction),
                                        EdgePosition::Millimeters(_) => EdgePosition::Millimeters(fraction * length),
                                    };
                                    changed = true;
                                }
                            }
                        });
                    }
                }
                match self.doc.resolve_meet(meet) {
                    Ok(point) => {
                        if let Some((spec, normal)) = orientation {
                            ui.small(format!("Calculated depth {:.4} mm", normal.dot(point) * MM_PER_UNIT));
                            if let Some(delta) = meet_index_offset(spec, point) {
                                ui.colored_label(amber(), format!("Target lies {delta:.1}° off the first tooth's centerline. Review the cut preview."));
                            }
                        }
                    }
                    Err(error) => { ui.colored_label(amber(), error); }
                }
            }
            if let Some(i)=remove{self.editing.meets.remove(i);changed=true;}
            if changed{self.invalidate();}
        });
        if !open {
            self.editing.meets_window = false;
            self.editing.pick = None;
        }
    }
    pub(super) fn meet_orientation(&self) -> Option<(CutSpec, Vec3)> {
        let mut spec = self.parse_fields().ok()?;
        spec.offset = 0.0;
        spec.symmetry = 1;
        let normal = spec.planes(0).ok()?.first()?.normal;
        Some((spec, normal))
    }

    fn align_meet_view(&mut self, face_on: bool) {
        let Some((spec, normal)) = self.meet_orientation() else {
            return;
        };
        let phi = std::f64::consts::TAU * (spec.index % spec.gear) as f64 / spec.gear as f64;
        if face_on {
            self.camera.yaw = std::f64::consts::PI - phi;
            self.camera.elevation = normal.z.clamp(-1.0, 1.0).asin();
        } else {
            self.camera.yaw = std::f64::consts::FRAC_PI_2 - phi;
            self.camera.elevation = 0.0;
        }
    }

    fn meet_target_visible(&self, stage: u64, point: Vec3) -> bool {
        if self.editing.pick_hidden {
            return true;
        }
        let (_, _, eye) = self.camera.axes();
        self.doc.stage_solid(stage).is_some_and(|stage| {
            stage.faces.iter().any(|face| {
                face.normal.dot(eye) > 1e-7
                    && (point - face.vertices[0]).dot(face.normal).abs() < 1e-8
            })
        })
    }

    pub(super) fn handle_pick(
        &mut self,
        ui: &egui::Ui,
        rect: egui::Rect,
        response: &egui::Response,
    ) -> Option<Vec3> {
        let mode = self.editing.pick?;
        let clicked = response.clicked();
        let pos = if clicked {
            response.interact_pointer_pos()
        } else {
            response.hover_pos()
        }?;
        let stage = self.meet_pick_stage();
        let project = |p| viewport::project(self.camera, rect, p);
        let (_, _, eye) = self.camera.axes();
        let nearest = |a: &(Vec3, f32, MeetTarget), b: &(Vec3, f32, MeetTarget)| {
            a.1.total_cmp(&b.1)
                .then_with(|| b.0.dot(eye).total_cmp(&a.0.dot(eye)))
        };
        let target = match mode {
            Pick::Vertex => self
                .doc
                .vertex_refs(stage)
                .into_iter()
                .map(|(p, v)| (p, project(p).distance(pos), MeetTarget::Vertex(v)))
                .filter(|(p, distance, _)| *distance < 14.0 && self.meet_target_visible(stage, *p))
                .min_by(nearest),
            Pick::Edge => self
                .doc
                .edge_refs(stage)
                .into_iter()
                .filter(|(a, b, _, _)| self.meet_target_visible(stage, (*a + *b) * 0.5))
                .filter_map(|(a, b, va, vb)| {
                    let start = project(a);
                    let delta = project(b) - start;
                    if delta.length_sq() <= 1.0 {
                        return None;
                    }
                    let fraction = ((pos - start).dot(delta) / delta.length_sq()).clamp(0.0, 1.0);
                    let distance = pos.distance(start + delta * fraction);
                    (distance < 12.0).then_some((
                        a + (b - a) * f64::from(fraction),
                        distance,
                        MeetTarget::Edge {
                            a: va,
                            b: vb,
                            position: EdgePosition::Fraction(f64::from(fraction)),
                        },
                    ))
                })
                .min_by(nearest),
        };
        if clicked {
            if let Some((_, _, target)) = target {
                self.editing.meets.push(Meet { stage, target });
                self.editing.pick = None;
                self.editing.override_depth = false;
                self.invalidate();
                self.status =
                    "Meet added to the pending cut. Review the preview before cutting.".into();
            } else {
                self.status =
                    "No selectable target there. Rotate or zoom to separate the corners and edges."
                        .into();
            }
            ui.ctx().request_repaint();
            return None;
        }
        target.map(|(point, _, _)| point)
    }

    pub(super) fn paint_meets(&self, ui: &egui::Ui, rect: egui::Rect, hover: Option<Vec3>) {
        let p = ui.painter_at(rect);
        let project = |v| viewport::project(self.camera, rect, v);
        let target_color = Color32::from_rgb(178, 140, 205);
        if let Some(pick) = self.editing.pick {
            let stage = self.meet_pick_stage();
            match pick {
                Pick::Vertex => {
                    for (point, _) in self.doc.vertex_refs(stage) {
                        if self.meet_target_visible(stage, point) {
                            p.circle_stroke(
                                project(point),
                                4.0,
                                egui::Stroke::new(1.5, target_color),
                            );
                        }
                    }
                }
                Pick::Edge => {
                    for (a, b, _, _) in self.doc.edge_refs(stage) {
                        if self.meet_target_visible(stage, (a + b) * 0.5) {
                            p.line_segment(
                                [project(a), project(b)],
                                egui::Stroke::new(1.5, target_color),
                            );
                        }
                    }
                }
            }
        }
        if let Some(point) = hover {
            p.circle_filled(project(point), 6.0, amber());
            if let Some((spec, normal)) = self.meet_orientation() {
                let mut summary = format!("Depth {:.4} mm", normal.dot(point) * MM_PER_UNIT);
                if let Some(delta) = meet_index_offset(spec, point) {
                    summary.push_str(&format!(" · {delta:.1}° off first tooth"));
                }
                p.text(
                    rect.left_top() + egui::vec2(18.0, 52.0),
                    egui::Align2::LEFT_TOP,
                    summary,
                    egui::FontId::proportional(12.0),
                    amber(),
                );
            }
        }
        for (i, meet) in self.editing.meets.iter().enumerate() {
            if let Ok(point) = self.doc.resolve_meet(meet) {
                let pt = viewport::project(self.camera, rect, point);
                p.circle_filled(pt, 5.0, Color32::from_rgb(231, 144, 244));
                p.text(
                    pt + egui::vec2(8.0, -8.0),
                    egui::Align2::LEFT_BOTTOM,
                    format!("Meet {}", i + 1),
                    egui::FontId::proportional(12.0),
                    Color32::from_rgb(231, 144, 244),
                );
            }
            if let MeetTarget::Edge { a, b, .. } = &meet.target {
                for (v, label) in [(a, "A"), (b, "B")] {
                    let m = Meet {
                        stage: meet.stage,
                        target: MeetTarget::Vertex(v.clone()),
                    };
                    if let Ok(point) = self.doc.resolve_meet(&m) {
                        p.text(
                            viewport::project(self.camera, rect, point),
                            egui::Align2::CENTER_CENTER,
                            label,
                            egui::FontId::monospace(12.0),
                            Color32::WHITE,
                        );
                    }
                }
            }
        }
    }
}

/// Radial offset from the first cut's azimuth. An intentional asymmetric
/// target can be off-center and still give a useful depth.
fn meet_index_offset(spec: CutSpec, point: Vec3) -> Option<f64> {
    if spec.angle == 0.0 || point.x.hypot(point.y) < 1e-8 {
        return None;
    }
    let tooth_angle = 360.0 / f64::from(spec.gear);
    let azimuth = point.x.atan2(point.y).to_degrees();
    let phi = f64::from(spec.index) * tooth_angle;
    let delta = ((azimuth - phi + 180.0).rem_euclid(360.0) - 180.0).abs();
    (delta > tooth_angle * 0.5).then_some(delta)
}

fn edge_length_mm(doc: &Document, meet: &Meet) -> Option<f64> {
    let MeetTarget::Edge { a, b, .. } = &meet.target else {
        return None;
    };
    let endpoint = |target: &gemcraft::parametric::VertexRef| {
        doc.resolve_meet(&Meet {
            stage: meet.stage,
            target: MeetTarget::Vertex(target.clone()),
        })
        .ok()
    };
    let length = (endpoint(b)? - endpoint(a)?).length() * MM_PER_UNIT;
    (length > 1e-8).then_some(length)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crown_index_six_aligns_the_view_and_flags_a_different_tooth() {
        let mut app = GemCraft::initial_state(None, None, "Headless meetpoint test".into(), false);
        app.doc.set_rough([12.0, 12.0, 10.0]).unwrap();
        let offset = app.doc.depth_limit();
        assert!(offset > 1.75);
        app.spec = CutSpec {
            side: Side::Crown,
            index: 6,
            symmetry: 8,
            angle: 35.0,
            offset,
            ..Default::default()
        };
        app.sync_fields();
        let (spec, normal) = app.meet_orientation().unwrap();
        app.align_meet_view(true);
        assert!((app.camera.axes().2 - normal).length() < 1e-12);
        app.align_meet_view(false);
        assert!(app.camera.axes().2.dot(normal).abs() < 1e-12);
        let heading = Vec3::new(normal.x, normal.y, 0.0);
        assert!(meet_index_offset(spec, heading).is_none());
        assert!((meet_index_offset(spec, Vec3::new(0.0, 1.0, 0.0)).unwrap() - 22.5).abs() < 1e-12);
    }

    #[test]
    fn reference_stage_pins_and_edit_predecessors_survive_document_changes() {
        let mut app = GemCraft::initial_state(None, None, "Headless meetpoint test".into(), false);
        app.doc
            .commit(CutSpec {
                offset: 0.8,
                ..Default::default()
            })
            .unwrap();
        let first = app.doc.tiers[0].id;
        app.doc
            .commit(CutSpec {
                side: Side::Crown,
                offset: 0.8,
                ..Default::default()
            })
            .unwrap();
        let second = app.doc.tiers[1].id;
        assert_eq!(app.meet_pick_stage(), second);
        app.editing.pick_stage = Some(0);
        assert_eq!(app.meet_pick_stage(), 0);
        app.editing.pick_stage = Some(second);
        app.begin_edit(1);
        assert_eq!(app.meet_pick_stage(), first);
        assert_eq!(app.meet_reference_stages().collect::<Vec<_>>(), [0, first]);
        app.clear_edit();
        assert!(app.doc.undo());
        assert_eq!(app.meet_pick_stage(), first);
        assert!(app.doc.redo());
        assert_eq!(app.meet_pick_stage(), second);
    }

    #[test]
    fn front_view_filters_covered_targets_and_can_show_them_explicitly() {
        let mut app = GemCraft::initial_state(None, None, "Headless meetpoint test".into(), false);
        app.camera.yaw = 0.0;
        app.camera.elevation = 0.0;
        let front = Vec3::new(1.0, -1.0, 1.0);
        let rear = Vec3::new(1.0, 1.0, 1.0);
        assert!(app.meet_target_visible(0, front));
        assert!(!app.meet_target_visible(0, rear));
        app.editing.pick_hidden = true;
        assert!(app.meet_target_visible(0, rear));
    }
}
