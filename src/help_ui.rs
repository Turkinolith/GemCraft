use eframe::egui;
const PAGES: [(&str, &str); 13] = [
    ("Getting started", include_str!("../docs/OFFLINE_HELP.md")),
    (
        "Phone or tablet at the machine",
        include_str!("../docs/BENCH_COMPANION.md"),
    ),
    ("Terms and units", include_str!("../docs/UI_TERMS.md")),
    (
        "Shared gemstone material",
        include_str!("../docs/SHARED_MATERIAL.md"),
    ),
    ("Optimize for", include_str!("../docs/AUTO_OPTIMIZER.md")),
    (
        "Dispersion and fire",
        include_str!("../docs/DISPERSION_RENDERING.md"),
    ),
    (
        "Images and animation",
        include_str!("../docs/M4_OUTPUTS.md"),
    ),
    ("DataVue collections", include_str!("../docs/M4_DATAVUE.md")),
    (
        "Materials and lighting",
        include_str!("../docs/M4_ASSETS.md"),
    ),
    (
        "Printing and sizing",
        include_str!("../docs/M4_PDF_PRINTING.md"),
    ),
    ("Exports", include_str!("../docs/M4_EXPORTS.md")),
    (
        "Parametric editing",
        include_str!("../docs/M2_PARAMETRIC_DESIGN.md"),
    ),
    (
        "Tool dispositions",
        include_str!("../docs/M4_HIDDEN_TOOLS.md"),
    ),
];
#[derive(Default)]
pub struct Help {
    page: usize,
    search: String,
}
impl Help {
    pub fn window(&mut self, ctx: &egui::Context, open: &mut bool, gpu: &str) {
        egui::Window::new("GemCraft · Offline help")
            .open(open)
            .default_width(690.)
            .max_height(ctx.content_rect().height() - 35.)
            .show(ctx, |ui| {
                ui.small(format!(
                    "GemCraft {} · Offline Rust faceting workspace\n{gpu}",
                    crate::app::BUILD
                ));
                egui::ComboBox::from_id_salt("help_topic")
                    .selected_text(PAGES[self.page].0)
                    .show_ui(ui, |ui| {
                        for (i, (title, _)) in PAGES.iter().enumerate() {
                            ui.selectable_value(&mut self.page, i, *title);
                        }
                    });
                ui.horizontal(|ui| {
                    ui.label("Find in all topics");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.search)
                            .char_limit(128)
                            .desired_width(370.),
                    );
                });
                ui.separator();
                egui::ScrollArea::vertical()
                    .id_salt("offline_help_text")
                    .max_height((ctx.content_rect().height() - 155.).max(150.))
                    .show(ui, |ui| {
                        let query = self.search.to_lowercase();
                        for (i, (title, body)) in PAGES.iter().enumerate() {
                            if !query.is_empty() || i == self.page {
                                let mut title_shown = false;
                                for block in body.split("\n\n") {
                                    if !query.is_empty() && !block.to_lowercase().contains(&query) {
                                        continue;
                                    }
                                    if !title_shown {
                                        ui.heading(*title);
                                        title_shown = true;
                                    }
                                    if let Some(h) = block.strip_prefix("# ") {
                                        ui.strong(h);
                                    } else {
                                        ui.label(block);
                                    }
                                    ui.add_space(5.);
                                }
                            }
                        }
                    });
            });
    }
}
