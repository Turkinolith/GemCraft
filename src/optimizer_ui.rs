use crate::{controls::RaisedUi, optical_ui::OpticalView, tilt_ui::TiltView};
use eframe::{
    egui::{self, Color32, Rect, RichText, Stroke},
    egui_wgpu,
};
use gemcraft::{
    optics::OpticalSettings,
    optimizer::{self, GridConfig, Ratios},
    optimizer_gpu::ThumbnailRenderer,
    parametric::Document,
    tilt::{self, DiagnosticMode, TiltAxis},
    tilt_gpu::{AnalysisScene, Analyzer},
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Lighting {
    Studio,
    Diagnostic(DiagnosticMode),
}

impl Lighting {
    fn name(self) -> &'static str {
        match self {
            Self::Studio => "Shared lighting",
            Self::Diagnostic(m) => m.name(),
        }
    }
}
struct Cell {
    texture: Option<egui::TextureHandle>,
    error: Option<String>,
}
enum Message {
    Cell(usize, Result<(u32, Vec<u8>), String>),
    Done,
    Selection(Result<Box<Document>, String>),
    Error(String),
}
struct Job {
    receiver: mpsc::Receiver<Message>,
    cancel: Arc<AtomicBool>,
}
pub struct ApplyCandidate {
    pub document: Document,
    pub source: Vec<u8>,
}
pub struct OptimizerView {
    pub open: bool,
    pub preparation: crate::optimizer_ready_ui::Preparation,
    config: GridConfig,
    settings: OpticalSettings,
    material: Option<usize>,
    shared_name: String,
    pub pavilion_bar: crate::range_bar::RangeBar,
    pub crown_bar: crate::range_bar::RangeBar,
    lighting: Lighting,
    state: Option<egui_wgpu::RenderState>,
    preview: OpticalView,
    graph: TiltView,
    graph_tab: bool,
    job: Option<Job>,
    key: Vec<u8>,
    source: Vec<u8>,
    cells: Vec<Option<Cell>>,
    selected: Option<usize>,
    suggested_ratios: Option<Ratios>,
    candidate: Option<Document>,
    auto_run: bool,
    message: String,
    drag_start: Option<usize>,
    pub grid_rect: Option<Rect>,
}
impl Default for OptimizerView {
    fn default() -> Self {
        Self {
            open: false,
            preparation: Default::default(),
            config: GridConfig::default(),
            settings: OpticalSettings::default(),
            material: None,
            shared_name: String::new(),
            pavilion_bar: Default::default(),
            crown_bar: Default::default(),
            lighting: Lighting::Studio,
            state: None,
            preview: OpticalView::default(),
            graph: TiltView::default(),
            graph_tab: false,
            job: None,
            key: vec![],
            source: vec![],
            cells: vec![],
            selected: None,
            suggested_ratios: None,
            candidate: None,
            auto_run: false,
            message: "Choose a grid square to preview ratio changes.".into(),
            drag_start: None,
            grid_rect: None,
        }
    }
}
impl Drop for OptimizerView {
    fn drop(&mut self) {
        self.cancel();
    }
}
impl OptimizerView {
    pub fn sync_material(&mut self, m: &gemcraft::material::GemMaterial) {
        self.shared_name = m.name.clone();
        let before = (
            self.settings.ior,
            self.settings.dispersion_bg,
            self.settings.stone_color_srgb,
        );
        m.apply_optics(&mut self.settings);
        self.material = m.preset_index();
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
            self.auto_run = false;
            self.message = "Shared material changed. Generate a new grid before applying.".into();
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
        self.graph
            .set_gpu(state.device.clone(), state.queue.clone());
        self.state = Some(state);
    }
    pub fn open_from(&mut self, settings: &OpticalSettings, tilt: &TiltView) {
        self.preparation.reset();
        self.clear();
        self.open = true;
        self.settings = settings.clone();
        self.preview.settings = settings.clone();
        self.material = None;
        self.pavilion_bar = Default::default();
        self.crown_bar = Default::default();
        self.lighting = Lighting::Studio;
        self.graph.copy_preferences_from(tilt);
        self.auto_run = true;
    }
    /// Keep the original source as the baseline: never ratio-transform a suggestion twice.
    pub fn open_suggestion(
        &mut self,
        ctx: &egui::Context,
        source: &Document,
        candidate: Document,
        ratios: Ratios,
        settings: &OpticalSettings,
        tilt: &TiltView,
    ) {
        self.open_from(settings, tilt);
        self.auto_run = false;
        self.config = GridConfig {
            pavilion: [
                (ratios.pavilion - 0.1).max(0.5),
                (ratios.pavilion + 0.1).min(2.),
            ],
            crown: [(ratios.crown - 0.1).max(0.5), (ratios.crown + 0.1).min(2.)],
            divisions: 5,
        };
        self.source = optimizer::source_key(source);
        self.key = self.key_for(source);
        self.suggested_ratios = Some(ratios);
        self.preview.reset_candidate_camera();
        self.graph.begin_embedded(ctx, &candidate, &self.settings);
        self.candidate = Some(candidate);
        self.message="Automatic suggestion, not applied. Generate a grid around it to modify, or Apply this candidate. All ratios remain relative to the original design.".into();
    }
    fn cancel(&mut self) {
        if let Some(j) = self.job.take() {
            j.cancel.store(true, Ordering::Release);
        }
    }
    fn clear(&mut self) {
        self.cancel();
        self.cells.clear();
        self.candidate = None;
        self.selected = None;
        self.suggested_ratios = None;
        self.key.clear();
        self.source.clear();
        self.graph.stop_embedded();
    }
    fn key_for(&self, doc: &Document) -> Vec<u8> {
        let mut k = optimizer::source_key(doc);
        k.extend(format!("{:?}{:?}{:?}", self.config, self.settings, self.lighting).bytes());
        k
    }
    fn reconcile(&mut self, ctx: &egui::Context, doc: &Document) {
        if !self.key.is_empty() && self.key != self.key_for(doc) {
            self.clear();
            self.message =
                "Inputs changed. Generate a new grid; previous candidates were cleared.".into();
        }
        loop {
            let m = match self.job.as_ref().map(|j| j.receiver.try_recv()) {
                Some(Ok(m)) => m,
                Some(Err(mpsc::TryRecvError::Disconnected)) => {
                    self.cancel();
                    self.message = "Optimizer worker ended unexpectedly.".into();
                    break;
                }
                _ => break,
            };
            match m {
                Message::Cell(i, result) => {
                    if i >= self.cells.len() {
                        continue;
                    }
                    self.cells[i] = Some(match result {
                        Ok((size, image)) => Cell {
                            texture: Some(ctx.load_texture(
                                format!("optimizer_cell_{i}"),
                                egui::ColorImage::from_rgba_unmultiplied(
                                    [size as usize; 2],
                                    &image,
                                ),
                                egui::TextureOptions::LINEAR,
                            )),
                            error: None,
                        },
                        Err(error) => Cell {
                            texture: None,
                            error: Some(error),
                        },
                    });
                }
                Message::Done => {
                    self.job = None;
                    self.message =
                        "Grid ready. Select a square; Apply commits only the selected geometry."
                            .into();
                }
                Message::Selection(result) => {
                    self.job = None;
                    match result {
                        Ok(d) => {
                            self.preview.reset_candidate_camera();
                            self.graph.begin_embedded(ctx, &d, &self.settings);
                            self.candidate = Some(*d);
                            self.message =
                                "Candidate only. Review its preview/graph before Apply.".into();
                        }
                        Err(e) => self.message = e,
                    }
                }
                Message::Error(e) => {
                    self.cancel();
                    self.message = e;
                }
            }
        }
    }
    fn generate(&mut self, ctx: &egui::Context, doc: &Document) {
        self.auto_run = false;
        if let Err(e) = self
            .config
            .validate()
            .and_then(|_| optimizer::girdle_band(doc).map(|_| ()))
        {
            self.message = e;
            return;
        }
        let Some(state) = self.state.clone() else {
            self.message =
                "A compatible graphics processor is required for candidate images.".into();
            return;
        };
        self.clear();
        // Each new grid uses the shared lighting as it is now.
        crate::optical_ui::copy_appearance(&self.preview.settings, &mut self.settings);
        self.source = optimizer::source_key(doc);
        self.key = self.key_for(doc);
        self.cells = (0..self.config.divisions.pow(2)).map(|_| None).collect();
        self.message = "Generating candidate images…".into();
        let source = doc.working_copy();
        let config = self.config;
        let settings = self.settings.clone();
        let lighting = self.lighting;
        let head = self.graph.config.head_shadow;
        let ctx = ctx.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        let (tx, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            let run = || -> Result<(), String> {
                if stop.load(Ordering::Acquire) {
                    return Ok(());
                }
                let studio = if lighting == Lighting::Studio {
                    Some(ThumbnailRenderer::new(
                        state.device.clone(),
                        state.queue.clone(),
                    )?)
                } else {
                    None
                };
                let diagnostic = if studio.is_none() {
                    Some(Analyzer::new(state.device.clone(), state.queue.clone())?)
                } else {
                    None
                };
                let size = (512 / config.divisions).clamp(40, 160);
                for i in 0..config.divisions.pow(2) as usize {
                    if stop.load(Ordering::Acquire) {
                        return Ok(());
                    }
                    let result =
                        optimizer::candidate(&source, config.ratios(i)).and_then(|candidate| {
                            let image = match lighting {
                                Lighting::Studio => studio.as_ref().unwrap().render(
                                    &candidate.solid,
                                    tilt::camera(TiltAxis::X, 0, source.view_extent()),
                                    &settings,
                                    size,
                                )?,
                                Lighting::Diagnostic(mode) => {
                                    let scene = AnalysisScene {
                                        doc: candidate,
                                        ior: settings.ior,
                                        max_bounces: settings.max_bounces,
                                        config: gemcraft::tilt::TiltConfig {
                                            resolution: size,
                                            head_shadow: head,
                                            ..Default::default()
                                        },
                                        mode,
                                    };
                                    diagnostic
                                        .as_ref()
                                        .unwrap()
                                        .frame(&scene, TiltAxis::X, 0)?
                                        .image
                                }
                            };
                            Ok((size, image))
                        });
                    if stop.load(Ordering::Acquire) || tx.send(Message::Cell(i, result)).is_err() {
                        return Ok(());
                    }
                    ctx.request_repaint();
                }
                let _ = tx.send(Message::Done);
                ctx.request_repaint();
                Ok(())
            };
            if let Err(e) = run() {
                let _ = tx.send(Message::Error(e));
                ctx.request_repaint();
            }
        });
        self.job = Some(Job { receiver, cancel });
    }
    fn select(&mut self, ctx: &egui::Context, doc: &Document, index: usize) {
        if self.job.is_some() {
            self.message =
                "Wait for the grid, or cancel computation before selecting a completed square."
                    .into();
            return;
        }
        if self.key != self.key_for(doc)
            || self
                .cells
                .get(index)
                .and_then(|c| c.as_ref())
                .is_none_or(|c| c.error.is_some())
        {
            return;
        }
        self.cancel();
        self.graph.stop_embedded();
        self.candidate = None;
        self.selected = Some(index);
        self.suggested_ratios = None;
        let source = doc.working_copy();
        let ratios = self.config.ratios(index);
        let ctx = ctx.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        let (tx, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            let result = optimizer::candidate(&source, ratios).map(Box::new);
            if !stop.load(Ordering::Acquire) {
                let _ = tx.send(Message::Selection(result));
                ctx.request_repaint();
            }
        });
        self.job = Some(Job { receiver, cancel });
        self.message = "Preparing selected candidate…".into();
    }
    fn can_apply(&self, doc: &Document, editing_allowed: bool) -> bool {
        editing_allowed
            && self.key == self.key_for(doc)
            && self.candidate.as_ref().is_some_and(|d| d.is_valid())
            && self
                .suggested_ratios
                .or_else(|| self.selected.map(|i| self.config.ratios(i)))
                .is_some_and(|r| {
                    r != (Ratios {
                        pavilion: 1.,
                        crown: 1.,
                    })
                })
    }
    pub fn window(
        &mut self,
        ctx: &egui::Context,
        doc: &Document,
        editing_allowed: bool,
    ) -> Option<ApplyCandidate> {
        if !self.open {
            return None;
        }
        self.reconcile(ctx, doc);
        if self.auto_run {
            self.generate(ctx, doc);
        }
        let mut open = true;
        let mut apply = false;
        let mut close = false;
        let mut generate = false;
        egui::Window::new("Manual Optimizer")
            .id(egui::Id::new("manual_optimizer"))
            .open(&mut open)
            .default_size([1120.,580.])
            .min_size([700.,420.])
            .vscroll(optimizer::girdle_band(doc).is_err())
            .max_size((ctx.content_rect().size()-egui::vec2(24.,35.)).max(egui::vec2(700.,420.)))
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let supported = self.state.is_some() && self.config.validate().is_ok() && optimizer::girdle_band(doc).is_ok();
                    generate = ui.add_enabled(supported, crate::controls::RaisedButton::new("Generate grid")).clicked();
                    if self.job.is_some() && ui.raised_button("Cancel computation").clicked() {
                        self.cancel();
                        self.message = "Computation cancelled. Completed cells remain available.".into();
                    }
                    ui.label("Divisions");
                    ui.add(egui::Slider::new(&mut self.config.divisions,3..=12));
                    ui.label(format!("{} · Shared RI {:.3} · B–G {:.4}",self.shared_name,self.settings.ior,self.settings.dispersion_bg)).on_hover_text(format!("{}\n\n{}",crate::terms::RI,crate::terms::DISPERSION));
                    egui::ComboBox::from_id_salt("optimizer_lighting")
                        .selected_text(self.lighting.name())
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.lighting,Lighting::Studio,"Shared lighting").on_hover_text("The lighting from Render settings. Each new grid uses it as it is when the grid starts.");
                            for mode in DiagnosticMode::ALL {
                                ui.selectable_value(&mut self.lighting,Lighting::Diagnostic(mode),mode.name());
                            }
                        });
                });
                self.reconcile(ctx,doc);
                if generate { self.generate(ctx,doc); }
                if optimizer::girdle_band(doc).is_err() {
                    if self.preparation.show(ui,doc,editing_allowed){close=true;}
                    if ui.raised_button("Cancel").clicked(){close=true;}
                    return;
                }
                self.preparation.reset();
                if let Err(e) = self.config.validate() {
                    ui.colored_label(Color32::from_rgb(245,184,99),e);
                }
                if self.job.is_some() {
                    let progress = self.cells.iter().filter(|c|c.is_some()).count() as f32/self.cells.len().max(1) as f32;
                    ui.add(egui::ProgressBar::new(progress).text("Optimizer computation"));
                }
                let width = ui.available_width();
                let height = (ui.available_height()-100.).max(200.);
                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(egui::vec2(width*0.56,height),egui::Layout::top_down(egui::Align::Min),|ui| {
                        ui.set_min_width(width*0.56);
                        let grid_width=(width*0.56-82.).max(150.);
                        let grid_height=(height-64.).max(120.);
                        ui.horizontal_top(|ui|{
                            self.grid(ui,egui::vec2(grid_width,grid_height),doc);
                            ui.vertical(|ui|{
                                ui.small("Crown range");
                                self.crown_bar.show(ui,&mut self.config.crown,true,grid_height-22.);
                            });
                        });
                        ui.small("Pavilion range");
                        self.pavilion_bar.show(ui,&mut self.config.pavilion,false,grid_width);
                        self.reconcile(ctx,doc);
                    });
                    ui.allocate_ui_with_layout(egui::vec2((width*0.44-12.).max(260.),height),egui::Layout::top_down(egui::Align::Min),|ui| {
                        ui.horizontal(|ui| {
                            if ui.raised_selectable_label(!self.graph_tab,"Preview").clicked() { self.graph_tab=false; }
                            if ui.raised_selectable_label(self.graph_tab,"Graph").clicked() { self.graph_tab=true; }
                        });
                        if let Some(r)=self.suggested_ratios.or_else(||self.selected.map(|i|self.config.ratios(i))) {
                            ui.label(format!("Pavilion {:.1}% · Crown {:.1}%",r.pavilion*100.,r.crown*100.));
                        }
                        if let Some(candidate)=&self.candidate {
                            if self.graph_tab {
                                self.graph.embedded(ui,candidate,&self.settings);
                            } else {
                                if self.lighting==Lighting::Studio {self.preview.light_guide_control(ui);}
                                if let Some(gpu)=&mut self.preview.gpu {
                                    gpu.diagnostic=match self.lighting { Lighting::Studio=>None,Lighting::Diagnostic(m)=>Some(m) };
                                    gpu.head_shadow=self.graph.config.head_shadow;
                                }
                                let (rect,response)=ui.allocate_exact_size(egui::vec2(ui.available_width(),(height-80.).max(140.)),egui::Sense::click_and_drag());
                                self.preview.candidate_view(ui,rect,&response,candidate);
                                ui.small("Drag to orbit · Wheel to zoom. Material and lighting are shared with the main render; dragging the light here moves it everywhere.");
                            }
                        } else {
                            ui.label("Select a valid grid square to preview ratio changes.");
                        }
                    });
                });
                ui.separator();
                ui.label(RichText::new(&self.message).small());
                ui.horizontal_wrapped(|ui| {
                    apply = ui.add_enabled(self.can_apply(doc,editing_allowed),crate::controls::RaisedButton::new("Apply candidate")).clicked();
                    close = ui.raised_button("Cancel").clicked();
                    ui.small("Apply changes angles/depths in one undo step and resets the pending cut. Uses the shared material from the main interface.");
                });
                if !editing_allowed { ui.small("Finish or cancel the active tier edit/meetpoint pick before applying."); }
            });
        let result = if apply && self.can_apply(doc, editing_allowed) {
            self.candidate.take().map(|document| ApplyCandidate {
                document,
                source: self.source.clone(),
            })
        } else {
            None
        };
        if result.is_some() || close {
            open = false;
        }
        if !open {
            self.cancel();
            self.preparation.cancel();
            self.graph.stop_embedded();
        }
        self.open = open;
        result
    }
    fn grid(&mut self, ui: &mut egui::Ui, size: egui::Vec2, doc: &Document) {
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
        self.grid_rect = Some(rect);
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 4., Color32::from_rgb(12, 18, 25));
        let n = self.config.divisions as usize;
        let side = ((rect.width() - 48.) / n as f32)
            .min((rect.height() - 44.) / n as f32)
            .max(1.);
        let left = rect.center().x - side * n as f32 * 0.5 + 12.;
        let top = rect.top() + 38.;
        p.text(
            rect.center_top() + egui::vec2(0., 3.),
            egui::Align2::CENTER_TOP,
            "Pavilion increases right / Crown increases upward",
            egui::FontId::proportional(10.),
            Color32::GRAY,
        );
        let cell = |i: usize| {
            Rect::from_min_size(
                egui::pos2(left + (i % n) as f32 * side, top + (i / n) as f32 * side),
                egui::Vec2::splat(side),
            )
            .shrink(2.)
        };
        let hit = |pos: egui::Pos2| (0..n * n).find(|i| cell(*i).contains(pos));
        for i in 0..n * n {
            let r = cell(i);
            if let Some(c) = self.cells.get(i).and_then(|c| c.as_ref()) {
                if let Some(t) = &c.texture {
                    p.image(
                        t.id(),
                        r,
                        Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
                        Color32::WHITE,
                    );
                } else {
                    p.rect_filled(r, 2., Color32::from_rgb(60, 29, 33));
                    p.text(
                        r.center(),
                        egui::Align2::CENTER_CENTER,
                        "Invalid",
                        egui::FontId::proportional(10.),
                        Color32::LIGHT_RED,
                    );
                }
            } else {
                p.rect_filled(r, 2., Color32::from_gray(26));
            }
            if self.selected == Some(i) {
                p.rect_stroke(
                    r,
                    2.,
                    Stroke::new(2., Color32::from_rgb(102, 223, 204)),
                    egui::StrokeKind::Inside,
                );
            }
            if i < n {
                p.text(
                    egui::pos2(r.center().x, top - 2.),
                    egui::Align2::CENTER_BOTTOM,
                    format!("{:.0}%", self.config.ratios(i).pavilion * 100.),
                    egui::FontId::monospace(9.),
                    Color32::GRAY,
                );
            }
            if i % n == 0 {
                p.text(
                    egui::pos2(r.left() - 4., r.center().y),
                    egui::Align2::RIGHT_CENTER,
                    format!("{:.0}%", self.config.ratios(i).crown * 100.),
                    egui::FontId::monospace(9.),
                    Color32::GRAY,
                );
            }
        }
        if response.drag_started() {
            self.drag_start = ui.input(|i| i.pointer.press_origin()).and_then(hit);
        }
        if response.drag_stopped()
            && let (Some(a), Some(b)) = (
                self.drag_start.take(),
                response.interact_pointer_pos().and_then(hit),
            )
            && a != b
        {
            let next = self.config.narrow(a, b);
            if next != self.config {
                self.config = next;
                self.clear();
                self.message =
                    "Ranges narrowed by the selected rectangle. Generate a new grid.".into();
            }
        }
        if response.clicked()
            && let Some(i) = response.interact_pointer_pos().and_then(hit)
        {
            self.select(ui.ctx(), doc, i);
        }
        if response.hovered()
            && let Some(i) = response.hover_pos().and_then(hit)
        {
            let r = self.config.ratios(i);
            let text=self.cells.get(i).and_then(|c|c.as_ref()).and_then(|c|c.error.clone()).unwrap_or_else(||format!("Pavilion {:.1}% / Crown {:.1}%. Click to inspect; drag over two or more cells to narrow ranges.",r.pavilion*100.,r.crown*100.));
            response.on_hover_text(text);
        }
    }
    pub fn diagnostics(&self) -> serde_json::Value {
        serde_json::json!({"open":self.open,"preview":self.preview.diagnostics(),"preparation":self.preparation.diagnostics(),"running":self.job.is_some(),"divisions":self.config.divisions,"pavilion_range":self.config.pavilion,"crown_range":self.config.crown,"shared_ior":self.settings.ior,"material":self.material.map(|i|gemcraft::optics::MATERIALS[i].name),"lighting":self.lighting.name(),"ready_cells":self.cells.iter().filter(|c|c.is_some()).count(),"invalid_cells":self.cells.iter().filter(|c|c.as_ref().is_some_and(|c|c.error.is_some())).count(),"selected":self.selected,"candidate_valid":self.candidate.as_ref().is_some_and(|c|c.is_valid()),"graph_tab":self.graph_tab,"graph":self.graph.diagnostics(),"grid_rect":self.grid_rect.map(|r|[r.min.x,r.min.y,r.max.x,r.max.y]),"message":self.message})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn manual_candidate_keeps_local_lamp_edits_without_invalidating_its_grid_baseline() {
        let ctx = egui::Context::default();
        let doc = optimizer::demo();
        let mut settings = OpticalSettings::default();
        doc.material().apply_optics(&mut settings);
        let ratios = Ratios {
            pavilion: 0.9,
            crown: 1.1,
        };
        let mut view = OptimizerView::default();
        view.sync_material(&doc.material());
        view.open_suggestion(
            &ctx,
            &doc,
            optimizer::candidate(&doc, ratios).unwrap(),
            ratios,
            &settings,
            &TiltView::default(),
        );
        view.preview.settings.light_azimuth = -120.;
        view.preview.settings.light_elevation = 25.;
        for _ in 0..3 {
            view.sync_material(&doc.material());
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1264., 680.),
                    )),
                    ..Default::default()
                },
                |ui| {
                    view.window(ui.ctx(), &doc, true);
                },
            );
            out.textures_delta.clear();
        }
        assert_eq!(view.preview.settings.light_azimuth, -120.);
        assert_eq!(view.preview.settings.light_elevation, 25.);
        assert_eq!(view.settings.light_azimuth, settings.light_azimuth);
        assert!(view.can_apply(&doc, true));
    }
    #[test]
    fn stale_results_and_cancelled_selection_never_become_applicable() {
        let ctx = egui::Context::default();
        let doc = optimizer::demo();
        let mut view = OptimizerView::default();
        view.source = optimizer::source_key(&doc);
        view.key = view.key_for(&doc);
        view.cells = (0..25).map(|_| None).collect();
        let (tx, receiver) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        view.job = Some(Job {
            receiver,
            cancel: cancel.clone(),
        });
        tx.send(Message::Selection(Ok(Box::new(doc.working_copy()))))
            .unwrap();
        view.settings.ior = 2.42;
        view.reconcile(&ctx, &doc);
        assert!(cancel.load(Ordering::Acquire));
        assert!(view.candidate.is_none());
        assert!(view.cells.is_empty());
        assert!(!view.can_apply(&doc, true));

        view.key = view.key_for(&doc);
        view.source = optimizer::source_key(&doc);
        view.selected = Some(0);
        view.candidate = Some(optimizer::candidate(&doc, view.config.ratios(0)).unwrap());
        assert!(view.can_apply(&doc, true));
        assert!(!view.can_apply(&doc, false));
        let mut changed = doc.working_copy();
        changed.title = "changed source".into();
        assert!(!view.can_apply(&changed, true));
        view.selected = Some(12);
        assert!(
            !view.can_apply(&doc, true),
            "Identity must not add an undo entry"
        );
        view.clear();
        assert!(!view.can_apply(&doc, true));
    }
    #[test]
    fn completed_grid_and_worker_exit_have_distinct_states() {
        let ctx = egui::Context::default();
        let doc = optimizer::demo();
        let mut view = OptimizerView::default();
        view.key = view.key_for(&doc);
        view.cells = (0..25).map(|_| None).collect();
        let (tx, receiver) = mpsc::channel();
        view.job = Some(Job {
            receiver,
            cancel: Arc::new(AtomicBool::new(false)),
        });
        tx.send(Message::Cell(0, Err("outside rough".into())))
            .unwrap();
        tx.send(Message::Done).unwrap();
        drop(tx);
        view.reconcile(&ctx, &doc);
        assert!(view.message.starts_with("Grid ready"));
        assert!(view.cells[0].as_ref().unwrap().error.is_some());
        view.select(&ctx, &doc, 0);
        assert!(view.selected.is_none());
        let (tx, receiver) = mpsc::channel();
        view.job = Some(Job {
            receiver,
            cancel: Arc::new(AtomicBool::new(false)),
        });
        drop(tx);
        view.reconcile(&ctx, &doc);
        assert!(view.message.contains("unexpectedly"));
    }
}
