use crate::{
    camera::{Camera, OrbitGesture},
    controls::{RaisedButton, RaisedUi},
    viewport::{self, ViewScene},
};
use eframe::egui::{self, Rect, RichText};
use gemcraft::{
    cutting_assistant::{self, Action, Playback, Position, Snapshot},
    parametric::Document,
    persistence,
};
use std::{collections::BTreeMap, sync::Arc};

#[derive(Clone)]
struct InstructionDrag {
    id: u64,
    source: Arc<Vec<u8>>,
}
pub struct Reorder {
    pub order: Vec<u64>,
    pub source: Arc<Vec<u8>>,
}
pub struct CuttingAssistant {
    pub open: bool,
    playback: Option<Playback>,
    scene: Option<Snapshot>,
    source: Arc<Vec<u8>>,
    camera: Camera,
    gesture: OrbitGesture,
    show_numbers: bool,
    /// Sharing with a phone or tablet beside the machine.
    pub companion: crate::bench_ui::Companion,
    /// The plan id last sent to a paired device.
    published: Option<String>,
    error: Option<String>,
    message: String,
    pub canvas: Option<Rect>,
    pub rows: BTreeMap<u64, Rect>,
    pub handles: BTreeMap<u64, Rect>,
}
impl Default for CuttingAssistant {
    fn default() -> Self {
        Self {
            open: false,
            playback: None,
            scene: None,
            source: Arc::new(vec![]),
            camera: Camera::default(),
            gesture: OrbitGesture::default(),
            show_numbers: true,
            companion: Default::default(),
            published: None,
            error: None,
            message: String::new(),
            canvas: None,
            rows: BTreeMap::new(),
            handles: BTreeMap::new(),
        }
    }
}
/// Label each visible cut facet with its number, at its projected center.
/// Facets seen edge-on or too small for a label are skipped.
fn paint_numbers(ui: &egui::Ui, rect: Rect, camera: Camera, scene: &Snapshot) {
    let painter = ui.painter_at(rect);
    let (_, _, eye) = camera.axes();
    for (face, number) in scene.solid.faces.iter().zip(&scene.numbers) {
        let Some(number) = number else { continue };
        if face.normal.dot(eye) < 0.2 || face.vertices.len() < 3 {
            continue;
        }
        let points: Vec<egui::Pos2> = face
            .vertices
            .iter()
            .map(|v| viewport::project(camera, rect, *v))
            .collect();
        let area = points
            .iter()
            .zip(points.iter().cycle().skip(1))
            .map(|(a, b)| a.x * b.y - b.x * a.y)
            .sum::<f32>()
            .abs()
            / 2.;
        let text = number.to_string();
        let active = scene.highlight == Some(number - 1);
        if area < 90. * text.len() as f32 && !active {
            continue;
        }
        let center = points
            .iter()
            .fold(egui::Vec2::ZERO, |sum, p| sum + p.to_vec2())
            / points.len() as f32;
        let font = egui::FontId::proportional(if active { 14. } else { 11. });
        for offset in [[-1., 0.], [1., 0.], [0., -1.], [0., 1.]] {
            painter.text(
                center.to_pos2() + egui::Vec2::from(offset),
                egui::Align2::CENTER_CENTER,
                &text,
                font.clone(),
                egui::Color32::from_black_alpha(210),
            );
        }
        let color = if active {
            viewport::amber()
        } else {
            egui::Color32::from_gray(240)
        };
        painter.text(
            center.to_pos2(),
            egui::Align2::CENTER_CENTER,
            &text,
            font,
            color,
        );
    }
}
impl CuttingAssistant {
    pub fn open_from(&mut self, doc: &Document) {
        self.open = true;
        self.reconcile(doc);
    }
    fn reconcile(&mut self, doc: &Document) {
        let source = persistence::encode(doc).unwrap_or_default();
        if *self.source == source {
            return;
        }
        self.source = Arc::new(source);
        self.scene = None;
        self.playback = None;
        self.error = None;
        self.gesture = OrbitGesture::default();
        self.camera.extent = doc.view_extent();
        self.message = "Design/instructions refreshed. Playback is at Begin.".into();
        match Playback::new(doc) {
            Ok(p) => {
                self.scene = p.snapshot().ok();
                self.playback = Some(p);
            }
            Err(e) => self.error = Some(e),
        }
    }
    pub fn act(&mut self, action: Action) {
        if let Some(p) = &mut self.playback {
            match p.act(action).and_then(|_| p.snapshot()) {
                Ok(scene) => {
                    self.scene = Some(scene);
                    self.error = None;
                    self.message =
                        "Playback only. Saved cut planes and relationships are unchanged.".into();
                }
                Err(e) => {
                    self.scene = None;
                    self.error = Some(e);
                }
            }
        }
    }
    pub fn go_to(&mut self, count: usize) {
        if let Some(p) = &mut self.playback {
            p.go_to(count);
            self.scene = p.snapshot().ok();
        }
    }
    /// Run the phone / tablet window and keep a paired device in step, even
    /// while this window is closed. Returns true when the pairing key changed.
    pub fn companion_frame(
        &mut self,
        ctx: &egui::Context,
        doc: &Document,
        angle_decimals: usize,
        key: &mut String,
    ) -> bool {
        let serving = self.companion.server().map(|s| s.link.clone());
        let changed = self.companion.window(ctx, key);
        let Some(server) = self.companion.server() else {
            self.published = None;
            return changed;
        };
        if serving.as_deref() != Some(server.link.as_str()) || changed {
            self.published = None;
        }
        self.reconcile(doc);
        let commands = self
            .companion
            .server()
            .map(|s| s.take_commands())
            .unwrap_or_default();
        for command in commands {
            match command {
                gemcraft::bench::Command::Act(a) => self.act(a),
                gemcraft::bench::Command::GoTo(n) => self.go_to(n),
            }
        }
        let Some(server) = self.companion.server() else {
            return changed;
        };
        let id = gemcraft::bench::plan_id(&self.source, angle_decimals);
        if self.published.as_ref() != Some(&id) {
            let plan = match &self.playback {
                Some(p) => gemcraft::bench::plan_json(p, &doc.title, angle_decimals),
                None => serde_json::json!({
                    "title": doc.title, "error": self.error.clone().unwrap_or_default(),
                    "total": 0, "rows": [], "placements": [], "rough": [], "warnings": [],
                }),
            };
            server.publish_plan(id.clone(), plan.to_string());
            self.published = Some(id);
        }
        if let Some(p) = &self.playback {
            server.publish_position(gemcraft::bench::position_json(p).to_string());
        }
        changed
    }
    pub fn window(
        &mut self,
        ctx: &egui::Context,
        doc: &Document,
        reorder_allowed: bool,
        angle_decimals: usize,
    ) -> Option<Reorder> {
        if !self.open {
            return None;
        }
        self.reconcile(doc);
        self.rows.clear();
        self.handles.clear();
        let mut open = true;
        let mut close = false;
        let mut action = None;
        let mut reorder = None;
        egui::Window::new("Cutting Assistant")
            .id(egui::Id::new("cutting_assistant"))
            .open(&mut open).default_size([1100.,610.]).min_size([740.,420.])
            .max_size((ctx.content_rect().size()-egui::vec2(24.,40.)).max(egui::vec2(740.,420.)))
            .show(ctx,|ui|{
                ui.spacing_mut().item_spacing.y=5.;
                ui.spacing_mut().button_padding.y=4.;
                let width=ui.available_width();let height=(ui.available_height()*0.38).clamp(200.,280.);
                ui.horizontal_top(|ui|{
                    let (rect,response)=ui.allocate_exact_size(egui::vec2(width*0.57,height),egui::Sense::click_and_drag());
                    self.canvas=Some(rect);self.gesture.update_ui(&mut self.camera,rect,ui);
                    if response.hovered(){let delta=ui.input(|i|i.smooth_scroll_delta.y);self.camera.zoom_by(delta);}
                    if response.double_clicked(){self.camera=Camera{extent:doc.view_extent(),..Default::default()};}
                    if let Some(scene)=&self.scene {
                        viewport::paint(ui,rect,ViewScene{camera:self.camera,solid:&scene.solid,pending:scene.highlight,selected:None,filled:true,wire:true,hidden:false,ghost:None,gear:doc.gear,cut:None,index_guides:None,index_drag:None});
                        if self.show_numbers {paint_numbers(ui,rect,self.camera,scene);}
                    }
                    ui.allocate_ui_with_layout(egui::vec2(width*0.43-12.,height),egui::Layout::top_down(egui::Align::Min),|ui|{
                        let p=self.playback.as_ref();
                        let active=p.and_then(|p|p.active_tier().map(|i|(&p.rows[i],p.position)));
                        ui.small("CURRENT PLACEMENT");
                        let callout=p.and_then(|p|match p.position{Position::Facet{tier,facet}=>p.callout(p.rows[tier].start+facet),_=>None});
                        let heading=match (&callout,active,p.map(|p|p.position)){
                            (Some((head,_)),_,_)=>head.clone(),
                            (None,Some((row,_)),_)=>row.title(),
                            (None,None,Some(Position::End))=>"Finished design".into(),
                            _=>"Initial rough".into(),
                        };
                        ui.label(RichText::new(heading).strong().size(20.));
                        if callout.is_some() && let Some((row,_))=active {ui.label(format!("Tier {}",row.title()));}
                        let (angle,index)=active.map_or((String::new(),String::new()),|(r,pos)|{
                            if let Position::Facet{facet,..}=pos {
                                let placement=&r.placements[facet];(format!("{:.*}°",angle_decimals,placement.angle),placement.index.clone())
                            } else {
                                let first=r.placements[0].angle;
                                let angle=if r.placements.iter().all(|p|(p.angle-first).abs()<1e-8){format!("{:.*}°",angle_decimals,first)}else{"Mixed source angles".into()};
                                (angle,"All placements in tier".into())
                            }
                        });
                        if active.is_some() {ui.label(format!("Angle: {angle}")).on_hover_text(crate::terms::CUT_ANGLE);ui.label(format!("Index: {index}")).on_hover_text(crate::terms::INDEX);}
                        if let Some((_,Some(meet)))=&callout {
                            let mut text=meet.clone();text.replace_range(..1,&text[..1].to_uppercase());
                            ui.label(RichText::new(text).strong().color(viewport::accent())).on_hover_text(format!("Facet numbers are in cutting order and appear on the stone view.\n\n{}",crate::terms::MEETPOINT));
                        }
                        let back=p.is_some_and(Playback::can_back);let forward=p.is_some_and(Playback::can_forward);
                        // Back on the left, forward on the right; one step size per row.
                        let button_width=((ui.available_width()-6.)/2.).clamp(96.,190.);
                        egui::Grid::new("assistant_transport").num_columns(2).spacing([6.,6.]).show(ui,|ui|{
                            for (row,(back_label,back_action,forward_label,forward_action)) in [("Prev. Facet",Action::PreviousFacet,"Next Facet",Action::NextFacet),("Prev. Tier",Action::PreviousTier,"Next Tier",Action::NextTier),("Begin",Action::Begin,"End",Action::End)].into_iter().enumerate(){
                                let size=egui::vec2(button_width,if row==0{34.}else{26.});
                                if ui.add_enabled(back,RaisedButton::new(back_label).min_size(size)).clicked(){action=Some(back_action);}
                                if ui.add_enabled(forward,RaisedButton::new(forward_label).min_size(size)).clicked(){action=Some(forward_action);}
                                ui.end_row();
                            }
                        });
                        ui.checkbox(&mut self.show_numbers,"Facet numbers on the stone").on_hover_text("Label each visible cut facet with its number in cutting order, as used in the callouts.");
                        if let Some(p)=p {ui.label(format!("Placements: {} / {}",p.count(),p.total));ui.small(match p.position{Position::Begin=>"Begin · initial rough",Position::End=>"End · finished design",Position::Tier{..}=>"Selected tier is complete",Position::Facet{..}=>"Amber marks the active facet when visible"});}
                    });
                });
                if let Some(e)=&self.error{ui.colored_label(viewport::amber(),e);}
                if self.scene.as_ref().is_some_and(|s|s.no_material){ui.colored_label(viewport::amber(),"This placement removes no material in the current sequence.");}
                ui.separator();
                ui.small("INSTRUCTION ORDER · Click a row to complete that tier; drag its handle to reorder saved instructions.");
                if !reorder_allowed{ui.colored_label(viewport::amber(),"Finish the active tier edit or meetpoint pick before reordering.");}
                if let Some(p)=&self.playback && !p.warnings.is_empty(){
                    egui::CollapsingHeader::new(format!("Sequence warnings ({})",p.warnings.len())).show(ui,|ui|{egui::ScrollArea::vertical().max_height(90.).show(ui,|ui|{for warning in &p.warnings{ui.colored_label(viewport::amber(),warning);}});});
                }
                let list_height=(ui.available_height()-65.).max(85.);
                egui::ScrollArea::vertical().id_salt("assistant_tier_scroll").max_height(list_height).show(ui,|ui|{
                    let mut previous=None;
                    if let Some(p)=&self.playback {
                        for (i,row) in p.rows.iter().enumerate(){
                            if previous!=Some(row.side){ui.label(RichText::new(row.side.name()).strong());previous=Some(row.side);}
                            let indices=row.placements.iter().map(|p|p.index.as_str()).collect::<Vec<_>>().join(" · ");
                            let angles=if row.placements.iter().all(|p|(p.angle-row.placements[0].angle).abs()<1e-8){format!("{:.*}°",angle_decimals,row.placements[0].angle)}else{"Mixed source angles".into()};
                            let n=row.placements.len();let numbers=if n==1{format!("Facet {}",row.start+1)}else{format!("Facets {}–{}",row.start+1,row.start+n)};
                            let mut text=format!("{:02}  {}  {angles}  ·  {numbers}\n{indices}",i+1,row.title());if !row.instructions.is_empty(){text.push('\n');text.push_str(&row.instructions);}
                            let response=ui.horizontal(|ui|{
                                ui.add_enabled_ui(reorder_allowed,|ui|{
                                    let handle=ui.dnd_drag_source(egui::Id::new(("assistant_tier",row.id)),InstructionDrag{id:row.id,source:self.source.clone()},|ui|ui.label("Drag"));
                                    self.handles.insert(row.id,handle.response.rect);
                                });
                                let button=ui.add(RaisedButton::selectable(p.active_tier()==Some(i),text).min_size(egui::vec2((ui.available_width()-10.).max(100.),30.)));
                                if button.clicked(){action=Some(Action::SelectTier(i));}
                            }).response;
                            self.rows.insert(row.id,response.rect);
                            if reorder_allowed && response.dnd_hover_payload::<InstructionDrag>().is_some(){
                                let after=ui.input(|input|input.pointer.interact_pos()).is_some_and(|pos|pos.y>response.rect.center().y);
                                let y=if after{response.rect.bottom()}else{response.rect.top()};ui.painter().hline(response.rect.x_range(),y,egui::Stroke::new(2.,viewport::accent()));
                            }
                            if reorder_allowed && let Some(payload)=response.dnd_release_payload::<InstructionDrag>() {
                                let after=ui.input(|input|input.pointer.interact_pos()).is_some_and(|pos|pos.y>response.rect.center().y);
                                match cutting_assistant::moved_order(&doc.instruction_order,payload.id,row.id,after){
                                    Ok(order) if order!=doc.instruction_order=>reorder=Some(Reorder{order,source:payload.source.clone()}),
                                    Err(e)=>self.message=e,_=>{}
                                }
                            }
                        }
                        if p.rows.is_empty(){ui.label("No authored cuts yet.");}
                    }
                });
                ui.small(&self.message);
                ui.horizontal(|ui|{
                    if ui.raised_button("Close").clicked(){close=true;}
                    let devices=self.companion.devices();
                    let label=if self.companion.server().is_some(){format!("Phone / tablet… ({})",if devices==1{"1 device".to_string()}else{format!("{devices} devices")})}else{"Phone / tablet…".into()};
                    if ui.raised_button(label).on_hover_text("Follow these steps on a phone or tablet beside your faceting machine, over your Wi-Fi.").clicked(){self.companion.open=true;}
                });
            });
        if let Some(a) = action {
            self.act(a);
        }
        self.open = open && !close;
        reorder
    }
    pub fn diagnostics(&self) -> serde_json::Value {
        serde_json::json!({"open":self.open,"position":self.playback.as_ref().map(|p|p.position),"count":self.scene.as_ref().map(|s|s.count),"total":self.playback.as_ref().map(|p|p.total),"active_tier":self.playback.as_ref().and_then(|p|p.active_tier()).and_then(|i|self.playback.as_ref().map(|p|p.rows[i].id)),"proof_volume":self.scene.as_ref().map(|s|s.solid.volume()),"proof_closed":self.scene.as_ref().map(|s|s.solid.validate_closed().is_ok()),"no_material":self.scene.as_ref().is_some_and(|s|s.no_material),"warnings":self.playback.as_ref().map(|p|&p.warnings),"camera":self.camera,"error":self.error})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn authoring_changes_reset_stale_playback_and_invalid_sources_clear_the_scene() {
        let mut d = gemcraft::optimizer::demo().working_copy();
        let mut view = CuttingAssistant::default();
        view.open_from(&d);
        view.act(Action::NextFacet);
        view.open = false;
        view.open_from(&d);
        assert_eq!(view.diagnostics()["count"], 1);
        let mut order = d.instruction_order.clone();
        order.swap(0, 1);
        d.reorder_instructions(order).unwrap();
        view.reconcile(&d);
        assert_eq!(view.diagnostics()["count"], 0);
        let mut a = d.authoring();
        a.tiers[0].spec.offset = -100.;
        let invalid = Document::from_authoring(a).unwrap();
        view.reconcile(&invalid);
        assert!(view.scene.is_none() && view.playback.is_none() && view.error.is_some());
        view.reconcile(&d);
        assert_eq!(view.diagnostics()["count"], 0);
        assert!(view.error.is_none());
    }
}
