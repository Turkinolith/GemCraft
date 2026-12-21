use crate::controls::RaisedUi;
use eframe::egui::{self, Color32, Rect};
use gemcraft::{
    parametric::Document,
    persistence,
    size_yield::{Calculator, Measurements, Quantity, sg_presets},
};
use std::collections::BTreeMap;

pub struct SizeYieldView {
    pub open: bool,
    calculator: Option<Calculator>,
    source: Vec<u8>,
    sg: f64,
    shared: Option<gemcraft::material::GemMaterial>,
    girdle_percent: bool,
    error: Option<String>,
    message: String,
    pub fields: BTreeMap<&'static str, Rect>,
}

impl Default for SizeYieldView {
    fn default() -> Self {
        Self {
            open: false,
            calculator: None,
            source: vec![],
            sg: 2.65,
            shared: None,
            girdle_percent: true,
            error: None,
            message: String::new(),
            fields: BTreeMap::new(),
        }
    }
}
impl SizeYieldView {
    pub fn sync_material(&mut self, m: &gemcraft::material::GemMaterial) {
        self.shared = Some(m.clone());
        if let Some(sg) = m.specific_gravity
            && (sg - self.sg).abs() > 1e-10
        {
            self.sg = sg;
            if let Some(c) = &mut self.calculator {
                let _ = c.set_sg(sg);
            }
        }
    }
    pub fn open_from(&mut self, doc: &Document) {
        self.open = true;
        self.reconcile(doc);
    }
    fn reconcile(&mut self, doc: &Document) {
        let mut geometry = doc.working_copy();
        geometry.metadata.material = Default::default();
        let source = persistence::encode(&geometry).unwrap_or_default();
        if self.source == source {
            return;
        }
        self.source = source;
        self.error = None;
        self.message =
            "Design measurements refreshed. Calculator size is reset; specific gravity is retained.".into();
        match Measurements::from_document(doc) {
            Ok(m) => {
                let mut c = Calculator::new(m);
                if let Err(e) = c.set_sg(self.sg) {
                    self.error = Some(e);
                    self.sg = 2.65;
                }
                self.calculator = Some(c);
            }
            Err(e) => {
                self.calculator = None;
                self.error = Some(e);
            }
        }
    }
    fn edit(&mut self, q: Quantity, value: f64) {
        if let Some(c) = &mut self.calculator {
            match c.set(q, value) {
                Ok(()) => self.message = "Estimate updated. Design geometry is unchanged.".into(),
                Err(e) => self.message = e,
            }
        }
    }
    fn set_sg(&mut self, value: f64) {
        if let Some(c) = &mut self.calculator {
            match c.set_sg(value) {
                Ok(()) => {
                    self.sg = value;
                    self.message =
                        "Specific gravity updated; dimensions unchanged. Refractive index is unchanged."
                            .into();
                }
                Err(e) => self.message = e,
            }
        }
    }
    pub fn window(&mut self, ctx: &egui::Context, doc: &Document) {
        if !self.open {
            return;
        }
        self.reconcile(doc);
        self.fields.clear();
        let mut open = true;
        let mut close = false;
        egui::Window::new("Size / Yield Calculator")
            .id(egui::Id::new("size_yield"))
            .open(&mut open).default_size([590.,605.]).min_width(510.)
            .max_height((ctx.content_rect().height()-45.).max(300.))
            .show(ctx,|ui|{
                ui.spacing_mut().item_spacing.y = 5.;
                ui.spacing_mut().button_padding.y = 4.;
                egui::ScrollArea::vertical().max_height((ui.available_height()-70.).max(200.)).show(ui,|ui|{
                    ui.label("Fixed-shape estimates only. This calculator does not resize the design.");
                    ui.small("Width = X span · Length = Y span · Height = Z span (design axes).");
                    if let Some(e)=&self.error{ui.colored_label(Color32::from_rgb(245,184,99),e);}
                    if let Some(calc)=&self.calculator{
                        let source=calc.source.clone();let r=source.ratios();
                        egui::Grid::new("size_ratios").num_columns(4).spacing([18.,5.]).show(ui,|ui|{
                            for row in [("L/W",Some(r.length_width)),("P/W",r.pavilion_width),("C/W",r.crown_width),("P/C",r.pavilion_crown),("T/W",r.table_length),("U/W",r.table_width),("Volume / W³",Some(r.volume_width_cubed)),("H/W",Some(r.height_width))].as_chunks::<2>().0 {
                                for (label,value) in row { ui.label(*label).on_hover_text(crate::terms::RATIOS);ui.monospace(value.map_or_else(||"Unavailable".into(),|v|format!("{v:.3}"))); }
                                ui.end_row();
                            }
                        });
                    }
                    if self.calculator.is_some(){self.quantities(ui);}
                    ui.separator();ui.small(&self.message);
                });
                    ui.horizontal(|ui|{
                        if ui.add_enabled(self.calculator.is_some(),crate::controls::RaisedButton::new("Use design size")).clicked(){self.calculator.as_mut().unwrap().reset_size();self.message="Estimates restored to design size; specific gravity retained.".into();}
                        if ui.raised_button("Close").clicked(){close=true;}
                    });
                    ui.small("Estimates do not resize the design. Specific gravity comes from the shared material; no packing, inclusions or real cutting losses are predicted.");
            });
        self.open = open && !close;
    }
    fn quantities(&mut self, ui: &mut egui::Ui) {
        let source = self.calculator.as_ref().unwrap().source.clone();
        // Each edit changes one shared scale; fetch fresh values for following rows.
        egui::Grid::new("size_quantities").num_columns(2).spacing([12.,8.]).show(ui,|ui|{
            for (label,q) in [("Length",Quantity::Length),("Width",Quantity::Width),("Crown",Quantity::Crown),("Pavilion",Quantity::Pavilion),("Girdle",Quantity::Girdle),("Height",Quantity::Height)]{
                let v=self.calculator.as_ref().unwrap().values();
                let value=match q{Quantity::Length=>Some(v.length),Quantity::Width=>Some(v.width),Quantity::Height=>Some(v.height),Quantity::Crown=>v.components.map(|c|c.crown),Quantity::Pavilion=>v.components.map(|c|c.pavilion),Quantity::Girdle=>v.components.map(|c|c.girdle),Quantity::Weight=>unreachable!()};
                let parts:&[crate::terms::Part]=match q{Quantity::Crown=>&[crate::terms::Part::Crown],Quantity::Pavilion=>&[crate::terms::Part::Pavilion],Quantity::Girdle=>&[crate::terms::Part::Girdle],_=>&[]};
                crate::terms::PartHover::part_hover(ui.label(label),match q{Quantity::Length=>"Length: the stone's longest dimension across the girdle outline.",Quantity::Width=>"Width: the stone's dimension across the girdle outline at right angles to its length.",Quantity::Crown=>crate::terms::CROWN,Quantity::Pavilion=>crate::terms::PAVILION,Quantity::Girdle=>crate::terms::GIRDLE,Quantity::Height=>"Height: total depth of the stone from table to culet.",Quantity::Weight=>crate::terms::CARAT},parts);
                ui.push_id(label,|ui|{ui.horizontal(|ui|{
                    if q==Quantity::Girdle{
                        egui::ComboBox::from_id_salt("girdle_unit").selected_text(if self.girdle_percent{"%W"}else{"mm"}).show_ui(ui,|ui|{ui.selectable_value(&mut self.girdle_percent,false,"mm");ui.selectable_value(&mut self.girdle_percent,true,"%W");}).response.on_hover_text("%W means percentage of gemstone width; mm means millimeters.");
                    }
                    if let Some(mut number)=value{
                        if q==Quantity::Girdle&&self.girdle_percent{
                            number=number/v.width*100.;
                            ui.label(format!("{number:.3}% W")).on_hover_text("%W means percentage of gemstone width. This proportion stays fixed while resizing. Choose mm to use girdle height as a size driver; edit the design to change proportions.");
                        }else{
                            let response=ui.add_enabled(number>1e-10,egui::DragValue::new(&mut number).speed(0.01).max_decimals(6).suffix(" mm"));self.fields.insert(label,response.rect);
                            if response.changed(){self.edit(q,number);}
                        }
                    }else{ui.label("Unavailable");}
                });});ui.end_row();
            }
            if let Some(m)=&self.shared {
                ui.label("Specific gravity").on_hover_text(crate::terms::SG);
                ui.label(format!("{} · {}",m.name,m.specific_gravity.map(|v|format!("{v:.3}")).unwrap_or_else(||"Unavailable — enter a custom specific gravity in the Material strip".into()))).on_hover_text("Shared with the main Material strip; geometry and estimate dimensions stay unchanged when specific gravity changes.");ui.end_row();
            }else{
            ui.label("Specific gravity").on_hover_text(crate::terms::SG);
            ui.horizontal(|ui|{
                let presets:Vec<_>=sg_presets().collect();let mut preset=None;let name=presets.iter().find(|p|(p.sg-self.sg).abs()<1e-8).map_or("Custom SG",|p|p.name);
                egui::ComboBox::from_id_salt("sg_material").selected_text(name).show_ui(ui,|ui|{for (i,p) in presets.iter().enumerate(){if ui.selectable_label(name==p.name,p.name).clicked(){preset=Some(i);}}});
                if let Some(i)=preset{self.set_sg(presets[i].sg);}
                let mut sg=self.sg;let response=ui.add(egui::DragValue::new(&mut sg).speed(0.01).max_decimals(6));self.fields.insert("SG",response.rect);if response.changed(){self.set_sg(sg);}
            });ui.end_row();
            }
            ui.label("Weight").on_hover_text(crate::terms::CARAT);
            if self.shared.as_ref().is_some_and(|m|m.specific_gravity.is_none()) {ui.label("Unavailable — specific gravity required");ui.end_row();} else {
            let mut weight=self.calculator.as_ref().unwrap().values().weight_ct;
            let response=ui.add(egui::DragValue::new(&mut weight).speed(0.01).max_decimals(6).suffix(" ct")).on_hover_text(crate::terms::CARAT);self.fields.insert("Weight",response.rect);if response.changed(){self.edit(Quantity::Weight,weight);}ui.end_row();
            }
        });
        let v = self.calculator.as_ref().unwrap().values();
        ui.label(format!(
            "Volume: {:.3} mm³ · Bounding-box fill: {:.2}%",
            v.volume,
            100. * source.volume / (source.length * source.width * source.height)
        ));
        ui.small(format!(
            "Current design retains {:.2}% of its specified rough volume.",
            source.rough_retained * 100.
        ));
        if let Some(note) = source.component_note {
            ui.colored_label(Color32::from_rgb(245, 184, 99), note);
        }
        crate::terms::PartHover::part_hover(
            ui.small("T and U measure the upper table along the design's length and width axes."),
            crate::terms::TABLE,
            &[crate::terms::Part::Table],
        );
        ui.small("Calculator workflow: Caedmon Irias · facetlab.xyz");
    }
    pub fn diagnostics(&self) -> serde_json::Value {
        let mut report = serde_json::json!({"open":self.open,"values":self.calculator.as_ref().map(|c|c.values()),"ratios":self.calculator.as_ref().map(|c|c.source.ratios()),"measurements":self.calculator.as_ref().map(|c|&c.source),"girdle_unit":if self.girdle_percent{"%W"}else{"mm"},"error":self.error,"message":self.message});
        if self
            .shared
            .as_ref()
            .is_some_and(|m| m.specific_gravity.is_none())
            && report["values"].is_object()
        {
            report["values"]["sg"] = serde_json::Value::Null;
            report["values"]["weight_ct"] = serde_json::Value::Null;
        }
        report["shared_material"] = serde_json::to_value(&self.shared).unwrap_or_default();
        report
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_density_preserves_estimate_size_and_unknown_density_masks_weight() {
        let doc = gemcraft::optimizer::demo();
        let mut view = SizeYieldView::default();
        let mut m = gemcraft::material::GemMaterial::default();
        view.sync_material(&m);
        view.open_from(&doc);
        view.edit(Quantity::Width, 16.);
        let weight = view.diagnostics()["values"]["weight_ct"].as_f64().unwrap();
        m.specific_gravity = Some(2.);
        m.custom_sg = true;
        view.sync_material(&m);
        assert_eq!(view.diagnostics()["values"]["width"], 16.);
        assert!(
            (view.diagnostics()["values"]["weight_ct"].as_f64().unwrap() - weight / 2.).abs()
                < 1e-10
        );
        m.specific_gravity = None;
        view.sync_material(&m);
        assert!(view.diagnostics()["values"]["weight_ct"].is_null());
        assert!(view.diagnostics()["values"]["sg"].is_null());
        m.specific_gravity = Some(3.52);
        view.sync_material(&m);
        assert_eq!(view.diagnostics()["values"]["width"], 16.);
        assert_eq!(view.diagnostics()["values"]["sg"], 3.52);
    }
    #[test]
    fn source_changes_reset_size_preserve_sg_and_invalid_designs_clear_results() {
        let mut doc = gemcraft::optimizer::demo().working_copy();
        let mut view = SizeYieldView::default();
        view.open_from(&doc);
        view.set_sg(3.52);
        view.edit(Quantity::Width, 16.);
        assert_eq!(view.diagnostics()["values"]["width"], 16.);
        view.open = false;
        view.open_from(&doc);
        assert_eq!(
            view.diagnostics()["values"]["width"],
            16.,
            "Reopening the same design retains session estimates"
        );
        doc = gemcraft::operations::transform(&doc, gemcraft::operations::Transform::Uniform(1.5))
            .unwrap()
            .document;
        view.reconcile(&doc);
        assert!((view.diagnostics()["values"]["width"].as_f64().unwrap() - 12.).abs() < 1e-10);
        assert_eq!(view.sg, 3.52);
        let mut a = doc.authoring();
        a.tiers[1].spec.offset = -100.;
        let invalid = Document::from_authoring(a).unwrap();
        view.reconcile(&invalid);
        assert!(view.calculator.is_none() && view.error.is_some());
        view.reconcile(&doc);
        assert!((view.diagnostics()["values"]["width"].as_f64().unwrap() - 12.).abs() < 1e-10);
        assert_eq!(view.sg, 3.52);
        let before = view.diagnostics()["values"].clone();
        view.set_sg(-1.);
        view.edit(Quantity::Width, f64::NAN);
        assert_eq!(view.diagnostics()["values"], before);
    }
}
