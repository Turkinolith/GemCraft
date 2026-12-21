use crate::controls::RaisedUi;
use eframe::{
    egui::{self, Color32, Rect, RichText, Stroke},
    wgpu,
};
use gemcraft::{
    optics::OpticalSettings,
    parametric::Document,
    tilt::{self, DiagnosticMode, TiltAxis, TiltConfig, TiltFrame},
    tilt_gpu::{AnalysisScene, Analyzer},
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};

enum Message {
    Frame(TiltFrame),
    Done,
    Error(String),
}
struct Job {
    receiver: mpsc::Receiver<Message>,
    cancel: Arc<AtomicBool>,
}
pub struct TiltView {
    pub open: bool,
    pub config: TiltConfig,
    outputs: crate::outputs_ui::Outputs,
    mode: DiagnosticMode,
    gpu: Option<(wgpu::Device, wgpu::Queue)>,
    job: Option<Job>,
    source: Vec<u8>,
    frames: Vec<TiltFrame>,
    selected: usize,
    total: usize,
    complete: bool,
    show: [bool; 4],
    table: bool,
    animate: bool,
    last_animation: f64,
    texture: Option<egui::TextureHandle>,
    texture_frame: Option<usize>,
    message: String,
}
impl Default for TiltView {
    fn default() -> Self {
        Self {
            open: false,
            config: TiltConfig::default(),
            outputs: Default::default(),
            mode: DiagnosticMode::Iso,
            gpu: None,
            job: None,
            source: vec![],
            frames: vec![],
            selected: 0,
            total: 0,
            complete: false,
            show: [true; 4],
            table: false,
            animate: true,
            last_animation: 0.,
            texture: None,
            texture_frame: None,
            message:
                "Run analysis of the committed stone. Studio lighting and stone color are excluded."
                    .into(),
        }
    }
}
impl Drop for TiltView {
    fn drop(&mut self) {
        self.cancel_job();
    }
}
impl TiltView {
    pub fn set_gpu(&mut self, device: wgpu::Device, queue: wgpu::Queue) {
        self.gpu = Some((device, queue));
    }
    pub fn copy_preferences_from(&mut self, other: &Self) {
        self.stop_embedded();
        self.config = other.config;
        self.show = other.show;
        self.table = other.table;
        self.mode = other.mode;
    }
    pub fn stop_embedded(&mut self) {
        self.cancel_job();
        self.frames.clear();
        self.source.clear();
        self.texture = None;
        self.texture_frame = None;
        self.complete = false;
    }
    pub fn begin_embedded(
        &mut self,
        ctx: &egui::Context,
        doc: &Document,
        settings: &OpticalSettings,
    ) {
        self.run(ctx, doc, settings);
    }
    pub fn embedded(&mut self, ui: &mut egui::Ui, doc: &Document, settings: &OpticalSettings) {
        self.reconcile(doc, settings);
        self.output_controls(ui, doc, settings);
        if self.frames.is_empty() {
            ui.label(&self.message);
            if self.job.is_none() && ui.raised_button("Run candidate analysis").clicked() {
                self.run(ui.ctx(), doc, settings);
            }
        }
        if self.job.is_some() {
            ui.add(
                egui::ProgressBar::new(self.frames.len() as f32 / self.total.max(1) as f32)
                    .text("Candidate tilt sweep"),
            );
        }
        let width = ui.available_width();
        let height = (ui.available_height() - 65.).max(140.);
        ui.horizontal(|ui| {
            self.plot(ui, egui::vec2((width - 8.) * 0.5, height), TiltAxis::X);
            self.plot(ui, egui::vec2((width - 8.) * 0.5, height), TiltAxis::Y);
        });
        ui.small("Uniform white-light diagnostics; shared refractive index. Studio color/intensity excluded.");
        if let Some(f) = self.frames.get(self.selected) {
            ui.small(format!(
                "{:?} {:+}° · ISO {:.1}% · COS {:.1}% · Window {:.1}%",
                f.axis,
                f.angle,
                f.whole.values[0] * 100.,
                f.whole.values[1] * 100.,
                f.whole.values[2] * 100.
            ))
            .on_hover_text(crate::terms::RETURN);
        }
    }
    fn cancel_job(&mut self) {
        if let Some(job) = self.job.take() {
            job.cancel.store(true, Ordering::Release);
        }
    }
    fn reconcile(&mut self, doc: &Document, settings: &OpticalSettings) {
        let key = tilt::stamp(
            doc,
            settings.ior,
            settings.max_bounces,
            self.config,
            self.mode,
        );
        if !self.source.is_empty() && self.source != key {
            self.cancel_job();
            self.frames.clear();
            self.texture = None;
            self.texture_frame = None;
            self.source.clear();
            self.complete = false;
            self.message =
                "Inputs changed. Run analysis again; previous results were cleared.".into();
        }
        loop {
            let message = match self.job.as_ref().map(|j| j.receiver.try_recv()) {
                Some(Ok(m)) => Some(m),
                Some(Err(mpsc::TryRecvError::Disconnected)) => {
                    self.cancel_job();
                    self.complete = false;
                    self.message = "Analysis worker ended unexpectedly; run again.".into();
                    None
                }
                _ => None,
            };
            match message {
                Some(Message::Frame(frame)) => self.frames.push(frame),
                Some(Message::Done) => {
                    self.job = None;
                    self.complete = true;
                    self.message =
                        "Complete. Unit-white diagnostics; values are not a cut-quality grade."
                            .into();
                }
                Some(Message::Error(e)) => {
                    self.cancel_job();
                    self.message = e;
                }
                None => break,
            }
        }
    }
    fn run(&mut self, ctx: &egui::Context, doc: &Document, settings: &OpticalSettings) {
        let scene = AnalysisScene {
            doc: doc.clone(),
            ior: settings.ior,
            max_bounces: settings.max_bounces,
            config: self.config,
            mode: self.mode,
        };
        if let Err(e) = scene.validate() {
            self.message = e;
            return;
        }
        let Some((device, queue)) = self.gpu.clone() else {
            self.message = "A compatible graphics processor is required for this analysis.".into();
            return;
        };
        self.cancel_job();
        self.source = tilt::stamp(
            doc,
            settings.ior,
            settings.max_bounces,
            self.config,
            self.mode,
        );
        self.frames.clear();
        self.texture = None;
        self.texture_frame = None;
        self.selected = 0;
        self.complete = false;
        self.total = scene.config.angles().len() * 2;
        self.message = "Computing on the graphics processor…".into();
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = cancel.clone();
        let (tx, receiver) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let analyzer = match Analyzer::new(device, queue) {
                Ok(a) => a,
                Err(e) => {
                    let _ = tx.send(Message::Error(e));
                    ctx.request_repaint();
                    return;
                }
            };
            for axis in [TiltAxis::X, TiltAxis::Y] {
                for angle in scene.config.angles() {
                    if worker_cancel.load(Ordering::Acquire) {
                        return;
                    }
                    match analyzer.frame(&scene, axis, angle) {
                        Ok(frame) => {
                            if worker_cancel.load(Ordering::Acquire)
                                || tx.send(Message::Frame(frame)).is_err()
                            {
                                return;
                            }
                            ctx.request_repaint();
                        }
                        Err(e) => {
                            let _ = tx.send(Message::Error(e));
                            ctx.request_repaint();
                            return;
                        }
                    }
                }
            }
            let _ = tx.send(Message::Done);
            ctx.request_repaint();
        });
        self.job = Some(Job { receiver, cancel });
    }
    pub fn window(&mut self, ctx: &egui::Context, doc: &Document, settings: &OpticalSettings) {
        if !self.open {
            return;
        }
        self.reconcile(doc, settings);
        let mut open = true;
        let mut request_run = false;
        egui::Window::new("Tilt Performance").id(egui::Id::new("tilt_performance")).open(&mut open).default_size([1060.,560.]).min_size([700.,400.]).max_size((ctx.content_rect().size()-egui::vec2(30.,40.)).max(egui::vec2(700.,400.))).show(ctx,|ui|{
   ui.horizontal_wrapped(|ui|{
    if ui.add_enabled(self.gpu.is_some()&&self.job.is_none()&&doc.invalid_count()==0,crate::controls::RaisedButton::new("Run analysis")).clicked(){request_run=true;}
    if self.job.is_some() && ui.raised_button("Cancel analysis").clicked(){self.cancel_job();self.complete=false;self.message="Cancelled. Displayed curves are partial; run again for a complete sweep.".into();}
    ui.label("Range ±");ui.add(egui::Slider::new(&mut self.config.range,0..=90).suffix("°"));
    egui::ComboBox::from_id_salt("tilt_step").selected_text(format!("{}° step",self.config.step)).show_ui(ui,|ui|{for n in [1,3,5]{ui.selectable_value(&mut self.config.step,n,format!("{n}°"));}});
    egui::ComboBox::from_id_salt("tilt_sampling").selected_text(format!("{} px grid",self.config.resolution)).show_ui(ui,|ui|{for n in [96,128,256]{ui.selectable_value(&mut self.config.resolution,n,format!("{n} × {n}"));}});
   });
   ui.horizontal_wrapped(|ui|{
    ui.label("Diagnostic preview");egui::ComboBox::from_id_salt("tilt_mode").selected_text(self.mode.name()).show_ui(ui,|ui|{for m in DiagnosticMode::ALL{ui.selectable_value(&mut self.mode,m,m.name());}});
    ui.label("Observer half-angle");ui.add(egui::DragValue::new(&mut self.config.head_shadow).range(0.0..=30.0).suffix("°"));
    ui.label(format!("Refractive index {:.3} · {} interfaces · committed geometry",settings.ior,settings.max_bounces)).on_hover_text(crate::terms::RI);
   });self.reconcile(doc,settings);if request_run{self.run(ctx,doc,settings);}
   ui.horizontal_wrapped(|ui|{for (c,(name,term)) in [("Uniform return (ISO)",crate::terms::RETURN),("Cosine-weighted return (COS)",crate::terms::RETURN),("Window",crate::terms::WINDOW),("Head Shadow",crate::terms::HEAD_SHADOW)].iter().enumerate(){ui.checkbox(&mut self.show[c],*name).on_hover_text(*term);}ui.checkbox(&mut self.table,"Table Values");if tilt::table_height(doc).is_none(){ui.label("No authored table");}});
   if self.job.is_some(){ui.add(egui::ProgressBar::new(self.frames.len() as f32/self.total.max(1) as f32).text(format!("{} / {} tilt frames",self.frames.len(),self.total)));}
   ui.separator();
   let h=(ui.available_height()-80.).max(180.);let preview_width=(ui.available_width()*0.30).clamp(180.,320.);
   ui.horizontal_top(|ui|{
    ui.allocate_ui_with_layout(egui::vec2(preview_width,h),egui::Layout::top_down(egui::Align::Min),|ui|{
     self.preview(ui,ctx,preview_width,h);
    });
    ui.allocate_ui_with_layout(egui::vec2((ui.available_width()-4.).max(360.),h),egui::Layout::top_down(egui::Align::Min),|ui|{
     ui.label("Normalized projected-area return / loss (%)").on_hover_text(format!("{}\n\n{}",crate::terms::LIGHT_RETURN,crate::terms::TILT));
     let width=ui.available_width();ui.horizontal(|ui|{self.plot(ui,egui::vec2((width-10.)*0.5,h-50.),TiltAxis::X);self.plot(ui,egui::vec2((width-10.)*0.5,h-50.),TiltAxis::Y);});
     if let Some(f)=self.frames.get(self.selected){ui.small(format!("{:?} {:+}° · ISO {:.2}% · COS {:.2}% · Window {:.2}% · Head {:.2}% · unresolved {:.2e}%",f.axis,f.angle,f.whole.values[0]*100.,f.whole.values[1]*100.,f.whole.values[2]*100.,f.whole.values[3]*100.,f.whole.unresolved*100.)).on_hover_text(crate::terms::RETURN);}
    });
   });ui.separator();ui.label(RichText::new(&self.message).small());
   self.output_controls(ui,doc,settings);
   ui.small("Unit-white, nonabsorbing illumination. ISO/COS include observer directions; Head Shadow is the blocked subset of ISO. Window and Head Shadow are positive loss fractions. Dotted lines: table-only.");
  });
        if !open {
            if self.job.is_some() {
                self.complete = false;
                self.message = "Cancelled on close; retained curves are partial.".into();
            }
            self.cancel_job();
        }
        self.open = open;
    }
    fn preview(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, width: f32, height: f32) {
        if self.frames.is_empty() {
            let (r, _) =
                ui.allocate_exact_size(egui::vec2(width, height.min(width)), egui::Sense::hover());
            ui.painter().rect_filled(r, 4., Color32::BLACK);
            ui.label("Run analysis to preview the tilt sweep.");
            return;
        }
        let now = ctx.input(|i| i.time);
        if self.animate && now - self.last_animation > 0.18 {
            self.selected = (self.selected + 1) % self.frames.len();
            self.last_animation = now;
        }
        self.selected = self.selected.min(self.frames.len() - 1);
        if self.texture_frame != Some(self.selected) {
            let f = &self.frames[self.selected];
            let image = egui::ColorImage::from_rgba_unmultiplied([f.size as usize; 2], &f.image);
            if let Some(t) = &mut self.texture {
                t.set(image, egui::TextureOptions::LINEAR);
            } else {
                self.texture =
                    Some(ctx.load_texture("tilt_preview", image, egui::TextureOptions::LINEAR));
            }
            self.texture_frame = Some(self.selected);
        }
        if let Some(t) = &self.texture {
            ui.image((
                t.id(),
                egui::Vec2::splat(width.min((height - 95.).max(80.))),
            ));
        }
        let f = &self.frames[self.selected];
        ui.label(format!(
            "Tilt {:?} {:+}° · {}",
            f.axis,
            f.angle,
            self.mode.name()
        ));
        ui.checkbox(&mut self.animate, "Animate preview");
        let before = self.selected;
        ui.add(egui::Slider::new(&mut self.selected, 0..=self.frames.len() - 1).text("Frame"));
        if before != self.selected {
            self.animate = false;
        }
        if self.animate {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }
    fn output_controls(&mut self, ui: &mut egui::Ui, doc: &Document, settings: &OpticalSettings) {
        ui.add_enabled_ui(self.complete && self.job.is_none(), |ui| {
            ui.horizontal_wrapped(|ui| {
                for (label, kind) in [
                    ("Save graph…", crate::outputs_ui::Kind::Graph),
                    ("Save data…", crate::outputs_ui::Kind::Data),
                    ("Save tilt GIF…", crate::outputs_ui::Kind::Tilt),
                ] {
                    if ui.raised_small_button(label).clicked() {
                        self.outputs.show_as(kind);
                    }
                }
            });
        });
        let analysis = if self.complete {
            Some(crate::outputs_ui::Analysis {
                frames: &self.frames,
                mode: self.mode,
                head: self.config.head_shadow,
            })
        } else {
            None
        };
        self.outputs.window(
            ui.ctx(),
            doc,
            settings,
            crate::camera::Camera::default(),
            analysis,
            self.gpu.clone(),
        );
    }
    fn plot(&mut self, ui: &mut egui::Ui, size: egui::Vec2, axis: TiltAxis) {
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 3., Color32::from_rgb(14, 20, 28));
        let plot = Rect::from_min_max(
            rect.min + egui::vec2(34., 24.),
            rect.max - egui::vec2(8., 24.),
        );
        p.text(
            rect.center_top() + egui::vec2(0., 3.),
            egui::Align2::CENTER_TOP,
            format!("Tilt {axis:?}"),
            egui::FontId::proportional(12.),
            Color32::LIGHT_GRAY,
        );
        for n in 0..=4 {
            let y = plot.bottom() - plot.height() * n as f32 / 4.;
            p.line_segment(
                [egui::pos2(plot.left(), y), egui::pos2(plot.right(), y)],
                Stroke::new(0.5, Color32::from_gray(45)),
            );
            p.text(
                egui::pos2(plot.left() - 4., y),
                egui::Align2::RIGHT_CENTER,
                format!("{}", n * 25),
                egui::FontId::monospace(9.),
                Color32::GRAY,
            );
        }
        let range = self.config.range.max(1) as f32;
        let point = |a: i32, v: f64| {
            egui::pos2(
                plot.center().x + (a as f32 / range) * plot.width() * 0.5,
                plot.bottom() - (v.clamp(0., 1.) as f32) * plot.height(),
            )
        };
        for a in [-(self.config.range as i32), 0, self.config.range as i32] {
            p.text(
                egui::pos2(point(a, 0.).x, plot.bottom() + 4.),
                egui::Align2::CENTER_TOP,
                a.to_string(),
                egui::FontId::monospace(9.),
                Color32::GRAY,
            );
        }
        let frames: Vec<_> = self
            .frames
            .iter()
            .enumerate()
            .filter(|(_, f)| f.axis == axis)
            .collect();
        let colors = [
            Color32::WHITE,
            Color32::YELLOW,
            Color32::from_rgb(255, 157, 95),
            Color32::from_rgb(238, 110, 220),
        ];
        for (c, color) in colors.iter().enumerate() {
            if !self.show[c] {
                continue;
            }
            for pair in frames.windows(2) {
                p.line_segment(
                    [
                        point(pair[0].1.angle, pair[0].1.whole.values[c]),
                        point(pair[1].1.angle, pair[1].1.whole.values[c]),
                    ],
                    Stroke::new(1.6, *color),
                );
            }
            for (_, f) in &frames {
                p.circle_filled(point(f.angle, f.whole.values[c]), 1.4, *color);
            }
            if self.table {
                for pair in frames.windows(2) {
                    if let (Some(a), Some(b)) = (pair[0].1.table, pair[1].1.table) {
                        let start = point(pair[0].1.angle, a.values[c]);
                        let end = point(pair[1].1.angle, b.values[c]);
                        for k in [0., 0.5] {
                            p.line_segment(
                                [
                                    start + (end - start) * k,
                                    start + (end - start) * (k + 0.25),
                                ],
                                Stroke::new(1., *color),
                            );
                        }
                    }
                }
            }
        }
        if let Some(f) = self.frames.get(self.selected).filter(|f| f.axis == axis) {
            let x = point(f.angle, 0.).x;
            p.line_segment(
                [egui::pos2(x, plot.top()), egui::pos2(x, plot.bottom())],
                Stroke::new(0.7, Color32::from_rgb(80, 180, 180)),
            );
        }
        if response.clicked()
            && let Some(pos) = response.interact_pointer_pos()
        {
            let angle = (pos.x - plot.center().x) / plot.width() * 2. * range;
            if let Some((i, _)) = frames.iter().min_by(|a, b| {
                ((a.1.angle as f32 - angle).abs()).total_cmp(&(b.1.angle as f32 - angle).abs())
            }) {
                self.selected = *i;
                self.animate = false;
                ui.ctx().request_repaint();
            }
        }
    }
    pub fn diagnostics(&self) -> serde_json::Value {
        serde_json::json!({"open":self.open,"running":self.job.is_some(),"config":self.config,"mode":self.mode.name(),"frames":self.frames.len(),"total":self.total,"complete":self.complete,"table_values":self.table,"show":self.show,"selected":self.frames.get(self.selected).map(|f|serde_json::json!({"axis":f.axis,"angle":f.angle,"whole":f.whole,"table":f.table})),"message":self.message})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn changed_inputs_cancel_and_discard_results_while_studio_color_is_independent() {
        let mut view = TiltView::default();
        let doc = Document::default();
        let mut settings = OpticalSettings::default();
        view.source = tilt::stamp(
            &doc,
            settings.ior,
            settings.max_bounces,
            view.config,
            view.mode,
        );
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, receiver) = mpsc::channel();
        view.job = Some(Job {
            receiver,
            cancel: cancel.clone(),
        });
        settings.stone_color_srgb = [32, 0, 255];
        settings.light_intensity = 1.;
        view.reconcile(&doc, &settings);
        assert!(!cancel.load(Ordering::Acquire));
        assert!(view.job.is_some());
        tx.send(Message::Frame(TiltFrame {
            axis: TiltAxis::X,
            angle: 0,
            whole: Default::default(),
            table: None,
            size: 1,
            image: vec![0, 0, 0, 255],
        }))
        .unwrap();
        settings.ior = 2.42;
        view.reconcile(&doc, &settings);
        assert!(cancel.load(Ordering::Acquire));
        assert!(view.job.is_none());
        assert!(view.source.is_empty());
        assert!(!view.complete);
        assert!(
            view.frames.is_empty(),
            "Queued results for old inputs must be discarded"
        );
    }
    #[test]
    fn completion_and_unexpected_worker_exit_have_distinct_states() {
        let doc = Document::default();
        let settings = OpticalSettings::default();
        let mut view = TiltView::default();
        view.source = tilt::stamp(
            &doc,
            settings.ior,
            settings.max_bounces,
            view.config,
            view.mode,
        );
        let (tx, receiver) = mpsc::channel();
        view.job = Some(Job {
            receiver,
            cancel: Arc::new(AtomicBool::new(false)),
        });
        tx.send(Message::Done).unwrap();
        view.reconcile(&doc, &settings);
        assert!(view.complete && view.job.is_none());
        let (tx, receiver) = mpsc::channel();
        view.job = Some(Job {
            receiver,
            cancel: Arc::new(AtomicBool::new(false)),
        });
        drop(tx);
        view.reconcile(&doc, &settings);
        assert!(!view.complete && view.job.is_none());
        assert!(view.message.contains("unexpectedly"));
    }
}
