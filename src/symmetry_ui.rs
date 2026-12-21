use super::*;
use crate::controls::RaisedUi;
use gemcraft::symmetry::{self, Input, PendingCut, Report};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc,
    },
    time::Duration,
};

struct Stamp {
    bytes: Vec<u8>,
    revision: u64,
    pending: Option<PendingCut>,
    girdle: Option<u64>,
    side: Side,
    order: u32,
    tolerance: f64,
}
pub(super) struct RepairState {
    pub open: bool,
    pub preview: Option<usize>,
    include_pending: bool,
    girdle: Option<u64>,
    side: Side,
    order: u32,
    tolerance: f64,
    stamp: Option<Stamp>,
    receiver: Option<mpsc::Receiver<Result<Report, String>>>,
    cancel: Arc<AtomicBool>,
    progress: Arc<AtomicUsize>,
    report: Option<Report>,
    message: String,
}
impl Default for RepairState {
    fn default() -> Self {
        Self {
            open: false,
            preview: None,
            include_pending: false,
            girdle: None,
            side: Side::Pavilion,
            order: 8,
            tolerance: 0.001,
            stamp: None,
            receiver: None,
            cancel: Arc::new(AtomicBool::new(false)),
            progress: Arc::new(AtomicUsize::new(0)),
            report: None,
            message: String::new(),
        }
    }
}
impl Drop for RepairState {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}
impl RepairState {
    fn clear(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.receiver = None;
        self.report = None;
        self.preview = None;
        self.stamp = None;
    }
}
impl GemCraft {
    fn symmetry_pending(&self) -> Result<Option<PendingCut>, String> {
        if !self.repair.include_pending {
            return Ok(None);
        }
        if self.preview.is_none() {
            return Err("The pending cut is invalid or removes no material. Correct it or uncheck Include pending cut.".into());
        }
        Ok(Some(PendingCut {
            spec: self.parse_fields()?,
            meets: if self.editing.keep_links {
                self.editing.meets.clone()
            } else {
                vec![]
            },
            override_depth: self.editing.override_depth,
        }))
    }
    fn symmetry_stamp_matches(&self) -> bool {
        self.repair.stamp.as_ref().is_some_and(|s| {
            s.revision == self.doc.revision
                && s.bytes == self.editing.current
                && s.girdle == self.repair.girdle
                && s.side == self.repair.side
                && s.order == self.repair.order
                && s.tolerance == self.repair.tolerance
                && self.editing.edit_id.is_none()
                && self.symmetry_pending().ok().as_ref() == Some(&s.pending)
        })
    }
    pub(super) fn symmetry_tick(&mut self, ctx: &egui::Context) {
        if self.repair.stamp.is_some() && !self.symmetry_stamp_matches() {
            self.repair.clear();
            self.repair.message = "Inputs changed. Run the check again.".into();
        }
        if let Some(receiver) = &self.repair.receiver {
            match receiver.try_recv() {
                Ok(result) => {
                    self.repair.receiver = None;
                    match result {
                        Ok(report) => {
                            self.repair.report = Some(report);
                            self.repair.message.clear();
                        }
                        Err(e) => self.repair.message = e,
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.repair.receiver = None;
                    self.repair.message = "The check stopped before returning a result.".into();
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(40))
                }
            }
        }
    }
    pub(super) fn symmetry_button(&mut self, ui: &mut egui::Ui) {
        if ui
            .raised_button("Check girdle symmetry…")
            .part_hover(
                format!(
                    "Checks that the girdle outline repeats evenly around the gear.\n\n{}",
                    crate::terms::GIRDLE
                ),
                &[crate::terms::Part::Girdle],
            )
            .clicked()
        {
            self.repair.open = true;
            self.repair.include_pending = self.preview.is_some() && self.editing.edit_id.is_none();
            self.repair.girdle = None;
            if let Ok(spec) = self.parse_fields()
                && spec.angle == 90.0
            {
                self.repair.order = spec.symmetry.clamp(2, 32);
            }
        }
    }
    fn run_symmetry(&mut self) {
        self.repair.clear();
        if self.editing.edit_id.is_some() {
            self.repair.message = "Apply or cancel the current tier edit first.".into();
            return;
        }
        let pending = match self.symmetry_pending() {
            Ok(p) => p,
            Err(e) => {
                self.repair.message = e;
                return;
            }
        };
        let bytes = match gemcraft::persistence::encode(&self.doc) {
            Ok(b) => b,
            Err(e) => {
                self.repair.message = e;
                return;
            }
        };
        let input = Input {
            base: self.doc.working_copy(),
            pending: pending.clone(),
            girdle_id: self.repair.girdle,
            side: self.repair.side,
            order: self.repair.order,
            tolerance_mm: self.repair.tolerance,
        };
        self.repair.stamp = Some(Stamp {
            bytes,
            revision: self.doc.revision,
            pending,
            girdle: self.repair.girdle,
            side: self.repair.side,
            order: self.repair.order,
            tolerance: self.repair.tolerance,
        });
        self.repair.cancel = Arc::new(AtomicBool::new(false));
        self.repair.progress = Arc::new(AtomicUsize::new(0));
        let cancel = self.repair.cancel.clone();
        let progress = self.repair.progress.clone();
        let (tx, rx) = mpsc::channel();
        self.repair.receiver = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(symmetry::solve(input, &cancel, &progress));
        });
    }
    fn apply_symmetry(&mut self, index: usize) {
        if !self.symmetry_stamp_matches()
            || gemcraft::persistence::encode(&self.doc).ok().as_ref()
                != self.repair.stamp.as_ref().map(|s| &s.bytes)
        {
            self.repair.clear();
            self.repair.message = "Design changed. Run the check again before applying.".into();
            return;
        }
        let Some(candidate) = self
            .repair
            .report
            .as_ref()
            .and_then(|r| r.proposals.get(index))
            .map(|p| p.repaired.working_copy())
        else {
            return;
        };
        self.doc.apply_candidate(candidate);
        self.repair.clear();
        self.repair.message =
            "Proposed edit applied as one undo step. Pending cuts remain uncommitted; run again to verify.".into();
        self.selected = None;
        self.invalidate();
        self.status = self.repair.message.clone();
    }
    pub(super) fn symmetry_preview(&self) -> Option<&gemcraft::geometry::Solid> {
        if !self.symmetry_stamp_matches() {
            return None;
        }
        self.repair
            .report
            .as_ref()?
            .proposals
            .get(self.repair.preview?)
            .map(|p| &p.solid)
    }
    pub(super) fn symmetry_scene(&self) -> Option<&gemcraft::geometry::Solid> {
        if !self.repair.open || self.editing.pick.is_some() || !self.symmetry_stamp_matches() {
            return None;
        }
        let report = self.repair.report.as_ref()?;
        Some(self.symmetry_preview().unwrap_or(&report.original_solid))
    }
    pub(super) fn symmetry_blocks_cut(&self) -> bool {
        self.symmetry_scene().is_some()
            && (self.repair.preview.is_some() || !self.repair.include_pending)
    }
    pub(super) fn symmetry_has_pending(&self) -> bool {
        self.repair.include_pending
    }
    pub(super) fn symmetry_markers(&self, ui: &egui::Ui, rect: egui::Rect) {
        if !self.repair.open || !self.symmetry_stamp_matches() {
            return;
        }
        let Some(report) = &self.repair.report else {
            return;
        };
        let m = self
            .repair
            .preview
            .and_then(|i| report.proposals.get(i))
            .map(|p| &p.measure)
            .unwrap_or(&report.original);
        let color = if m.deviation_mm <= self.repair.tolerance {
            accent()
        } else {
            Color32::from_rgb(245, 118, 133)
        };
        for (point, error) in &m.markers {
            if *error > self.repair.tolerance || self.repair.preview.is_some() {
                ui.painter_at(rect).circle_stroke(
                    viewport::project(self.camera, rect, *point),
                    5.0,
                    egui::Stroke::new(1.8, color),
                );
            }
        }
    }
    pub(super) fn symmetry_dialog(&mut self, ctx: &egui::Context) {
        if !self.repair.open {
            return;
        }
        let mut open = true;
        let mut run = false;
        let mut apply = None;
        egui::Window::new("Girdle symmetry check").open(&mut open).default_width(450.0).default_height(540.0).default_pos(egui::pos2(16.0,100.0)).constrain_to(ctx.viewport_rect().shrink(8.0)).max_height(570.0).vscroll(true).resizable(true).show(ctx,|ui|{
            ui.label("On demand only. Angles and gears are locked. Intentional asymmetry can be left unchanged.");
            let running=self.repair.receiver.is_some();
            let has_report=self.repair.report.is_some();
            let mut settings=|ui:&mut egui::Ui| {ui.add_enabled_ui(!running,|ui|{
                ui.horizontal(|ui|{ui.label("Requested rotational symmetry");ui.add(egui::DragValue::new(&mut self.repair.order).range(2..=32));});
                ui.horizontal(|ui|{ui.label("Tolerance");ui.add(egui::DragValue::new(&mut self.repair.tolerance).speed(0.0001).range(0.000001..=1.0).max_decimals(6).suffix(" mm"));});
                ui.horizontal(|ui|{ui.selectable_value(&mut self.repair.side,Side::Pavilion,"Pavilion seam");ui.selectable_value(&mut self.repair.side,Side::Crown,"Crown seam");});
                ui.checkbox(&mut self.repair.include_pending,"Include pending cut (kept uncommitted)");
                let name=self.repair.girdle.and_then(|id|self.doc.tiers.iter().find(|t|t.id==id)).map(|t|t.name.clone()).unwrap_or_else(||"Latest / pending 90° tier".into());
                egui::ComboBox::from_label("Girdle").selected_text(name).show_ui(ui,|ui|{ui.selectable_value(&mut self.repair.girdle,None,"Latest / pending 90° tier");for t in self.doc.tiers.iter().filter(|t|t.spec.angle==90.0){ui.selectable_value(&mut self.repair.girdle,Some(t.id),&t.name);}});
            });};
            if has_report {ui.collapsing("Check settings",settings);}else{settings(ui);}
            if ui.add_enabled(!running,crate::controls::RaisedButton::new("Run check")).clicked(){run=true;}
            if running {ui.horizontal(|ui|{ui.spinner();ui.label(format!("{} trials checked",self.repair.progress.load(Ordering::Relaxed)));if ui.raised_button("Cancel check").clicked(){self.repair.clear();self.repair.message="Check cancelled. Design unchanged.".into();}});}
            if !self.repair.message.is_empty(){ui.colored_label(amber(),&self.repair.message);}
            if let Some(report)=&self.repair.report {
                ui.separator();ui.label(format!("{} · sampled seam deviation: {:.6} mm",report.girdle_name,report.original.deviation_mm));
                ui.label(format!("{} seam samples compared after ±one symmetry step about the design Z axis.",report.original.sample_count));
                if report.original.deviation_mm<=self.repair.tolerance {ui.colored_label(accent(),"Matches the requested symmetry within tolerance. No repair needed.");}
                else {ui.colored_label(amber(),"Does not match the requested symmetry. This may be intentional.");}
                if ui.raised_button("Show original / stop repair preview").clicked(){self.repair.preview=None;}
                egui::ScrollArea::vertical().max_height(240.0).show(ui,|ui|{
                    for (i,proposal) in report.proposals.iter().enumerate(){
                        ui.separator();ui.label(RichText::new(format!("Proposal {} · residual {:.6} mm{}",i+1,proposal.measure.deviation_mm,if proposal.measure.deviation_mm<=self.repair.tolerance{" · within tolerance"}else{" · improves only"})).strong());
                        for c in &proposal.changes {ui.label(format!("{} (ID {}) · angle {:.2}° unchanged\nTeeth {:?} -> {:?}\nDepth {:.6} -> {:.6} mm",c.name,c.tier_id,c.angle,c.old_teeth,c.new_teeth,c.old_depth_mm,c.new_depth_mm));}
                        let delta=(proposal.solid.volume()-report.original_solid.volume())*MM_PER_UNIT.powi(3);ui.label(format!("Shown design volume change: {delta:+.4} mm³"));
                        ui.horizontal(|ui|{if ui.raised_button("Preview proposal").clicked(){self.repair.preview=Some(i);}
                        if ui.raised_button("Apply this repair").clicked(){apply=Some(i);}});
                    }
                    if report.proposals.is_empty()&&report.original.deviation_mm>self.repair.tolerance {ui.label("No safe improving repair found in this search. The design is unchanged.");}
                });
                ui.label(format!("{} trials{}. Search changes one regular tier at a time: integer phase shifts and unlinked depth matching among equal-angle/equal-count peers. This is not a general optimizer.",report.trials,if report.limited{" (trial limit reached)"}else{""}));
            }
        });
        if run {
            self.run_symmetry();
            ctx.request_repaint();
        }
        if let Some(i) = apply {
            self.apply_symmetry(i);
        }
        self.repair.open = open;
        if !open {
            self.repair.clear();
        }
    }
    pub(super) fn symmetry_diagnostics(&self) -> serde_json::Value {
        serde_json::json!({"open":self.repair.open,"running":self.repair.receiver.is_some(),"order":self.repair.order,"preview":self.repair.preview,"message":self.repair.message,"deviation_mm":self.repair.report.as_ref().map(|r|r.original.deviation_mm),"trials":self.repair.report.as_ref().map(|r|r.trials),"proposals":self.repair.report.as_ref().map(|r|r.proposals.iter().map(|p|serde_json::json!({"residual_mm":p.measure.deviation_mm,"shift":p.shift,"changes":p.changes.iter().map(|c|serde_json::json!({"tier_id":c.tier_id,"angle":c.angle,"old_teeth":c.old_teeth,"new_teeth":c.new_teeth,"old_depth_mm":c.old_depth_mm,"new_depth_mm":c.new_depth_mm})).collect::<Vec<_>>()})).collect::<Vec<_>>())})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn app() -> GemCraft {
        let mut app = GemCraft::initial_state(None, None, "test".into(), false);
        app.doc
            .commit(CutSpec {
                angle: 45.0,
                offset: 0.7065,
                index: 0,
                symmetry: 4,
                ..Default::default()
            })
            .unwrap();
        app.doc
            .commit(CutSpec {
                angle: 45.0,
                offset: 0.7065,
                index: 13,
                symmetry: 4,
                ..Default::default()
            })
            .unwrap();
        app.spec = CutSpec {
            angle: 90.0,
            offset: 0.90346,
            symmetry: 8,
            ..Default::default()
        };
        app.sync_fields();
        app.invalidate();
        app.repair.open = true;
        app.repair.include_pending = true;
        app
    }
    fn frame(
        ctx: &egui::Context,
        app: &mut GemCraft,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        super::super::configure_ui(ctx);
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(1264.0, 680.0),
                )),
                events,
                ..Default::default()
            },
            |ui| app.draw(ui),
        );
        output.textures_delta.clear();
        output
    }
    fn click(ctx: &egui::Context, app: &mut GemCraft, label: &str) {
        for _ in 0..3 {
            frame(ctx, app, vec![]);
        }
        let output = frame(ctx, app, vec![]);
        let (pos, clip) = output
            .shapes
            .iter()
            .find_map(|s| {
                if let egui::Shape::Text(t) = &s.shape {
                    if t.galley.text() == label {
                        Some((t.pos + t.galley.size() * 0.5, s.clip_rect))
                    } else {
                        None
                    }
                } else {
                    None
                }
            })
            .unwrap_or_else(|| {
                panic!(
                    "Missing {label}; proposals {:?}; text {:?}",
                    app.repair.report.as_ref().map(|r| r.proposals.len()),
                    output
                        .shapes
                        .iter()
                        .filter_map(|s| if let egui::Shape::Text(t) = &s.shape {
                            Some(t.galley.text().to_string())
                        } else {
                            None
                        })
                        .collect::<Vec<_>>()
                )
            });
        assert!(clip.contains(pos), "{label} is clipped");
        for pressed in [true, false] {
            frame(
                ctx,
                app,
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
    }
    fn wait(ctx: &egui::Context, app: &mut GemCraft) {
        let end = std::time::Instant::now() + Duration::from_secs(3);
        while app.repair.receiver.is_some() && std::time::Instant::now() < end {
            frame(ctx, app, vec![]);
            std::thread::yield_now();
        }
        assert!(app.repair.report.is_some(), "{}", app.repair.message);
    }
    #[test]
    fn run_preview_and_apply_are_explicit_and_pending_cut_stays_uncommitted() {
        let ctx = egui::Context::default();
        let mut app = app();
        let original = gemcraft::persistence::encode(&app.doc).unwrap();
        click(&ctx, &mut app, "Run check");
        wait(&ctx, &mut app);
        assert!(app.repair.report.as_ref().unwrap().original.deviation_mm > 0.01);
        assert_eq!(gemcraft::persistence::encode(&app.doc).unwrap(), original);
        click(&ctx, &mut app, "Preview proposal");
        assert_eq!(app.repair.preview, Some(0));
        assert!(app.symmetry_preview().is_some());
        assert_eq!(gemcraft::persistence::encode(&app.doc).unwrap(), original);
        click(&ctx, &mut app, "Apply this repair");
        assert_eq!(app.doc.tiers.len(), 2);
        assert_eq!(app.doc.tiers[1].facets[0].tooth, 12);
        assert!(app.preview.is_some());
        assert_eq!(app.parse_fields().unwrap().angle, 90.0);
        app.undo();
        assert_eq!(gemcraft::persistence::encode(&app.doc).unwrap(), original);
    }
    #[test]
    fn changed_inputs_invalidate_report_and_block_stale_application() {
        let ctx = egui::Context::default();
        let mut app = app();
        frame(&ctx, &mut app, vec![]);
        app.run_symmetry();
        wait(&ctx, &mut app);
        let original = gemcraft::persistence::encode(&app.doc).unwrap();
        app.index_text = "1".into();
        app.invalidate();
        app.symmetry_tick(&ctx);
        assert!(app.repair.report.is_none());
        app.apply_symmetry(0);
        assert_eq!(original, gemcraft::persistence::encode(&app.doc).unwrap());
    }
    #[test]
    fn excluding_a_pending_cut_shows_the_checked_source_and_blocks_mismatched_cut() {
        let ctx = egui::Context::default();
        let mut app = app();
        app.doc.commit(app.parse_fields().unwrap()).unwrap();
        app.spec = CutSpec {
            side: Side::Crown,
            angle: 32.0,
            offset: 0.8,
            ..Default::default()
        };
        app.sync_fields();
        app.invalidate();
        assert!(app.preview.is_some());
        app.repair.include_pending = false;
        frame(&ctx, &mut app, vec![]);
        app.run_symmetry();
        wait(&ctx, &mut app);
        assert!((app.symmetry_scene().unwrap().volume() - app.doc.solid.volume()).abs() < 1e-10);
        assert!(app.symmetry_blocks_cut());
        assert!(!app.symmetry_has_pending());
        let output = frame(&ctx, &mut app, vec![]);
        assert!(!output.shapes.iter().any(
            |s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text().starts_with("Lap plane"))
        ));
    }
}
