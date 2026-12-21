//! The "Phone / tablet" window: share the Cutting Assistant with a phone or
//! tablet beside the faceting machine over the local network.
use crate::{bench_server::BenchServer, controls::RaisedUi, qr::QrCode, viewport};
use eframe::egui::{self, Color32, RichText};

pub struct Companion {
    pub open: bool,
    server: Option<BenchServer>,
    qr: Option<QrCode>,
    error: Option<String>,
    /// Listen on the network (the app) or only on this PC (tests).
    everywhere: bool,
}
impl Default for Companion {
    fn default() -> Self {
        Self {
            open: false,
            server: None,
            qr: None,
            error: None,
            everywhere: !cfg!(test),
        }
    }
}
impl Companion {
    pub fn server(&self) -> Option<&BenchServer> {
        self.server.as_ref()
    }
    pub fn devices(&self) -> usize {
        self.server.as_ref().map_or(0, BenchServer::devices)
    }
    pub fn start(&mut self, ctx: &egui::Context, key: &mut String) {
        if key.len() != 20 {
            *key = crate::bench_server::new_key();
        }
        self.server = None;
        match BenchServer::start(key.clone(), self.everywhere, Some(ctx.clone())) {
            Ok(server) => {
                self.qr = QrCode::encode(&server.link).ok();
                self.server = Some(server);
                self.error = None;
            }
            Err(e) => self.error = Some(format!("Could not start sharing: {e}")),
        }
    }
    pub fn stop(&mut self) {
        self.server = None;
        self.qr = None;
    }
    /// Returns true when the pairing key changed and should be saved.
    pub fn window(&mut self, ctx: &egui::Context, key: &mut String) -> bool {
        if !self.open {
            return false;
        }
        let mut open = true;
        let mut changed = false;
        egui::Window::new("Phone / tablet")
            .id(egui::Id::new("bench_companion"))
            .open(&mut open)
            .default_width(400.)
            .default_pos([ctx.content_rect().right() - 440., 90.])
            .resizable(false)
            .show(ctx, |ui| {
                ui.label("Follow the Cutting Assistant on a phone or tablet beside your faceting machine. It shows each facet's callout, angle and index, and the stone with numbered facets.");
                ui.add_space(4.);
                if let Some(e) = &self.error {
                    ui.colored_label(viewport::amber(), e);
                }
                let Some(server) = &self.server else {
                    ui.small("The phone or tablet must be on the same Wi-Fi network as this PC. The first time, Windows may ask whether GemCraft can use the network: allow it on private networks.");
                    ui.add_space(4.);
                    if ui.raised_button("Start sharing").on_hover_text("Start a small web page on this PC for devices on your network. Only devices that scan the pairing code can see the design.").clicked() {
                        let before = key.clone();
                        self.start(ctx, key);
                        changed = *key != before;
                    }
                    return;
                };
                ui.horizontal_top(|ui| {
                    if let Some(qr) = &self.qr {
                        paint_qr(ui, qr, 196.);
                    }
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Scan with the device's camera").strong());
                        ui.small("Or type this address into its browser:");
                        let link = server.link.clone();
                        ui.add(egui::Label::new(RichText::new(&link).monospace().size(11.)).wrap());
                        if ui.raised_small_button("Copy link").clicked() {
                            ui.ctx().copy_text(link);
                        }
                        ui.add_space(6.);
                        let devices = server.devices();
                        ui.label(match devices {
                            0 => "No device connected yet".to_string(),
                            1 => "1 device connected".to_string(),
                            n => format!("{n} devices connected"),
                        });
                    });
                });
                ui.add_space(4.);
                ui.small("The page can step through the Cutting Assistant, in step with this window. It cannot change the design. It keeps the plan, so it carries on if the Wi-Fi drops.");
                ui.horizontal(|ui| {
                    if ui.raised_button("Stop sharing").clicked() {
                        self.stop();
                    } else if ui
                        .raised_button("New pairing code")
                        .on_hover_text("Disconnect every paired device. Each must scan the new code.")
                        .clicked()
                    {
                        *key = crate::bench_server::new_key();
                        changed = true;
                        self.start(ctx, key);
                    }
                });
                ctx.request_repaint_after(std::time::Duration::from_secs(1));
            });
        self.open = open;
        changed
    }
}

/// Draw a QR code with its quiet zone on white.
fn paint_qr(ui: &mut egui::Ui, qr: &QrCode, side: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4., Color32::WHITE);
    let modules = qr.size + 8;
    let cell = side / modules as f32;
    for y in 0..qr.size {
        for x in 0..qr.size {
            if qr.get(x, y) {
                let min = rect.min + egui::vec2((x + 4) as f32 * cell, (y + 4) as f32 * cell);
                painter.rect_filled(
                    egui::Rect::from_min_size(min, egui::vec2(cell + 0.3, cell + 0.3)),
                    0.,
                    Color32::BLACK,
                );
            }
        }
    }
}
