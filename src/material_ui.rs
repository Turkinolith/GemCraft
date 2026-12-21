use crate::controls::RaisedUi;
use eframe::egui::{self, Rect};
use gemcraft::{material::GemMaterial, optics::MATERIALS};

#[derive(Default)]
pub struct MaterialBar {
    pub preset_rect: Option<Rect>,
    pub ri_rect: Option<Rect>,
    pub dispersion_rect: Option<Rect>,
    pub color_rect: Option<Rect>,
    pub sg_rect: Option<Rect>,
    pub library_rect: Option<Rect>,
    pub editing: bool,
    sg_text: String,
}
impl MaterialBar {
    /// `design_default` is the material saved in the opened file, offered as
    /// "Use design default" to undo a library Stone type or another choice.
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        material: &mut GemMaterial,
        design_default: Option<&GemMaterial>,
    ) -> bool {
        let before = material.clone();
        let mut library = false;
        let mut editing = false;
        ui.horizontal(|ui| {
            ui.strong("Material");
            let selected = ui
                .allocate_ui(egui::vec2(210., ui.spacing().interact_size.y), |ui| {
                    egui::ComboBox::from_id_salt("shared_material")
                        .width(210.)
                        .truncate()
                        .height(330.)
                        .selected_text(&material.name)
                        .show_ui(ui, |ui| {
                            if let Some(default) = design_default {
                                if ui
                                    .selectable_label(
                                        material == default,
                                        format!("Use design default ({})", default.name),
                                    )
                                    .clicked()
                                {
                                    *material = default.clone();
                                }
                                ui.separator();
                            }
                            if ui
                                .selectable_label(material.name == "Custom", "Custom")
                                .clicked()
                            {
                                material.name = "Custom".into();
                                material.custom_sg = true;
                            }
                            for (i, p) in MATERIALS.iter().enumerate() {
                                if ui
                                    .selectable_label(material.name == p.name, p.name)
                                    .clicked()
                                {
                                    *material = GemMaterial::preset(i, material.color)
                                        .expect("Listed preset");
                                }
                            }
                        })
                })
                .inner;
            selected.response.clone().on_hover_text(&material.name);
            self.preset_rect = Some(selected.response.rect);
            ui.label("Refractive index").on_hover_text(crate::terms::RI);
            let r = ui.add(
                egui::DragValue::new(&mut material.ior)
                    .speed(0.001)
                    .range(1.0..=3.)
                    .fixed_decimals(3),
            ).on_hover_text(crate::terms::RI);
            self.ri_rect = Some(r.rect);
            editing |= r.has_focus() || r.dragged();
            ui.label("Dispersion").on_hover_text(crate::terms::DISPERSION);
            material.dispersion_bg = material
                .dispersion_bg
                .min(gemcraft::dispersion::maximum(material.ior));
            let r = ui.add(
                egui::DragValue::new(&mut material.dispersion_bg)
                    .speed(0.0001)
                    .range(0.0..=gemcraft::dispersion::maximum(material.ior))
                    .fixed_decimals(4),
            ).on_hover_text(crate::terms::DISPERSION);
            self.dispersion_rect = Some(r.rect);
            editing |= r.has_focus() || r.dragged();
            ui.label("Color");
            let r = ui.color_edit_button_srgb(&mut material.color);
            self.color_rect = Some(r.rect);
            ui.label("Specific gravity").on_hover_text(crate::terms::SG);
            let mut custom = material.custom_sg;
            if ui.checkbox(&mut custom, "Override").on_hover_text("Use a custom specific gravity instead of the catalog value.").changed() {
                material.custom_sg = custom;
                if !custom {
                    material.specific_gravity =
                        gemcraft::material::density(&material.name).map(|v| v.0);
                }
                self.sg_text = material
                    .specific_gravity
                    .map(|v| format!("{v:.3}"))
                    .unwrap_or_default();
            }
            if material.custom_sg {
                if !self.editing {
                    self.sg_text = material
                        .specific_gravity
                        .map(|v| format!("{v:.3}"))
                        .unwrap_or_default();
                }
                let r = ui.add(
                    egui::TextEdit::singleline(&mut self.sg_text)
                        .char_limit(24)
                        .id_salt("shared_sg")
                        .desired_width(54.)
                        .hint_text("Enter value"),
                ).on_hover_text(crate::terms::SG);
                self.sg_rect = Some(r.rect);
                editing |= r.has_focus();
                if r.changed() {
                    material.specific_gravity = self
                        .sg_text
                        .parse::<f64>()
                        .ok()
                        .filter(|v| v.is_finite() && (0.5..=25.).contains(v));
                }
            } else {
                let r = ui
                    .label(
                        material
                            .specific_gravity
                            .map(|v| format!("{v:.3}"))
                            .unwrap_or_else(|| "—".into()),
                    )
                    .on_hover_text(format!("{}\n\n{}",crate::terms::SG, material.density_source().unwrap_or("No sourced density; enter a custom specific gravity for weight estimates.")));
                self.sg_rect = Some(r.rect);
            }
            let r = ui.raised_button("Library…");
            self.library_rect = Some(r.rect);
            library = r.clicked();
        });
        if material != &before && ui.input(|i| i.pointer.any_down()) {
            editing = true;
        }
        self.editing = editing;
        library
    }
}
