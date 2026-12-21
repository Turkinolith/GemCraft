//! README screenshots, rendered offscreen with the production UI:
//!     GEMCRAFT_DATA_DIR=<scratch> cargo test --bin gemcraft readme_screenshots -- --ignored
//! Writes docs/images/*.png (or GEMCRAFT_SHOTS_DIR). Every shot opens
//! Examples/Round Brilliant Highlite.gemcraft and drives the real menus.
use super::*;
use eframe::{egui_wgpu, wgpu};
use gemcraft::tilt_gpu::block_on;
use std::{path::PathBuf, sync::Arc, time::Duration};

const SIZE: Vec2 = Vec2::new(1280., 760.);
const PPP: f32 = 1.5;
const DESIGN: &str = "assets/examples/Round Brilliant Highlite.gemcraft";

struct Gpu {
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
    name: String,
}

struct Shooter<'a> {
    gpu: &'a Gpu,
    ctx: egui::Context,
    app: GemCraft,
    state: egui_wgpu::RenderState,
    renderer: Arc<egui::mutex::RwLock<egui_wgpu::Renderer>>,
    target: wgpu::Texture,
    view: wgpu::TextureView,
    texts: Vec<(String, egui::Rect)>,
    time: f64,
    out: PathBuf,
}

impl<'a> Shooter<'a> {
    fn new(gpu: &'a Gpu, out: &std::path::Path) -> Self {
        let renderer = Arc::new(egui::mutex::RwLock::new(egui_wgpu::Renderer::new(
            &gpu.device,
            wgpu::TextureFormat::Rgba8Unorm,
            Default::default(),
        )));
        let state = egui_wgpu::RenderState {
            adapter: gpu.adapter.clone(),
            available_adapters: vec![gpu.adapter.clone()],
            instance: gpu.instance.clone(),
            device: gpu.device.clone(),
            queue: gpu.queue.clone(),
            target_format: wgpu::TextureFormat::Rgba8Unorm,
            renderer: renderer.clone(),
            surface_config: egui_wgpu::SurfaceConfig::LOW_LATENCY,
        };
        let ctx = egui::Context::default();
        configure_ui(&ctx);
        ctx.set_pixels_per_point(PPP);
        let mut app = GemCraft::initial_state(None, None, gpu.name.clone(), false);
        app.optics.gpu = Some(gemcraft::optical_gpu::GpuPreview::new(state.clone()));
        app.open_native_path(std::path::absolute(DESIGN).unwrap());
        assert!(app.doc.is_valid(), "{}", app.status);
        app.status = "Opened Round Brilliant Highlite.gemcraft.".into();
        app.sync_material();
        let [w, h] = Self::pixels();
        let target = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("README screenshot"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = target.create_view(&Default::default());
        Self {
            gpu,
            ctx,
            app,
            state,
            renderer,
            target,
            view,
            texts: vec![],
            time: 0.,
            out: out.to_path_buf(),
        }
    }
    fn pixels() -> [u32; 2] {
        [(SIZE.x * PPP) as u32, (SIZE.y * PPP) as u32]
    }
    fn frame(&mut self, events: Vec<egui::Event>) {
        self.time += 1. / 30.;
        let mut output = self.ctx.run_ui(
            egui::RawInput {
                events,
                time: Some(self.time),
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, SIZE)),
                ..Default::default()
            },
            |ui| self.app.draw(ui),
        );
        self.texts = output
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) => {
                    let r = t.galley.rect.translate(t.pos.to_vec2());
                    s.clip_rect
                        .contains_rect(r)
                        .then(|| (t.galley.text().to_string(), r))
                }
                _ => None,
            })
            .collect();
        let jobs = self.ctx.tessellate(output.shapes, output.pixels_per_point);
        let [w, h] = Self::pixels();
        let screen = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [w, h],
            pixels_per_point: output.pixels_per_point,
        };
        let mut renderer = self.renderer.write();
        for (id, deltas) in &output.textures_delta.set {
            for delta in deltas {
                renderer.update_texture(&self.gpu.device, &self.gpu.queue, *id, delta);
            }
        }
        let mut encoder = self.gpu.device.create_command_encoder(&Default::default());
        let commands = renderer.update_buffers(
            &self.gpu.device,
            &self.gpu.queue,
            &mut encoder,
            &jobs,
            &screen,
        );
        {
            let mut pass = encoder
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: None,
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &self.view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                })
                .forget_lifetime();
            renderer.render(&mut pass, &jobs, &screen);
        }
        self.gpu
            .queue
            .submit(commands.into_iter().chain([encoder.finish()]));
        self.gpu
            .device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(Duration::from_secs(30)),
            })
            .unwrap();
        for id in &output.textures_delta.free {
            renderer.free_texture(id);
        }
        output.textures_delta.clear();
    }
    fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.frame(vec![]);
        }
    }
    /// Frames until the gem render has `samples` samples (or a frame limit).
    fn settle(&mut self, samples: u64) {
        for _ in 0..600 {
            self.frame(vec![]);
            let d = self.app.optics.diagnostics();
            if d["samples"].as_u64().unwrap_or(0) >= samples
                && d["refresh_pending"] != serde_json::Value::Bool(true)
            {
                break;
            }
        }
        self.frames(3);
    }
    fn text(&self, text: &str) -> egui::Rect {
        self.texts
            .iter()
            .rev()
            .find(|(t, _)| t == text)
            .map(|(_, r)| *r)
            .unwrap_or_else(|| panic!("Missing visible text: {text}"))
    }
    fn click_at(&mut self, pos: egui::Pos2) {
        self.frame(vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ]);
        self.frame(vec![egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }]);
        // Park the pointer so nothing stays hovered.
        self.frame(vec![egui::Event::PointerGone]);
    }
    fn click(&mut self, text: &str) {
        let pos = self.text(text).center();
        self.click_at(pos);
    }
    /// Opens a menu and chooses an entry, as a user would.
    fn menu(&mut self, menu: &str, item: &str) {
        self.click(menu);
        self.frame(vec![]);
        self.click(item);
        self.frames(3);
    }
    fn top_window(&self) -> egui::Rect {
        self.ctx
            .memory(|m| {
                m.areas()
                    .top_layer_id(egui::Order::Middle)
                    .and_then(|l| m.area_rect(l.id))
            })
            .expect("an open window")
    }
    /// Saves `rect` (points) as docs/images/<name>.png.
    fn save(&self, name: &str, rect: egui::Rect) {
        let [w, h] = Self::pixels();
        let image =
            gemcraft::media::read_texture(&self.gpu.device, &self.gpu.queue, &self.target, [w, h])
                .unwrap();
        let mut rgba = image::RgbaImage::from_raw(w, h, image.rgba).unwrap();
        for p in rgba.pixels_mut() {
            p.0[3] = 255;
        }
        let r = rect.intersect(egui::Rect::from_min_size(egui::Pos2::ZERO, SIZE));
        let (x, y) = ((r.min.x * PPP) as u32, (r.min.y * PPP) as u32);
        let (cw, ch) = (
            ((r.width() * PPP) as u32).min(w - x),
            ((r.height() * PPP) as u32).min(h - y),
        );
        let crop = image::imageops::crop_imm(&rgba, x, y, cw, ch).to_image();
        let file = std::fs::File::create(self.out.join(format!("{name}.png"))).unwrap();
        let encoder = image::codecs::png::PngEncoder::new_with_quality(
            std::io::BufWriter::new(file),
            image::codecs::png::CompressionType::Best,
            image::codecs::png::FilterType::Adaptive,
        );
        crop.write_with_encoder(encoder).unwrap();
    }
    /// Saves a region given in screenshot pixels.
    fn save_px(&self, name: &str, [x0, y0, x1, y1]: [f32; 4]) {
        self.save(
            name,
            egui::Rect::from_min_max(egui::pos2(x0, y0) / PPP, egui::pos2(x1, y1) / PPP),
        );
    }
    fn save_window(&self, name: &str) {
        self.save(name, self.top_window().expand(4.));
    }
    fn whole(&self, name: &str) {
        self.save(name, egui::Rect::from_min_size(egui::Pos2::ZERO, SIZE));
    }
}

