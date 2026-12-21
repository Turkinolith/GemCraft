use crate::{
    controls::{RaisedButton, RaisedUi},
    optical_ui::OpticalView,
    optimizer_ui::ApplyCandidate,
    range_bar::RangeBar,
};
use eframe::{egui, egui_wgpu};
use gemcraft::{
    auto_optimizer::{self, Objective, Proposal},
    optics::OpticalSettings,
    optimizer::{self, GridConfig, Ratios},
    parametric::Document,
    tilt_gpu::Analyzer,
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};

pub enum Action {
    Apply(ApplyCandidate),
    Manual {
        candidate: ApplyCandidate,
        ratios: Ratios,
        settings: OpticalSettings,
    },
}
enum Message {
    Progress(usize, String),
    Done(Result<Box<Proposal>, String>),
}
struct Job {
    receiver: mpsc::Receiver<Message>,
    cancel: Arc<AtomicBool>,
}
pub struct AutoOptimizer {
    pub open: bool,
    pub detached: bool,
    pub preparation: crate::optimizer_ready_ui::Preparation,
    objective: Objective,
    grid: GridConfig,
    settings: OpticalSettings,
    shared_name: String,
    state: Option<egui_wgpu::RenderState>,
    preview: OpticalView,
    source: Vec<u8>,
    key: Vec<u8>,
    job: Option<Job>,
    proposal: Option<Proposal>,
    pavilion: RangeBar,
    crown: RangeBar,
    show_original: bool,
    message: String,
    evaluated: usize,
    /// Set when the user asks to convert preserved source directions; the app
    /// opens Import / gear review and clears it.
    pub review_import: bool,
    /// Import / gear review state the app reports each frame: (window open,
    /// conversion preview ready), so the numbered steps can show progress.
    pub import_progress: (bool, bool),
    pub apply_rect: Option<egui::Rect>,
    pub manual_rect: Option<egui::Rect>,
    pub reject_rect: Option<egui::Rect>,
    pub preview_rect: Option<egui::Rect>,
    pub appearance_rects: [Option<egui::Rect>; 4],
    native_viewport: bool,
}
impl Default for AutoOptimizer {
    fn default() -> Self {
        Self {
            open: false,
            detached: true,
            preparation: Default::default(),
            objective: Objective::FaceUp,
            grid: GridConfig::default(),
            settings: Default::default(),
            shared_name: String::new(),
            state: None,
            preview: Default::default(),
            source: vec![],
            key: vec![],
            job: None,
            proposal: None,
            pavilion: Default::default(),
            crown: Default::default(),
            show_original: false,
            message:
                "Choose an objective, then Find best angles. Only the committed design is evaluated."
                    .into(),
            evaluated: 0,
            review_import: false,
            import_progress: (false, false),
            apply_rect: None,
            manual_rect: None,
            reject_rect: None,
            preview_rect: None,
            appearance_rects: [None; 4],
            native_viewport: false,
        }
    }
}
impl Drop for AutoOptimizer {
    fn drop(&mut self) {
        self.cancel();
    }
}
impl AutoOptimizer {
    pub fn sync_material(&mut self, m: &gemcraft::material::GemMaterial) {
        self.shared_name = m.name.clone();
        let before = (
            self.settings.ior,
            self.settings.dispersion_bg,
            self.settings.stone_color_srgb,
        );
        m.apply_optics(&mut self.settings);
        if self.open
            && before
                != (
                    self.settings.ior,
                    self.settings.dispersion_bg,
                    self.settings.stone_color_srgb,
                )
        {
            self.preview.settings.ior = self.settings.ior;
            self.preview.settings.dispersion_bg = self.settings.dispersion_bg;
            self.preview.settings.stone_color_srgb = self.settings.stone_color_srgb;
            self.clear();
            self.message = "Shared material changed. Find a new suggestion before applying.".into();
        }
    }
    /// The preview shows the shared material and lighting. The app calls this
    /// before each frame and copies lighting changed here back afterwards.
    pub fn follow_appearance(&mut self, shared: &OpticalSettings) {
        if self.preview.settings != *shared {
            self.preview.settings = shared.clone();
        }
    }
    pub fn appearance(&self) -> &OpticalSettings {
        &self.preview.settings
    }
    pub fn set_gpu(&mut self, state: egui_wgpu::RenderState) {
        self.preview.gpu = Some(gemcraft::optical_gpu::GpuPreview::new(state.clone()));
        self.state = Some(state);
    }
    pub fn open_from(&mut self, settings: &OpticalSettings) {
        self.preparation.reset();
        self.clear();
        self.open = true;
        self.settings = settings.clone();
        self.preview.settings = settings.clone();
        self.show_original = false;
        self.message =
            "Choose an objective, then Find best angles. Only the committed design is evaluated."
                .into();
    }
    fn cancel(&mut self) {
        if let Some(j) = self.job.take() {
            j.cancel.store(true, Ordering::Release);
        }
    }
    fn clear(&mut self) {
        self.cancel();
        self.proposal = None;
        self.source.clear();
        self.key.clear();
        self.evaluated = 0;
    }
    fn key_for(&self, doc: &Document) -> Vec<u8> {
        let mut key = optimizer::source_key(doc);
        key.extend(format!("{:?}{:?}{}", self.objective, self.grid, self.settings.ior).bytes());
        if self.objective == Objective::Fire {
            key.extend(self.settings.dispersion_bg.to_le_bytes());
        }
        key
    }
    fn reconcile(&mut self, doc: &Document) {
        if !self.key.is_empty() && self.key != self.key_for(doc) {
            self.clear();
            self.message =
                "Design or search inputs changed. The previous suggestion was discarded.".into();
        }
        loop {
            match self.job.as_ref().map(|j| j.receiver.try_recv()) {
                Some(Ok(Message::Progress(n, s))) => {
                    self.evaluated = n;
                    self.message = s;
                }
                Some(Ok(Message::Done(result))) => {
                    self.job = None;
                    match result {
                        Ok(p) => {
                            self.evaluated = p.evaluated;
                            self.message = if p.document.is_some() {
                                "Suggestion only. Review the result, then Apply, Reject, or Modify manually.".into()
                            } else if p.rejected > 0 && p.rejected + 2 >= p.evaluated {
                                // Only the source (searched and verified) was measured.
                                format!(
                                    "None of the {} trial designs could be measured, so nothing was compared. Your design is unchanged. Reason for the first: {}",
                                    p.rejected,
                                    p.first_rejection.as_deref().unwrap_or("unknown")
                                )
                            } else {
                                "No verified improvement found in this bounded search. Your design is unchanged.".into()
                            };
                            self.preview.reset_candidate_camera();
                            self.proposal = Some(*p);
                        }
                        Err(e) => self.message = e,
                    }
                    break;
                }
                Some(Err(mpsc::TryRecvError::Disconnected)) => {
                    self.cancel();
                    self.message = "Search worker ended without a result.".into();
                    break;
                }
                _ => break,
            }
        }
    }
    pub fn start(&mut self, ctx: &egui::Context, doc: &Document) {
        self.clear();
        if let Some(reason) = self.blocker(doc) {
            self.message = reason;
            return;
        }
        let Some(state) = self.state.clone() else {
            return;
        };
        self.source = optimizer::source_key(doc);
        self.key = self.key_for(doc);
        let source = doc.working_copy();
        let grid = self.grid;
        let objective = self.objective;
        let material = [self.settings.ior, self.settings.dispersion_bg];
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        let (tx, receiver) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let cancelled = || stop.load(Ordering::Acquire);
            let result = Analyzer::new(state.device, state.queue).and_then(|analyzer| {
                auto_optimizer::search(
                    &source,
                    grid,
                    objective,
                    |d, res| {
                        auto_optimizer::measure(&analyzer, d, material, objective, res, &cancelled)
                    },
                    cancelled,
                    |n, s| {
                        let _ = tx.send(Message::Progress(n, s.into()));
                        ctx.request_repaint();
                    },
                )
            });
            if !cancelled() {
                let _ = tx.send(Message::Done(result.map(Box::new)));
                ctx.request_repaint();
            }
        });
        self.job = Some(Job { receiver, cancel });
        self.message = "Preparing optical analysis…".into();
    }
    /// Why a search cannot start right now, shown beside the disabled button.
    fn blocker(&self, doc: &Document) -> Option<String> {
        if let Err(e) = self
            .grid
            .validate()
            .and_then(|_| optimizer::girdle_band(doc).map(|_| ()))
        {
            return Some(e);
        }
        if self.objective == Objective::Fire {
            if self.settings.dispersion_bg <= 0. {
                return Some(format!(
                    "{} has no fire value (dispersion 0), so there is nothing to optimize. Choose a \
                     stone with fire, such as Cubic Zirconia, in the main Material panel.",
                    self.material_name()
                ));
            }
            if let Err(e) =
                auto_optimizer::fire_indices(self.settings.ior, self.settings.dispersion_bg)
            {
                return Some(e);
            }
        }
        if self.state.is_none() {
            return Some(
                "A compatible graphics processor is required for automatic optimization.".into(),
            );
        }
        None
    }
    fn material_name(&self) -> &str {
        if self.shared_name.is_empty() {
            "This design's material"
        } else {
            &self.shared_name
        }
    }
    fn can_use(&self, doc: &Document, allowed: bool) -> bool {
        allowed
            && self.job.is_none()
            && self.key == self.key_for(doc)
            && self
                .proposal
                .as_ref()
                .is_some_and(|p| p.document.as_ref().is_some_and(Document::is_valid))
    }
    fn take_action(&mut self, doc: &Document, allowed: bool, manual: bool) -> Option<Action> {
        if !self.can_use(doc, allowed) {
            return None;
        }
        let p = self.proposal.as_mut()?;
        let candidate = ApplyCandidate {
            document: p.document.take()?,
            source: self.source.clone(),
        };
        let action = if manual {
            Action::Manual {
                candidate,
                ratios: p.ratios,
                settings: self.settings.clone(),
            }
        } else {
            Action::Apply(candidate)
        };
        self.open = false;
        self.cancel();
        Some(action)
    }
    pub fn viewport_id() -> egui::ViewportId {
        egui::ViewportId::from_hash_of("gemcraft_auto_optimizer")
    }
    pub fn viewport_builder() -> egui::ViewportBuilder {
        egui::ViewportBuilder::default()
            .with_title("GemCraft - Optimize for...")
            .with_inner_size([1100., 850.])
            .with_min_inner_size([720., 560.])
            .with_resizable(true)
            .with_maximize_button(true)
    }
    pub fn window(&mut self, ctx: &egui::Context, doc: &Document, allowed: bool) -> Option<Action> {
        if !self.open {
            return None;
        }
        self.reconcile(doc);
        let mut close = false;
        let mut choice = None;
        self.native_viewport = self.detached && !ctx.embed_viewports();
        if self.native_viewport {
            ctx.show_viewport_immediate(
                Self::viewport_id(),
                Self::viewport_builder(),
                |ui, class| {
                    self.native_viewport = class == egui::ViewportClass::Immediate;
                    if ui.input(|i| i.viewport().close_requested()) {
                        close = true;
                        return;
                    }
                    egui::CentralPanel::default()
                        .frame(
                            egui::Frame::new()
                                .fill(ui.visuals().panel_fill)
                                .inner_margin(8),
                        )
                        .show(ui, |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("auto_optimizer_content")
                                .show(ui, |ui| {
                                    choice = self.content(ui, doc, allowed, &mut close);
                                });
                        });
                },
            );
        } else {
            let mut open = true;
            egui::Window::new("Optimize for…")
                .id(egui::Id::new("auto_optimizer"))
                .open(&mut open)
                .default_size([1100., (ctx.content_rect().height() - 60.).clamp(420., 850.)])
                .min_width(680.)
                .max_size(
                    (ctx.content_rect().size() - egui::vec2(24., 35.)).max(egui::vec2(680., 420.)),
                )
                .vscroll(true)
                .show(ctx, |ui| {
                    choice = self.content(ui, doc, allowed, &mut close);
                });
            close |= !open;
        }
        let action = choice.and_then(|manual| self.take_action(doc, allowed, manual));
        if close {
            self.clear();
            self.preparation.cancel();
            self.open = false;
        }
        if !self.open {
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        }
        action
    }
    fn content(
        &mut self,
        ui: &mut egui::Ui,
        doc: &Document,
        allowed: bool,
        close: &mut bool,
    ) -> Option<bool> {
        let ctx = ui.ctx().clone();
        self.reconcile(doc);
        let blocker = self.blocker(doc);
        let material_issue = self.objective == Objective::Fire
            && (self.settings.dispersion_bg <= 0.
                || auto_optimizer::fire_indices(self.settings.ior, self.settings.dispersion_bg)
                    .is_err());
        let source = doc.has_source_geometry();
        let (review_open, preview_ready) = self.import_progress;
        let skipped = !source && doc.imported.is_none();
        let states = steps(&[
            !material_issue,
            !source || review_open || preview_ready,
            !source || preview_ready,
            !source,
            self.proposal.is_some(),
            false,
        ]);
        let conversion = |i: usize| {
            if skipped {
                crate::controls::Step::Skipped
            } else {
                states[i]
            }
        };
        let step = crate::controls::step_heading;

        step(ui, 1, states[0], "Choose the goal and material");
        ui.indent("auto_step_1", |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label("Optimize for");
                egui::ComboBox::from_id_salt("auto_objective")
                    .selected_text(self.objective.name())
                    .show_ui(ui, |ui| {
                        for objective in Objective::ALL {
                            ui.selectable_value(&mut self.objective, objective, objective.name())
                                .on_hover_text(objective_term(objective));
                        }
                    });
                ui.label(
                    egui::RichText::new(format!(
                        "Material: {} · RI {:.3} · Fire {:.3}",
                        self.material_name(),
                        self.settings.ior,
                        self.settings.dispersion_bg
                    ))
                    .strong(),
                )
                .on_hover_text(format!(
                    "Scored with the design's material from the main Material panel.\n\n{}\n\n{}",
                    crate::terms::RI,
                    crate::terms::DISPERSION
                ));
                if ui
                    .raised_button(if self.native_viewport {
                        "Dock in workspace"
                    } else {
                        "Open separate window"
                    })
                    .clicked()
                {
                    self.detached = !self.native_viewport;
                    ctx.request_repaint_of(egui::ViewportId::ROOT);
                }
            });
            ui.small(self.objective.description());
            ui.small("Change the material in the main Material panel; the score uses its refractive index and fire.");
            if material_issue && let Some(reason) = &blocker {
                ui.colored_label(crate::viewport::amber(), reason);
            }
        });

        step(ui, 2, conversion(1), "Open Import / gear review");
        ui.indent("auto_step_2", |ui| {
            if source {
                // Library and other imported designs keep their source facet directions;
                // conversion to gear-index tiers happens in Import / gear review.
                ui.colored_label(
                    crate::viewport::amber(),
                    "This imported design still uses its original facet directions. The optimizer \
                     needs them converted to gear-index tiers.",
                );
                if ui.raised_button("Open Import / gear review…").clicked() {
                    self.review_import = true;
                }
            } else if skipped {
                ui.small("This design already uses gear-index tiers.");
            } else {
                ui.small("Facets are on gear-index tiers.");
            }
        });
        step(ui, 3, conversion(2), "Preview the integer-index copy");
        ui.indent("auto_step_3", |ui| {
            ui.small(
                "In Import / gear review: choose a gear, then Preview editable integer-index copy.",
            );
        });
        step(ui, 4, conversion(3), "Apply the reviewed conversion");
        ui.indent("auto_step_4", |ui| {
            ui.small("In Import / gear review: Apply reviewed conversion. It is one undo step.");
        });

        step(
            ui,
            5,
            states[4],
            &format!("Find best angles for {}", short_name(self.objective)),
        );
        ui.indent("auto_step_5", |ui| {
            ui.small("Adjusts crown/pavilion tangent ratios and linked depths. Outline, girdle, index teeth and relationships are preserved.");
            ui.collapsing("Search bounds and method", |ui| {
                crate::terms::PartHover::part_hover(ui.label("Pavilion ratio"),format!("Scales the pavilion's facet slopes; 100% is the current design.\n\n{}",crate::terms::PAVILION),&[crate::terms::Part::Pavilion]); self.pavilion.show(ui, &mut self.grid.pavilion, false, ui.available_width()-8.);
                crate::terms::PartHover::part_hover(ui.label("Crown ratio"),format!("Scales the crown's facet slopes; 100% is the current design.\n\n{}",crate::terms::CROWN),&[crate::terms::Part::Crown]); self.crown.show(ui, &mut self.grid.crown, false, ui.available_width()-8.);
                ui.small("Default 80-120%; allowed 50-200%. Up to 50 evaluations: coarse grid plus two refinements at 64 x 64; source and five finalists at 128 x 128, 256 ray interactions. Bounded search, no global optimum guarantee. More than 0.5% unresolved energy is refused.");
                ui.small("Return uses uniform white illumination. Sparkle and Fire use four fixed white light disks. Fire uses the shared dispersion and samples three wavelengths. Preview appearance controls do not change scores. Yield preserves at least the original face-up return.");
            });
            ui.horizontal_wrapped(|ui| {
                let label = egui::RichText::new(format!(
                    "Find best angles for {}",
                    short_name(self.objective)
                ))
                .strong()
                .size(16.)
                .color(egui::Color32::from_rgb(8, 30, 28));
                let ready = self.job.is_none() && blocker.is_none();
                let label = if ready {
                    label
                } else {
                    label.color(ui.visuals().weak_text_color())
                };
                let mut button = RaisedButton::new(label).min_size(egui::vec2(280., 34.));
                if ready {
                    button = button.fill(crate::viewport::accent());
                }
                if ui
                    .add_enabled(ready, button)
                    .on_hover_text("Searches crown and pavilion angles on the GPU. Nothing changes until you Apply.")
                    .clicked()
                {
                    self.start(&ctx, doc);
                }
                if self.job.is_some() {
                    ui.spinner();
                    if ui.raised_button("Cancel search").clicked() {
                        self.clear();
                        self.message = "Search cancelled. Design and pending cut are unchanged.".into();
                    }
                }
                ui.small(format!("{} / up to 50 evaluations", self.evaluated));
            });
            // Material and conversion problems are explained in their own steps, and
            // design-shape problems in the preparation panel.
            if let Some(reason) = blocker.as_ref().filter(|_| {
                self.job.is_none()
                    && !material_issue
                    && !source
                    && optimizer::girdle_band(doc).is_ok()
            }) {
                ui.colored_label(crate::viewport::amber(), reason);
            }
            *close |= self.preparation.show(ui, doc, allowed);
        });

        step(ui, 6, states[5], "Review the suggestion, then apply it");
        let mut choice = None;
        let reviewing = self.proposal.is_some();
        ui.indent("auto_step_6", |ui| {
            ui.label(&self.message);
            ui.horizontal_wrapped(|ui| {
                // Review actions appear once a search has produced a suggestion.
                self.apply_rect = None;
                self.manual_rect = None;
                if reviewing {
                    let enabled = self.can_use(doc, allowed);
                    let r = ui.add_enabled(enabled, RaisedButton::new("Apply suggestion"));
                    self.apply_rect = Some(r.rect);
                    if r.clicked() {
                        choice = Some(false);
                    }
                    let r = ui.add_enabled(enabled, RaisedButton::new("Modify manually…"));
                    self.manual_rect = Some(r.rect);
                    if r.clicked() {
                        choice = Some(true);
                    }
                }
                let r = ui.raised_button(if reviewing { "Reject / close" } else { "Close" });
                self.reject_rect = Some(r.rect);
                *close |= r.clicked();
            });
        });
        if let Some(p) = &self.proposal {
            ui.separator();
            let height = (ui.ctx().content_rect().bottom() - ui.cursor().top() - 40.).max(310.);
            let width = ui.available_width();
            let left = (width * 0.32).clamp(290., 360.);
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(egui::vec2(left,height),egui::Layout::top_down(egui::Align::Min),|ui| {
                    ui.set_max_width(left);
                    egui::Grid::new("auto_scores").striped(true).show(ui,|ui| {
                        ui.strong("Metric"); ui.strong("Current"); ui.strong("Suggestion"); ui.end_row();
                        for (label,term,a,b) in [
                            ("Face-up return",crate::terms::LIGHT_RETURN,Some(p.baseline.face_up),Some(p.metrics.face_up)),
                            ("30° cone return",crate::terms::CONE_RETURN,p.baseline.overall,p.metrics.overall),
                            ("Motion contrast",crate::terms::SPARKLE,p.baseline.sparkle,p.metrics.sparkle),
                            ("Spectral separation",crate::terms::FIRE,p.baseline.fire,p.metrics.fire),
                            ("Rough retained",crate::terms::RETAINED,Some(p.baseline.retained),Some(p.metrics.retained)),
                            ("Unresolved energy",crate::terms::UNRESOLVED,Some(p.baseline.unresolved),Some(p.metrics.unresolved)),
                        ] {
                            if a.is_none() && b.is_none() {continue;}
                            ui.label(label).on_hover_text(term);
                            for v in [a,b] {ui.label(v.map(|n|format!("{:.3}%",n*100.)).unwrap_or_else(||"n/a".into()));}
                            ui.end_row();
                        }
                    });
                    ui.label(format!("Pavilion {:.2}% · Crown {:.2}%",p.ratios.pavilion*100.,p.ratios.crown*100.));
                    ui.small(format!("{} rejected trials",p.rejected));
                    if let Some(e)=&p.first_rejection {ui.small(format!("First rejected trial: {e}"));}
                    if let Some(candidate)=&p.document {
                        ui.separator();
                        ui.strong("Angle and depth changes");
                        let remaining=(height-(ui.cursor().top()-ui.max_rect().top())).max(100.);
                        egui::ScrollArea::vertical().id_salt("auto_tier_changes").max_height(remaining).show(ui,|ui| {
                            for (a,b) in doc.tiers.iter().zip(&candidate.tiers) {
                                if a.spec!=b.spec {
                                    ui.strong(&a.name);
                                    ui.label(format!("Angle {:.2}° to {:.2}°",a.spec.angle,b.spec.angle));
                                    ui.label(format!("Depth {:.4} to {:.4} mm",a.spec.offset*gemcraft::parametric::MM_PER_UNIT,b.spec.offset*gemcraft::parametric::MM_PER_UNIT));
                                    ui.add_space(4.);
                                }
                            }
                        });
                    }
                });
                if let Some(candidate)=&p.document {
                    let preview=&mut self.preview;
                    ui.allocate_ui_with_layout(egui::vec2((width-left-16.).max(280.),height),egui::Layout::top_down(egui::Align::Min),|ui| {
                        ui.horizontal_wrapped(|ui| {
                            if ui.raised_selectable_label(self.show_original,"Current design").clicked() {self.show_original=true;}
                            if ui.raised_selectable_label(!self.show_original,"Suggestion").clicked() {self.show_original=false;}
                            preview.light_guide_control(ui);
                        });
                        crate::optical_ui::lighting_presets(ui,&mut preview.settings,false);
                        // Side by side, so the preview keeps its height in small windows.
                        ui.horizontal_wrapped(|ui| {
                            self.appearance_rects[2]=Some(ui.add(egui::Slider::new(&mut preview.settings.light_azimuth,-180.0..=180.0).text("Light azimuth")).rect);
                            self.appearance_rects[3]=Some(ui.add(egui::Slider::new(&mut preview.settings.light_elevation,-90.0..=90.0).text("Light elevation")).rect);
                        });
                        ui.small("Material and lighting are the shared ones: lighting changed here changes every render. Scores use fixed analysis lighting. Drag to orbit; scroll to zoom.");
                        let used=ui.cursor().top()-ui.max_rect().top();
                        let (rect,response)=ui.allocate_exact_size(egui::vec2(ui.available_width(),(height-used).max(150.)),egui::Sense::click_and_drag());
                        self.preview_rect=Some(rect);
                        preview.candidate_view(ui,rect,&response,if self.show_original {doc} else {candidate});
                    });
                }
            });
        }
        ui.separator();
        ui.small("Apply is one undo step. Modify opens the Manual Optimizer without applying. Material comes from the main Material strip and lighting from Render settings; both are shared with every render.");
        choice
    }
    pub fn diagnostics(&self) -> serde_json::Value {
        serde_json::json!({"open":self.open,"detached":self.detached,"native_viewport":self.native_viewport,"preview":self.preview.diagnostics(),"preview_rect":self.preview_rect.map(|r|[r.min.x,r.min.y,r.max.x,r.max.y]),"preparation":self.preparation.diagnostics(),"shared_ior":self.settings.ior,"dispersion_bg":self.settings.dispersion_bg,"objective":self.objective,"running":self.job.is_some(),"evaluated":self.evaluated,"suggestion":self.proposal.as_ref().map(|p|serde_json::json!({"baseline":p.baseline,"metrics":p.metrics,"pavilion":p.ratios.pavilion,"crown":p.ratios.crown,"improved":p.document.is_some()})),"message":self.message})
    }
    #[cfg(test)]
    pub fn seed_review(&mut self, doc: &Document) {
        let ratios = Ratios {
            pavilion: 0.9,
            crown: 1.1,
        };
        let baseline = gemcraft::auto_optimizer::Metrics {
            face_up: 0.7,
            overall: None,
            sparkle: None,
            fire: None,
            retained: doc.solid.volume() / doc.rough_volume(),
            unresolved: 0.,
        };
        self.source = optimizer::source_key(doc);
        self.key = self.key_for(doc);
        self.proposal = Some(Proposal {
            objective: self.objective,
            baseline,
            metrics: gemcraft::auto_optimizer::Metrics {
                face_up: 0.8,
                ..baseline
            },
            ratios,
            document: Some(optimizer::candidate(doc, ratios).unwrap()),
            evaluated: 40,
            rejected: 0,
            first_rejection: None,
        });
        self.message =
            "Test review fixture — scoring is verified separately by actual GPU searches.".into();
    }
}

