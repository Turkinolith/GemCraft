//! Exercise the immediate-viewport callback with independent input/size offscreen.
//! This substitutes only the OS window host; production UI and viewport code run.
use eframe::egui;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

pub struct Host {
    pub size: Rc<Cell<egui::Vec2>>,
    pub events: Rc<RefCell<Vec<egui::Event>>>,
    pub close: Rc<Cell<bool>>,
    pub output: Rc<RefCell<Option<egui::FullOutput>>>,
    pub builder: Rc<RefCell<Option<egui::ViewportBuilder>>>,
}
impl Drop for Host {
    fn drop(&mut self) {
        if let Some(output) = self.output.borrow_mut().as_mut() {
            output.textures_delta.clear();
        }
    }
}
impl Host {
    pub fn install(ctx: &egui::Context, size: egui::Vec2) -> Self {
        let host = Self {
            size: Rc::new(Cell::new(size)),
            events: Default::default(),
            close: Default::default(),
            output: Default::default(),
            builder: Default::default(),
        };
        let size = host.size.clone();
        let events = host.events.clone();
        let close = host.close.clone();
        let output = host.output.clone();
        let builder = host.builder.clone();
        ctx.set_embed_viewports(false);
        egui::Context::set_immediate_viewport_renderer(move |ctx, mut viewport| {
            assert_eq!(viewport.ids.parent, egui::ViewportId::ROOT);
            assert_eq!(
                viewport.ids.this,
                crate::auto_optimizer_ui::AutoOptimizer::viewport_id()
            );
            *builder.borrow_mut() = Some(viewport.builder.clone());
            let child = egui::ViewportInfo {
                parent: Some(viewport.ids.parent),
                inner_rect: Some(egui::Rect::from_min_size(
                    egui::pos2(1600., 80.),
                    size.get(),
                )),
                events: if close.replace(false) {
                    vec![egui::ViewportEvent::Close]
                } else {
                    vec![]
                },
                ..Default::default()
            };
            let raw = egui::RawInput {
                viewport_id: viewport.ids.this,
                viewports: [
                    (viewport.ids.parent, egui::ViewportInfo::default()),
                    (viewport.ids.this, child),
                ]
                .into_iter()
                .collect(),
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size.get())),
                events: std::mem::take(&mut *events.borrow_mut()),
                time: Some(ctx.input(|i| i.time)),
                ..Default::default()
            };
            let rendered = ctx.run_ui(raw, |ui| (viewport.viewport_ui_cb)(ui));
            let mut slot = output.borrow_mut();
            if let Some(old) = slot.as_mut() {
                old.textures_delta.clear();
            }
            *slot = Some(rendered);
        });
        host
    }
}