/// A slightly deeper recut of the C4 tier: amber preview facets and the lap.
fn pending_recut(s: &mut Shooter) {
    let tier = &s.app.doc.tiers[9];
    s.app.spec = CutSpec {
        offset: tier.spec.offset - 0.006,
        ..tier.spec
    };
    s.app.sync_fields();
    s.app.refresh_preview();
}

#[test]
#[ignore = "Requires a real adapter; writes the README screenshots"]
fn readme_screenshots() {
    let instance = wgpu::Instance::default();
    let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        force_fallback_adapter: false,
        compatible_surface: None,
        apply_limit_buckets: false,
    }))
    .unwrap();
    let name = adapter.get_info().name;
    let (device, queue) = block_on(adapter.request_device(&Default::default())).unwrap();
    let gpu = Gpu {
        instance,
        adapter,
        device,
        queue,
        name,
    };
    let out =
        PathBuf::from(std::env::var("GEMCRAFT_SHOTS_DIR").unwrap_or_else(|_| "docs/images".into()));
    std::fs::create_dir_all(&out).unwrap();
    let only = std::env::var("GEMCRAFT_SHOTS").ok();
    let wanted = |name: &str| {
        only.as_ref()
            .is_none_or(|o| o.split(',').any(|n| n == name))
    };
    let shot = |name: &str, f: &dyn Fn(&mut Shooter)| {
        if wanted(name) {
            let mut s = Shooter::new(&gpu, &out);
            s.app.optics.quality.target_samples = 64;
            pending_recut(&mut s);
            s.frames(3);
            f(&mut s);
        }
    };

    shot("main-window", &|s| {
        s.settle(64);
        s.whole("main-window");
        s.save_px("gem-render", [1535., 680., 1910., 1085.]);
        s.save_px("first-cuts", [1530., 245., 1910., 680.]);
        s.save_px("controls", [0., 80., 1525., 330.]);
    });
    shot("render-studio", &|s| {
        crate::optical_ui::LightingPreset::Studio.apply(&mut s.app.optics.settings);
        s.app.optics.expanded = true;
        s.settle(64);
        s.save_px("render-studio", [560., 360., 1340., 960.]);
    });
    shot("render-settings", &|s| {
        s.app.optics.settings_open = true;
        s.settle(64);
        s.save_window("render-settings");
    });
    shot("export", &|s| {
        s.menu("File", "Export…");
        s.save_window("export");
    });
    shot("print", &|s| {
        s.menu("File", "Print PDF…");
        s.frames(10);
        s.save_window("print");
    });
    shot("cutting-assistant", &|s| {
        s.menu("Tools", "Cutting Assistant…");
        for _ in 0..73 {
            s.app
                .cutting_assistant
                .act(gemcraft::cutting_assistant::Action::NextFacet);
        }
        s.frames(10);
        s.save_window("cutting-assistant");
    });
    shot("size-yield", &|s| {
        s.menu("Tools", "Size / Yield Calculator…");
        s.save_window("size-yield");
    });
    shot("manual-optimizer", &|s| {
        s.app.optimizer.set_gpu(s.state.clone());
        s.menu("Tools", "Manual Optimizer…");
        s.frames(200);
        // Choose the 100% / 100% square: unchanged crown and pavilion.
        let labels: Vec<_> = s
            .texts
            .iter()
            .filter(|(t, _)| t == "100%")
            .map(|(_, r)| r.center())
            .collect();
        let column = labels.iter().min_by(|a, b| a.y.total_cmp(&b.y)).unwrap();
        let row = labels.iter().min_by(|a, b| a.x.total_cmp(&b.x)).unwrap();
        s.click_at(egui::pos2(column.x, row.y));
        s.frames(120);
        s.save_window("manual-optimizer");
    });
    shot("tilt", &|s| {
        s.app
            .tilt
            .set_gpu(s.gpu.device.clone(), s.gpu.queue.clone());
        s.menu("Tools", "Tilt Performance…");
        s.click("Run analysis");
        s.frames(200);
        s.save_window("tilt");
    });
    shot("light-path", &|s| {
        s.menu("Tools", "Light Path Viewer…");
        s.click("Fire Ray");
        let c = s.app.light_path.canvas.unwrap().center();
        s.click_at(c + egui::vec2(18., -10.));
        s.frames(5);
        s.save_window("light-path");
    });
    shot("cutting-plane", &|s| {
        s.app.camera.yaw += 0.7;
        s.settle(16);
        s.save_px("cutting-plane", [380., 335., 1522., 1090.]);
    });
    shot("themes", &|s| {
        s.menu("File", "Interface theme…");
        s.frames(5);
        s.save_window("themes");
    });
    shot("meetpoints", &|s| {
        s.app.spec = CutSpec {
            side: Side::Crown,
            angle: 40.,
            index: 0,
            symmetry: 8,
            gear: 96,
            offset: 0.9,
        };
        s.app.sync_fields();
        s.app.editing.meets_window = true;
        s.app.editing.pick = Some(editing::Pick::Vertex);
        s.settle(16);
        s.save_px("meetpoints", [380., 245., 1570., 1090.]);
    });
    shot("tier", &|s| {
        s.app.selected = Some(6);
        s.settle(16);
        s.save_px("tier", [0., 245., 835., 1090.]);
    });
    shot("symmetry", &|s| {
        s.click("Check girdle symmetry…");
        s.frames(3);
        s.click("Run check");
        s.frames(60);
        s.save_window("symmetry");
    });
    shot("import", &|s| {
        let asc = std::env::temp_dir().join(format!(
            "gemcraft-readme-{}/Round Brilliant Highlite.asc",
            std::process::id()
        ));
        std::fs::create_dir_all(asc.parent().unwrap()).unwrap();
        let ri = s.app.optics.settings.ior as f64;
        let artifact = gemcraft::exports::encode(&s.app.doc, gemcraft::exports::Format::Asc, ri)
            .expect("ASC export");
        gemcraft::exports::write(&asc, &artifact, true).unwrap();
        s.app.open_native_path(asc.clone());
        s.frames(60);
        s.save_window("import");
        std::fs::remove_dir_all(asc.parent().unwrap()).ok();
    });
    shot("transform", &|s| {
        s.menu("File", "Scale / transform…");
        s.frames(5);
        s.save_window("transform");
    });
    shot("information", &|s| {
        s.menu("File", "Design information…");
        s.frames(5);
        s.save_window("information");
    });
    shot("file-menu", &|s| {
        s.settle(16);
        s.click("File");
        s.frames(2);
        s.save_px("file-menu", [0., 0., 560., 770.]);
    });
    shot("index-guides", &|s| {
        s.click("Crown");
        s.settle(16);
        s.save_px("index-guides", [380., 335., 1522., 1090.]);
    });
}