/// Numbered-step states from each step's done flag: the first unfinished step
/// is current and later unfinished steps wait.
fn steps<const N: usize>(done: &[bool; N]) -> [crate::controls::Step; N] {
    use crate::controls::Step;
    let first = done.iter().position(|d| !d);
    std::array::from_fn(|i| match (done[i], first) {
        (true, _) => Step::Done,
        (false, Some(f)) if f == i => Step::Current,
        _ => Step::Waiting,
    })
}

/// The gemology term behind each objective, for its tooltip.
fn objective_term(objective: Objective) -> &'static str {
    match objective {
        Objective::FaceUp => crate::terms::LIGHT_RETURN,
        Objective::Overall => crate::terms::CONE_RETURN,
        Objective::Sparkle => crate::terms::SPARKLE,
        Objective::Fire => crate::terms::FIRE,
        Objective::Yield => crate::terms::YIELD,
    }
}

/// Lower-case objective for the action button, e.g. "Find best angles for fire".
fn short_name(objective: Objective) -> &'static str {
    match objective {
        Objective::FaceUp => "straight-on return",
        Objective::Overall => "overall return",
        Objective::Sparkle => "sparkle",
        Objective::Fire => "fire",
        Objective::Yield => "yield",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_first_unfinished_step_is_current() {
        use crate::controls::Step::*;
        assert_eq!(
            steps(&[true, false, false, true]),
            [Done, Current, Waiting, Done]
        );
        assert_eq!(steps(&[true, true]), [Done, Done]);
        assert_eq!(steps(&[false, false]), [Current, Waiting]);
    }
    #[test]
    fn search_button_explains_why_it_is_disabled() {
        let doc = optimizer::demo();
        let mut view = AutoOptimizer::default();
        view.open_from(&OpticalSettings::default());
        view.objective = Objective::Fire;
        view.settings.dispersion_bg = 0.;
        view.shared_name = "Quartz".into();
        let reason = view.blocker(&doc).unwrap();
        assert!(reason.contains("Quartz has no fire"), "{reason}");
        let cz = gemcraft::optics::MATERIALS
            .iter()
            .position(|m| m.name == "Cubic Zirconia")
            .expect("Cubic zirconia preset");
        view.sync_material(&gemcraft::material::GemMaterial::preset(cz, [255; 3]).unwrap());
        assert!(view.settings.dispersion_bg > 0.05);
        // Without a GPU in tests, the only remaining reason is the graphics processor.
        assert!(view.blocker(&doc).unwrap().contains("graphics processor"));
        view.start(&egui::Context::default(), &doc);
        assert!(view.job.is_none() && view.message.contains("graphics processor"));
        for objective in Objective::ALL {
            assert!(!short_name(objective).is_empty());
        }
    }
    #[test]
    fn shared_lighting_changes_follow_into_the_preview_without_changing_scores_or_material() {
        let doc = optimizer::demo();
        let material = doc.material();
        let mut view = AutoOptimizer::default();
        view.sync_material(&material);
        view.open_from(&view.settings.clone());
        view.seed_review(&doc);
        let before = optimizer::source_key(&doc);
        let key = view.key.clone();
        let metrics = serde_json::to_value(view.proposal.as_ref().unwrap().metrics).unwrap();
        let mut shared = view.settings.clone();
        shared.background_color_srgb = [80, 90, 100];
        shared.light_azimuth = -35.;
        shared.light_elevation = 22.;
        for _ in 0..5 {
            view.sync_material(&material);
            view.follow_appearance(&shared);
            view.reconcile(&doc);
        }
        assert_eq!(view.appearance(), &shared);
        assert_eq!(view.settings.stone_color_srgb, material.color);
        assert_eq!(view.key, key);
        assert_eq!(
            serde_json::to_value(view.proposal.as_ref().unwrap().metrics).unwrap(),
            metrics
        );
        assert_eq!(optimizer::source_key(&doc), before);
        let Action::Apply(candidate) = view.take_action(&doc, true, false).unwrap() else {
            panic!()
        };
        assert_eq!(candidate.document.material(), material);
    }
    #[test]
    fn shared_material_change_cancels_worker_and_discards_suggestions() {
        let doc = optimizer::demo();
        let mut view = AutoOptimizer::default();
        view.open_from(&OpticalSettings::default());
        view.seed_review(&doc);
        let (_, receiver) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        view.job = Some(Job {
            receiver,
            cancel: cancel.clone(),
        });
        let m = gemcraft::material::GemMaterial::preset(7, [100, 150, 200]).unwrap();
        view.sync_material(&m);
        assert!(cancel.load(Ordering::Acquire));
        assert!(view.proposal.is_none());
        assert!(view.take_action(&doc, true, false).is_none());
        assert_eq!(view.settings.ior, 2.42);
        assert_eq!(view.settings.dispersion_bg, 0.044);
        assert_eq!(view.settings.stone_color_srgb, m.color);
    }
    #[test]
    fn proposal_isolated_stale_guard_cancellation_and_manual_handoff() {
        let ctx = egui::Context::default();
        let doc = optimizer::demo();
        let key = optimizer::source_key(&doc);
        let mut view = AutoOptimizer::default();
        view.open_from(&OpticalSettings::default());
        view.seed_review(&doc);
        assert!(view.take_action(&doc, false, false).is_none());
        let Action::Manual {
            candidate,
            ratios,
            settings,
        } = view.take_action(&doc, true, true).unwrap()
        else {
            panic!()
        };
        assert_eq!(candidate.source, key);
        assert_eq!(optimizer::source_key(&doc), key);
        let expected = optimizer::source_key(&candidate.document);
        let mut manual = crate::optimizer_ui::OptimizerView::default();
        manual.open_suggestion(
            &ctx,
            &doc,
            candidate.document,
            ratios,
            &settings,
            &crate::tilt_ui::TiltView::default(),
        );
        assert!(manual.open);
        assert_eq!(manual.diagnostics()["candidate_valid"], true);
        assert_eq!(
            expected,
            optimizer::source_key(&optimizer::candidate(&doc, ratios).unwrap())
        );
        view.open_from(&settings);
        view.seed_review(&doc);
        view.objective = Objective::Yield;
        view.reconcile(&doc);
        assert!(view.proposal.is_none());
        view.seed_review(&doc);
        let changed = optimizer::candidate(
            &doc,
            Ratios {
                pavilion: 1.1,
                crown: 1.,
            },
        )
        .unwrap();
        assert!(view.take_action(&changed, true, false).is_none());
        view.reconcile(&changed);
        assert!(view.proposal.is_none());
        view.seed_review(&doc);
        let (tx, receiver) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        view.job = Some(Job {
            receiver,
            cancel: cancel.clone(),
        });
        view.clear();
        assert!(cancel.load(Ordering::Acquire));
        assert!(tx.send(Message::Progress(7, "obsolete".into())).is_err());
        assert!(view.take_action(&doc, true, false).is_none());
        assert_eq!(optimizer::source_key(&doc), key);
    }
}
