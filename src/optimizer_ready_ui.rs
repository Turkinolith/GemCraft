use crate::controls::{RaisedButton, RaisedUi};
use eframe::egui;
use gemcraft::{
    optimizer,
    optimizer_readiness::{self, Diagnosis, Edit, SearchResult},
    parametric::{Document, MM_PER_UNIT},
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};

pub struct ReviewRequest {
    pub source: Vec<u8>,
    pub edit: Edit,
    pub verified: bool,
}
enum Message {
    Progress(usize),
    Done(Result<SearchResult, String>),
}
struct Job {
    receiver: mpsc::Receiver<Message>,
    cancel: Arc<AtomicBool>,
}
#[derive(Default)]
pub struct Preparation {
    source: Vec<u8>,
    diagnosis: Option<Diagnosis>,
    job: Option<Job>,
    edits: Vec<Edit>,
    message: String,
    trials: usize,
    request: Option<ReviewRequest>,
    pub find_rect: Option<egui::Rect>,
    pub review_rect: Option<egui::Rect>,
    /// Scrolls the first proposed edit into view once, when results arrive.
    reveal: bool,
}
impl Drop for Preparation {
    fn drop(&mut self) {
        self.cancel();
    }
}
impl Preparation {
    pub fn cancel(&mut self) {
        if let Some(j) = self.job.take() {
            j.cancel.store(true, Ordering::Release);
        }
    }
    pub fn reset(&mut self) {
        self.cancel();
        self.source.clear();
        self.diagnosis = None;
        self.edits.clear();
        self.message.clear();
        self.request = None;
        self.trials = 0;
        self.find_rect = None;
        self.review_rect = None;
    }
    pub fn take_request(&mut self) -> Option<ReviewRequest> {
        self.request.take()
    }
    pub fn start(&mut self, ctx: &egui::Context, doc: &Document) {
        self.cancel();
        self.edits.clear();
        self.trials = 0;
        self.source = optimizer::source_key(doc);
        self.diagnosis = optimizer_readiness::diagnose(doc);
        if self.diagnosis.as_ref().is_none_or(|d| !d.can_search) {
            self.message="Follow the listed construction/gear guidance; this case has no bounded preparation search.".into();
            return;
        }
        let source = doc.working_copy();
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        let (tx, receiver) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = optimizer_readiness::search(&source, &stop, |n| {
                let _ = tx.send(Message::Progress(n));
                ctx.request_repaint();
            });
            if !stop.load(Ordering::Acquire) {
                let _ = tx.send(Message::Done(result));
                ctx.request_repaint();
            }
        });
        self.job = Some(Job { receiver, cancel });
        self.message = "Testing angle-preserving single-tier edits…".into();
    }
    fn reconcile(&mut self, doc: &Document) {
        let key = optimizer::source_key(doc);
        if self.source != key {
            self.reset();
            self.source = key;
            self.diagnosis = optimizer_readiness::diagnose(doc);
        }
        loop {
            match self.job.as_ref().map(|j| j.receiver.try_recv()) {
                Some(Ok(Message::Progress(n))) => self.trials = n,
                Some(Ok(Message::Done(r))) => {
                    self.job = None;
                    match r {
                        Ok(r) => {
                            self.trials = r.trials;
                            self.edits = r.edits;
                            self.reveal = true;
                            self.message = if self.edits.is_empty() {
                                "No verified single-tier fix found. The cut is unchanged. Use the measured tier guidance; a multi-tier redesign or broader optimizer support may be needed.".into()
                            } else {
                                format!(
                                    "{} compatible edit(s) verified in {} trials{}. Review before applying; no optical score has been optimized yet.",
                                    self.edits.len(),
                                    r.trials,
                                    if r.limited {
                                        " (search limit reached)"
                                    } else {
                                        ""
                                    }
                                )
                            };
                        }
                        Err(e) => self.message = e,
                    };
                    break;
                }
                Some(Err(mpsc::TryRecvError::Disconnected)) => {
                    self.cancel();
                    self.message = "Preparation worker ended without a result.".into();
                    break;
                }
                _ => break,
            }
        }
    }
    pub fn show(&mut self, ui: &mut egui::Ui, doc: &Document, allowed: bool) -> bool {
        self.reconcile(doc);
        let Some(d) = self.diagnosis.clone() else {
            self.cancel();
            return false;
        };
        if doc.has_source_geometry() {
            // The optimizer window offers Import / gear review for this case.
            return false;
        }
        self.find_rect = None;
        self.review_rect = None;
        ui.group(|ui| {
            ui.strong("Prepare this design for optimization");
            ui.colored_label(egui::Color32::YELLOW, &d.reason);
            ui.small("This can be a valid intentional cut. These requirements belong to the current ratio optimizer; no repair is automatic.");
            for line in d.details.iter().filter(|s| s.starts_with("Upper (") || s.starts_with("Lower (")) {
                ui.label(line);
            }
            ui.collapsing("Affected tiers and editing guidance", |ui| {
                egui::ScrollArea::vertical().max_height(170.).show(ui, |ui| {
                    for line in &d.details { ui.label(line); }
                    for id in &d.tiers {
                        let Some(t) = doc.tiers.iter().find(|t| t.id == *id) else { continue; };
                        if ui.add_enabled(allowed, RaisedButton::new(format!("Edit {}…", t.name))).clicked() {
                            self.request = Some(ReviewRequest {
                                source: self.source.clone(), verified: false,
                                edit: Edit {
                                    tier_id: t.id, name: t.name.clone(), spec: t.spec,
                                    teeth: t.facets.iter().map(|f| f.tooth).collect(),
                                    old_teeth: t.facets.iter().map(|f| f.tooth).collect(),
                                    old_depth_mm: t.spec.offset * MM_PER_UNIT, shift: 0,
                                },
                            });
                        }
                    }
                });
            });
            if d.can_search {
                ui.horizontal_wrapped(|ui| {
                    let r = ui.add_enabled(self.job.is_none(), RaisedButton::new("Find compatible edits…"));
                    self.find_rect = Some(r.rect);
                    if r.clicked() { self.start(ui.ctx(), doc); }
                    if self.job.is_some() {
                        ui.spinner();
                        if ui.raised_button("Cancel preparation").clicked() {
                            self.cancel();
                            self.message = "Preparation cancelled. Design unchanged.".into();
                        }
                    }
                    ui.small(format!("{} / 256 trials", self.trials));
                });
                ui.small("Tests integer index rotations and matching depths while keeping cutting angles and the girdle outline. Linked tiers must remain valid. This is a preparation edit, separate from optical optimization.");
            }
            if !self.message.is_empty() { ui.label(&self.message); }
            if !self.edits.is_empty() {
                ui.small("Preparation can change girdle thickness and optical appearance. Review the stone, then reopen the optimizer after applying.");
            }
            for (i, e) in self.edits.iter().enumerate() {
                ui.push_id(i, |ui| {
                    ui.separator();
                    ui.strong(&e.name);
                    let indices = |teeth: &[u32]| teeth.iter().map(|v| if *v == 0 { doc.gear.to_string() } else { v.to_string() }).collect::<Vec<_>>().join(", ");
                    ui.label(format!("Indices {} to {} (shift {:+} teeth)", indices(&e.old_teeth), indices(&e.teeth), e.shift));
                    ui.label(format!("Depth {:.4} to {:.4} mm; angle stays {:.2}°", e.old_depth_mm, e.spec.offset * MM_PER_UNIT, e.spec.angle));
                    let r = ui.add_enabled(allowed && self.job.is_none(), RaisedButton::new("Review proposed tier edit…"));
                    if i == 0 {
                        self.review_rect = Some(r.rect);
                        if std::mem::take(&mut self.reveal) { r.scroll_to_me_animation(Some(egui::Align::Center), egui::style::ScrollAnimation::none()); }
                    }
                    if r.clicked() {
                        self.request = Some(ReviewRequest { source: self.source.clone(), edit: e.clone(), verified: true });
                    }
                });
            }
        });
        self.request.is_some()
    }
    pub fn diagnostics(&self) -> serde_json::Value {
        serde_json::json!({"blocked":self.diagnosis.is_some(),"reason":self.diagnosis.as_ref().map(|d|&d.reason),"running":self.job.is_some(),"trials":self.trials,"edits":self.edits.iter().map(|e|serde_json::json!({"tier":e.name,"tier_id":e.tier_id,"shift":e.shift,"old_depth_mm":e.old_depth_mm,"new_depth_mm":e.spec.offset*MM_PER_UNIT})).collect::<Vec<_>>(),"message":self.message})
    }
}
