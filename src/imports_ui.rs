use super::*;
use crate::controls::RaisedUi;
use gemcraft::{
    imports::{self, Conversion, ImportCandidate},
    persistence,
};
use std::sync::mpsc::{self, Receiver};
#[derive(Default)]
pub(super) struct ImportState {
    pub open: bool,
    opening: bool,
    job: Option<Receiver<Result<ImportCandidate, String>>>,
    candidate: Option<ImportCandidate>,
    conversion: Option<Conversion>,
    stamp: Vec<u8>,
    path: Option<PathBuf>,
    gear: u32,
    nearest: bool,
    acknowledge_invalid: bool,
    suggestions: Vec<u32>,
    message: String,
}
impl ImportState {
    /// A conversion preview is ready to apply.
    pub(super) fn preview_ready(&self) -> bool {
        self.conversion.is_some()
    }
}
impl GemCraft {
    pub(super) fn start_datavue_import(&mut self, name: String, bytes: std::sync::Arc<Vec<u8>>) {
        let (tx, rx) = mpsc::channel();
        self.importing = ImportState {
            open: true,
            opening: true,
            job: Some(rx),
            stamp: persistence::encode(&self.doc).unwrap_or_default(),
            ..Default::default()
        };
        self.repair.open = false;
        std::thread::spawn(move || {
            let _ = tx.send(imports::from_bytes("asc", &name, &bytes));
        });
    }
    pub(super) fn source_import_button(&mut self, ui: &mut egui::Ui) {
        if self.doc.imported.is_none() {
            return;
        }
        if ui.raised_button("Import / gear review…").clicked() {
            self.review_import();
        }
        if self.doc.has_source_geometry() {
            ui.label(
                RichText::new("Source planes preserved · integer editing needs review")
                    .small()
                    .color(amber()),
            );
        }
    }
    pub(super) fn review_import(&mut self) {
        let Some(record) = &self.doc.imported else {
            return;
        };
        let candidate = ImportCandidate {
            document: self.doc.working_copy(),
            warnings: record.notes.clone(),
            source_width: 0.,
        };
        self.importing = ImportState {
            open: true,
            gear: self.doc.gear,
            stamp: persistence::encode(&self.doc).unwrap_or_default(),
            suggestions: imports::suggested_gears(&self.doc),
            candidate: Some(candidate),
            ..Default::default()
        };
        self.repair.open = false;
    }
    pub(super) fn start_source_import(&mut self, path: PathBuf) {
        let (tx, rx) = mpsc::channel();
        self.importing = ImportState {
            open: true,
            opening: true,
            job: Some(rx),
            stamp: persistence::encode(&self.doc).unwrap_or_default(),
            path: Some(path.clone()),
            ..Default::default()
        };
        self.repair.open = false;
        std::thread::spawn(move || {
            let _ = tx.send(imports::load(&path));
        });
    }
    pub(super) fn import_tick(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.importing.job else {
            return;
        };
        match job.try_recv() {
            Ok(Ok(candidate)) => {
                self.importing.gear = candidate.document.gear;
                self.importing.suggestions = imports::suggested_gears(&candidate.document);
                self.importing.candidate = Some(candidate);
                self.importing.job = None;
            }
            Ok(Err(error)) => {
                self.importing.job = None;
                self.importing.open = false;
                self.status = format!("Import failed; current design unchanged. {error}");
            }
            Err(mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(50))
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.importing.job = None;
                self.importing.open = false;
                self.status = "Import stopped; current design unchanged.".into();
            }
        }
    }
    pub(super) fn import_scene_document(&self) -> Option<&Document> {
        if !self.importing.open {
            return None;
        }
        self.importing
            .conversion
            .as_ref()
            .map(|c| &c.document)
            .or_else(|| self.importing.candidate.as_ref().map(|c| &c.document))
    }
    fn build_source_conversion(&mut self) {
        self.importing.acknowledge_invalid = false;
        let Some(source) = self.importing.candidate.as_ref() else {
            return;
        };
        match imports::convert(
            &source.document,
            self.importing.gear,
            self.importing.nearest,
        ) {
            Ok(c) => {
                self.importing.message = format!(
                    "Preview: maximum azimuth adjustment {:.9}°; {} additional tier(s); {} invalid tier(s).",
                    c.max_error_degrees,
                    c.split_tiers,
                    c.document.invalid_count()
                );
                self.importing.conversion = Some(c);
            }
            Err(e) => {
                self.importing.conversion = None;
                self.importing.message = e;
            }
        }
    }
    fn apply_source_review(&mut self, editable: bool) {
        if self.importing.stamp != persistence::encode(&self.doc).unwrap_or_default() {
            self.importing.message =
                "The current design changed. Close this review and open it again.".into();
            return;
        }
        let doc = if editable {
            self.importing
                .conversion
                .as_ref()
                .map(|c| c.document.working_copy())
        } else {
            self.importing
                .candidate
                .as_ref()
                .map(|c| c.document.working_copy())
        };
        let Some(doc) = doc else { return };
        if !doc.is_valid() && !self.importing.acknowledge_invalid {
            return;
        }
        if self.importing.opening {
            let original = self.importing.path.clone();
            self.clear_recovery();
            self.doc = doc;
            let lock = self.editing.recovery_lock.take();
            self.editing = editing::Editing::default();
            self.editing.recovery_lock = lock;
            self.editing.saved = vec![];
            self.editing.current = persistence::encode(&self.doc).unwrap();
            self.editing.revision = self.doc.revision;
            self.camera = Camera::default();
            self.selected = None;
            self.spec = CutSpec::default();
            self.spec
                .remap_gear(self.doc.gear)
                .expect("Validated import gear");
            self.reset_preview();
            self.status="Imported as an unsaved GemCraft design. Source file unchanged; use Save as. No meet relationships were inferred.".into();
            if let Some(path) = original {
                self.remember_design(path);
            }
        } else if editable {
            self.doc.apply_candidate(doc);
            self.selected = None;
            self.spec
                .remap_gear(self.doc.gear)
                .expect("Validated conversion gear");
            self.reset_preview();
            self.status = format!(
                "Reviewed source directions converted as one undo step. {} invalid tier(s) retained for repair/deletion.",
                self.doc.invalid_count()
            );
        }
        self.importing = ImportState::default();
    }
    pub(super) fn import_diagnostics(&self) -> serde_json::Value {
        let status = |doc: &Document, gear| {
            imports::gear_status(doc,gear).ok().map(|s|serde_json::json!({"checked":s.checked,"off_tooth":s.off_tooth,"worst_error_degrees":s.worst_error_degrees}))
        };
        serde_json::json!({"open":self.importing.open,"opening":self.importing.opening,"loading":self.importing.job.is_some(),"path":self.importing.path,"source_geometry":self.doc.has_source_geometry(),"gear":self.importing.gear,"nearest":self.importing.nearest,"proposed":self.importing.conversion.is_some(),"message":self.importing.message,"preview_volume":self.import_scene_document().map(|d|d.solid.volume()),"compatibility":status(&self.doc,self.doc.gear),"suggestions":self.importing.suggestions,"candidate":self.importing.candidate.as_ref().map(|c|serde_json::json!({"format":c.document.imported.as_ref().map(|r|&r.format),"title":c.document.title,"tiers":c.document.tiers.len(),"facets":c.document.tiers.iter().map(|t|t.facets.len()).sum::<usize>(),"gear_status":status(&c.document,self.importing.gear)}))})
    }
    pub(super) fn import_dialog(&mut self, ctx: &egui::Context) {
        if !self.importing.open {
            return;
        }
        let mut open = true;
        egui::Window::new("Import / gear review · source geometry preserved")
            .open(&mut open)
            .default_width(500.)
            .default_height((ctx.content_rect().height() - 130.).clamp(300., 820.))
            .default_pos(egui::pos2(20., 100.))
            .max_height(ctx.content_rect().height() - 130.)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("import_body")
                    // Leaves room for the step 3 heading and the footer buttons
                    // inside whatever height the window currently has.
                    .max_height(
                        (ui.available_height() - 80.)
                            .min(ctx.content_rect().height() - 300.)
                            .max(140.),
                    )
                    .show(ui, |ui| self.import_review_body(ui));
                ui.separator();
                crate::controls::step_heading(
                    ui,
                    3,
                    if self.importing.conversion.is_some() {
                        crate::controls::Step::Current
                    } else {
                        crate::controls::Step::Waiting
                    },
                    if self.importing.opening {
                        "Open the editable copy"
                    } else {
                        "Apply the reviewed conversion"
                    },
                );
                ui.horizontal_wrapped(|ui| {
                    let invalid = self
                        .importing
                        .candidate
                        .as_ref()
                        .is_some_and(|c| !c.document.is_valid());
                    if self.importing.opening
                        && ui
                            .add_enabled(
                                self.importing.candidate.is_some()
                                    && (!invalid || self.importing.acknowledge_invalid),
                                crate::controls::RaisedButton::new("Open source geometry"),
                            )
                            .clicked()
                    {
                        self.apply_source_review(false);
                    }
                    let valid = self.importing.conversion.as_ref().is_some_and(|c| {
                        c.document.is_valid() || self.importing.acknowledge_invalid
                    });
                    if ui
                        .add_enabled(
                            valid,
                            crate::controls::RaisedButton::new(if self.importing.opening {
                                "Open editable copy"
                            } else {
                                "Apply reviewed conversion"
                            }),
                        )
                        .clicked()
                    {
                        self.apply_source_review(true);
                    }
                    if ui
                        .raised_button(if self.importing.opening {
                            "Cancel import"
                        } else {
                            "Keep source / close"
                        })
                        .clicked()
                    {
                        self.importing = ImportState::default();
                    }
                });
            });
        if !open {
            self.importing = ImportState::default();
        }
    }
    fn import_review_body(&mut self, ui: &mut egui::Ui) {
        if self.importing.job.is_some() {
            ui.label("Reading source geometry in the background… Current design is unchanged.");
            return;
        }
        let Some(candidate) = &self.importing.candidate else {
            return;
        };
        ui.heading(&candidate.document.title);
        ui.label(format!(
            "{} source tiers; {} facets; {} invalid tier(s)",
            candidate.document.tiers.len(),
            candidate
                .document
                .tiers
                .iter()
                .map(|t| t.facets.len())
                .sum::<usize>(),
            candidate.document.invalid_count()
        ));
        let points = candidate.document.solid.vertices();
        let width = (points.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max)
            - points.iter().map(|p| p.x).fold(f64::INFINITY, f64::min))
            * MM_PER_UNIT;
        ui.label(format!("Current X width: {width:.3} mm. Initial imports use 10 mm because source units are unspecified."));
        ui.label("Source planes are retained without tooth rounding until you explicitly convert them. Authoring indices remain integers. New meet relationships must be selected by you.");
        let mut changed = false;
        // Numbered steps: choose a gear, preview the copy, apply it (in the footer).
        let status = imports::gear_status(&candidate.document, self.importing.gear).ok();
        let gear_ready = status
            .as_ref()
            .is_some_and(|s| s.checked == 0 || s.compatible())
            || self.importing.nearest;
        let previewed = self.importing.conversion.is_some();
        use crate::controls::{Step, step_heading};
        step_heading(
            ui,
            1,
            if gear_ready {
                Step::Done
            } else {
                Step::Current
            },
            "Choose a gear",
        )
        .on_hover_text(
            "The index gear (number of teeth) your faceting machine will use. Every facet's \
             direction around the stone must land on one of its teeth.",
        );
        ui.horizontal(|ui| {
            ui.label("Conversion gear (integer teeth)")
                .on_hover_text(crate::terms::GEAR);
            changed |=
                authoring_gear_picker(ui, &mut self.importing.gear, "import_conversion_gear");
        });
        if let Ok(status) = imports::gear_status(&candidate.document, self.importing.gear) {
            if status.checked == 0 {
                ui.label("Source tiers have already been converted to editable integer indices.");
            } else if status.compatible() {
                ui.colored_label(
                    accent(),
                    format!(
                        "All {} source directions fit gear {} within {:.7}° tolerance.",
                        status.checked,
                        status.gear,
                        imports::DIRECTION_TOLERANCE_DEGREES
                    ),
                );
            } else {
                ui.colored_label(amber(),format!("{} of {} source directions are between teeth on gear {}. Largest nearest-tooth adjustment {:.6}°.",status.off_tooth,status.checked,status.gear,status.worst_error_degrees));
            }
        }
        ui.horizontal_wrapped(|ui| {
            ui.label("Compatible gears:");
            if self.importing.suggestions.is_empty() {
                ui.label("none of the available standard gears fit (maximum 360)");
            }
            for gear in &self.importing.suggestions {
                if ui.raised_small_button(gear.to_string()).clicked() {
                    self.importing.gear = *gear;
                    changed = true;
                }
            }
        });
        let gear = self.importing.gear;
        let fits = imports::gear_status(&candidate.document, gear).is_ok_and(|s| s.compatible());
        changed |= ui
            .checkbox(
                &mut self.importing.nearest,
                "Explicitly preview nearest-tooth adjustment when needed",
            )
            .on_hover_text(
                "Off: conversion only proceeds when every facet sits exactly on a tooth of the \
                 chosen gear, so the stone is unchanged.\n\nOn: facets that fall between teeth \
                 are rotated to the nearest tooth. This changes the cut; review the preview \
                 before applying.",
            )
            .changed();
        ui.indent("nearest_tooth_help", |ui| {
            let note = |ui: &mut egui::Ui, text: String| {
                ui.label(RichText::new(text).color(muted()));
            };
            note(
                ui,
                "Converting keeps every facet's angle and depth exactly. Only its direction \
                 around the stone has to land on an index tooth."
                    .into(),
            );
            note(
                ui,
                format!(
                    "• Off (recommended): if any facet falls between teeth on gear {gear}, the \
                     preview is refused. Pick a compatible gear instead and the result is exact."
                ),
            );
            note(
                ui,
                format!(
                    "• On: facets between teeth are snapped to the nearest tooth, turning each by \
                     up to {:.3}° on gear {gear}. This changes the stone: meetpoints can open up \
                     and volume can shift.",
                    180. / f64::from(gear.max(1))
                ),
            );
            if fits {
                note(
                    ui,
                    format!("Gear {gear} fits every facet, so this option has no effect here."),
                );
            }
            note(
                ui,
                "Nothing changes until you review the preview and press Apply reviewed \
                 conversion (one undo step)."
                    .into(),
            );
        });
        if changed {
            self.importing.conversion = None;
            self.importing.message.clear();
        }
        ui.collapsing("Import report and preserved data", |ui| {
            for warning in &candidate.warnings {
                ui.label(warning);
            }
        });
        step_heading(
            ui,
            2,
            match (previewed, gear_ready) {
                (true, _) => Step::Done,
                (false, true) => Step::Current,
                (false, false) => Step::Waiting,
            },
            "Preview the editable copy",
        );
        if ui
            .raised_button("Preview editable integer-index copy")
            .on_hover_text(
                "Builds the converted design without changing yours, and reports the volume \
                 change and each facet's adjustment.",
            )
            .clicked()
        {
            self.build_source_conversion();
        }
        ui.colored_label(amber(), &self.importing.message);
        if let Some(c) = &self.importing.conversion {
            ui.label(format!(
                "Proposed volume change: {:.6}%",
                (c.document.solid.volume()
                    / self
                        .importing
                        .candidate
                        .as_ref()
                        .unwrap()
                        .document
                        .solid
                        .volume()
                    - 1.)
                    * 100.
            ));
            ui.collapsing("Proposed facet changes", |ui| {
                for change in &c.changes {
                    ui.label(change);
                }
                for tier in &c.document.tiers {
                    if let Some(e) = &tier.error {
                        ui.colored_label(amber(), format!("{}: {e}", tier.name));
                    }
                }
            });
        }
        if self.import_scene_document().is_some_and(|d| !d.is_valid())
            || self
                .importing
                .candidate
                .as_ref()
                .is_some_and(|c| !c.document.is_valid())
        {
            ui.checkbox(
                &mut self.importing.acknowledge_invalid,
                "Retain invalid tiers for explicit repair/deletion",
            );
        }
    }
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
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                events,
                ..Default::default()
            },
            |ui| app.draw(ui),
        );
        out.textures_delta.clear();
        out
    }
    fn point(out: &egui::FullOutput, text: &str) -> egui::Pos2 {
        out.shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t)
                    if t.galley.text() == text
                        && s.clip_rect.contains(t.pos + t.galley.size() * 0.5) =>
                {
                    Some(t.pos + t.galley.size() * 0.5)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing visible {text}"))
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
    fn prepare(app: &mut GemCraft) {
        let candidate = imports::load(std::path::Path::new(
            "tests/fixtures/interchange/off_tooth.asc",
        ))
        .unwrap();
        app.importing = ImportState {
            open: true,
            opening: true,
            gear: 96,
            stamp: persistence::encode(&app.doc).unwrap(),
            suggestions: imports::suggested_gears(&candidate.document),
            candidate: Some(candidate),
            path: Some("tests/fixtures/interchange/off_tooth.asc".into()),
            ..Default::default()
        };
    }
    #[test]
    fn nearest_tooth_option_explains_what_it_changes() {
        let size = Vec2::new(1264., 900.);
        let mut app = app();
        let ctx = egui::Context::default();
        prepare(&mut app);
        let texts = |out: &egui::FullOutput| -> Vec<String> {
            out.shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Text(t) => Some(t.galley.text().to_owned()),
                    _ => None,
                })
                .collect()
        };
        for _ in 0..3 {
            frame(&ctx, &mut app, size, vec![]);
        }
        // Gear 96 does not fit this fixture; 80 does.
        let out = frame(&ctx, &mut app, size, vec![]);
        let shown = texts(&out);
        assert!(
            shown
                .iter()
                .any(|t| t.contains("turning each by up to 1.875° on gear 96"))
        );
        assert!(shown.iter().any(|t| t.starts_with("• Off (recommended)")));
        assert!(!shown.iter().any(|t| t.contains("has no effect here")));
        app.importing.gear = 80;
        for _ in 0..2 {
            frame(&ctx, &mut app, size, vec![]);
        }
        let out = frame(&ctx, &mut app, size, vec![]);
        let shown = texts(&out);
        assert!(shown.iter().any(|t| t.contains("up to 2.250° on gear 80")));
        assert!(
            shown
                .iter()
                .any(|t| t == "Gear 80 fits every facet, so this option has no effect here.")
        );
    }
    #[test]
    fn optimizer_sends_source_geometry_designs_to_import_review() {
        let size = Vec2::new(1264., 680.);
        let mut app = app();
        let ctx = egui::Context::default();
        prepare(&mut app);
        for _ in 0..3 {
            frame(&ctx, &mut app, size, vec![]);
        }
        let out = frame(&ctx, &mut app, size, vec![]);
        click(&ctx, &mut app, size, point(&out, "Open source geometry"));
        assert!(app.doc.has_source_geometry());
        app.importing.open = false;
        let settings = app.optics.settings.clone();
        app.auto_optimizer.open_from(&settings);
        for _ in 0..3 {
            frame(&ctx, &mut app, size, vec![]);
        }
        let out = frame(&ctx, &mut app, size, vec![]);
        assert!(app.auto_optimizer.preparation.diagnostics()["blocked"] == true);
        click(
            &ctx,
            &mut app,
            size,
            point(&out, "Open Import / gear review…"),
        );
        frame(&ctx, &mut app, size, vec![]);
        assert!(
            app.importing.open,
            "Import / gear review opens from the optimizer"
        );
        assert!(
            app.doc.has_source_geometry(),
            "Opening the review changes nothing"
        );
    }
    #[test]
    fn source_open_preserves_geometry_and_conversion_is_explicit_one_step_undo() {
        for size in [Vec2::new(1264., 680.), Vec2::new(5120., 1440.)] {
            let mut app = app();
            let ctx = egui::Context::default();
            prepare(&mut app);
            let cube = persistence::encode(&app.doc).unwrap();
            assert!(app.import_scene_document().is_some());
            assert!(app.doc.tiers.is_empty());
            assert!(app.importing.suggestions.contains(&80));
            for _ in 0..3 {
                frame(&ctx, &mut app, size, vec![]);
            }
            let out = frame(&ctx, &mut app, size, vec![]);
            let p = point(&out, "Open source geometry");
            assert!(p.y < size.y);
            click(&ctx, &mut app, size, p);
            assert!(app.doc.has_source_geometry());
            assert!(app.dirty());
            assert!(app.editing.path.is_none());
            assert_ne!(persistence::encode(&app.doc).unwrap(), cube);
            let source = persistence::encode(&app.doc).unwrap();
            let volume = app.doc.solid.volume();
            app.review_import();
            app.importing.gear = 80;
            app.build_source_conversion();
            assert_eq!(persistence::encode(&app.doc).unwrap(), source);
            assert!(
                app.importing
                    .conversion
                    .as_ref()
                    .unwrap()
                    .document
                    .is_valid()
            );
            for _ in 0..3 {
                frame(&ctx, &mut app, size, vec![]);
            }
            let out = frame(&ctx, &mut app, size, vec![]);
            let p = point(&out, "Apply reviewed conversion");
            assert!(p.y < size.y);
            click(&ctx, &mut app, size, p);
            assert!(!app.doc.has_source_geometry());
            assert_eq!(app.doc.gear, 80);
            assert!((app.doc.solid.volume() - volume).abs() < 1e-8);
            app.undo();
            assert_eq!(persistence::encode(&app.doc).unwrap(), source);
            assert!(app.doc.has_source_geometry());
        }
    }
    #[test]
    fn stale_source_review_and_cancel_leave_the_document_intact() {
        let mut app = app();
        prepare(&mut app);
        app.doc.set_rough([12., 10., 10.]).unwrap();
        let before = persistence::encode(&app.doc).unwrap();
        app.apply_source_review(false);
        assert_eq!(persistence::encode(&app.doc).unwrap(), before);
        assert!(app.importing.message.contains("changed"));
        app.importing = ImportState::default();
        prepare(&mut app);
        let ctx = egui::Context::default();
        let size = Vec2::new(1264., 680.);
        for _ in 0..3 {
            frame(&ctx, &mut app, size, vec![]);
        }
        let out = frame(&ctx, &mut app, size, vec![]);
        click(&ctx, &mut app, size, point(&out, "Cancel import"));
        assert!(!app.importing.open);
        assert_eq!(persistence::encode(&app.doc).unwrap(), before);
    }
    #[test]
    fn background_import_failure_keeps_the_existing_dirty_design() {
        let mut app = app();
        let ctx = egui::Context::default();
        app.offset_text = "5.0000".into();
        app.commit();
        let before = persistence::encode(&app.doc).unwrap();
        app.start_source_import(PathBuf::from("tests/fixtures/interchange/missing.asc"));
        for _ in 0..200 {
            app.import_tick(&ctx);
            if app.importing.job.is_none() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert!(!app.importing.open);
        assert!(app.status.contains("unchanged"));
        assert_eq!(persistence::encode(&app.doc).unwrap(), before);
    }
    #[test]
    fn accepting_import_removes_an_obsolete_owned_recovery_and_new_data_can_recover() {
        let folder =
            std::env::temp_dir().join(format!("gemcraft-import-recovery-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let mut app = GemCraft::initial_state(Some(folder.clone()), None, "test".into(), false);
        let ctx = egui::Context::default();
        app.offset_text = "5.0000".into();
        app.commit();
        app.file_tick(&ctx);
        app.write_recovery();
        assert!(folder.join("recovery.gemcraft").exists());
        prepare(&mut app);
        app.apply_source_review(false);
        assert!(!folder.join("recovery.gemcraft").exists());
        assert!(app.editing.recovery_lock.is_some());
        app.write_recovery();
        let recovered = persistence::load(&folder.join("recovery.gemcraft")).unwrap();
        assert!(recovered.has_source_geometry());
        assert_eq!(recovered.authoring(), app.doc.authoring());
        drop(app);
        fs::remove_dir_all(folder).unwrap();
    }
    #[test]
    fn native_save_never_overwrites_an_interchange_source_path() {
        let mut app = app();
        let path = std::env::temp_dir().join(format!(
            "gemcraft-preserve-source-{}.gcs",
            std::process::id()
        ));
        fs::write(&path, b"original source").unwrap();
        app.editing.path = Some(path.clone());
        assert!(!app.save_native(false));
        assert_eq!(fs::read(&path).unwrap(), b"original source");
        fs::remove_file(path).unwrap();
    }
    #[test]
    fn encoding_failure_stays_dirty_and_does_not_replace_a_usable_recovery() {
        let folder =
            std::env::temp_dir().join(format!("gemcraft-encoding-recovery-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let mut app = GemCraft::initial_state(Some(folder.clone()), None, "test".into(), false);
        prepare(&mut app);
        app.apply_source_review(false);
        app.write_recovery();
        let snapshot = fs::read(folder.join("recovery.gemcraft")).unwrap();
        app.doc.title = "x".repeat(600);
        app.doc.revision += 1;
        let ctx = egui::Context::default();
        app.file_tick(&ctx);
        assert!(app.dirty());
        assert!(app.status.contains("cannot be saved"));
        app.write_recovery();
        assert_eq!(
            fs::read(folder.join("recovery.gemcraft")).unwrap(),
            snapshot
        );
        app.request_action(editing::Action::New, &ctx);
        assert!(app.editing.pending_action.is_some());
        drop(app);
        fs::remove_dir_all(folder).unwrap();
    }
}
