//! Production UI rendering to a GPU texture. No window, input injection or desktop capture.
use super::*;
use eframe::{egui_wgpu, wgpu};
use gemcraft::tilt_gpu::block_on;
use std::{
    sync::{Arc, mpsc},
    time::Duration,
};

#[test]
#[ignore = "Requires a real adapter; renders the UI offscreen without taking over the desktop"]
fn production_tools_render_offscreen_at_both_target_sizes() {
    let instance = wgpu::Instance::default();
    let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        force_fallback_adapter: false,
        compatible_surface: None,
        apply_limit_buckets: false,
    }))
    .unwrap();
    let info = adapter.get_info();
    let (device, queue) = block_on(adapter.request_device(&Default::default())).unwrap();
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let verification_dir = std::env::var("GEMCRAFT_VERIFY_DIR")
        .unwrap_or_else(|_| "output/verification/m5.1.0".into());
    let out = std::path::Path::new(&verification_dir);
    std::fs::create_dir_all(out).unwrap();
    let mut cases = vec![];
    let filter = std::env::var("GEMCRAFT_UI_CASES").ok();
    for (tool, [width, height]) in [
        "size-yield",
        "cutting-assistant",
        "bench-companion",
        "export",
        "print-modern",
        "print-classic",
        "optimizer",
        "auto-optimizer",
        "auto-optimizer-review",
        "auto-optimizer-detached",
        "auto-optimizer-light-drag",
        "light-guide-dock",
        "light-guide-expanded",
        "light-guide-small",
        "light-guide-far",
        "light-guide-occluded",
        "optimizer-preparation",
        "auto-optimizer-preparation",
        "image-output",
        "animation-output",
        "assets",
        "datavue",
        "help",
        "sizer",
        "tilt-outputs",
        "render-settings",
        "design-library",
        "material-strip",
        "material-tooltip",
        "material-custom-sg",
        "material-unknown-sg",
        "dispersion-preview",
        "index-dial",
        "index-dial-front",
        "index-dial-crown",
        "index-dial-far",
        "index-dial-wrap",
        "index-dial-dense",
        "live-cut-preview",
        "live-cut-outside",
        "live-cut-expanded",
        "live-cut-edit",
        "live-cut-cycle",
        "girdle-resize",
        "tangent-edit",
        "workspace-dock",
        "meetpoint-alignment",
        "frosted-tier",
        "frosted-facet",
    ]
    .into_iter()
    .filter(|tool| {
        filter
            .as_ref()
            .is_none_or(|f| f.split(',').any(|name| name == *tool))
    })
    .flat_map(|tool| [[1264u32, 680], [5120, 1440]].map(|size| (tool, size)))
    {
        let renderer = Arc::new(egui::mutex::RwLock::new(egui_wgpu::Renderer::new(
            &device,
            wgpu::TextureFormat::Rgba8Unorm,
            Default::default(),
        )));
        let state = egui_wgpu::RenderState {
            adapter: adapter.clone(),
            available_adapters: vec![adapter.clone()],
            instance: instance.clone(),
            device: device.clone(),
            queue: queue.clone(),
            target_format: wgpu::TextureFormat::Rgba8Unorm,
            renderer: renderer.clone(),
            surface_config: egui_wgpu::SurfaceConfig::LOW_LATENCY,
        };
        let ctx = egui::Context::default();
        configure_ui(&ctx);
        let light_drag = tool == "auto-optimizer-light-drag";
        let child_host = (tool == "auto-optimizer-detached" || light_drag).then(|| {
            crate::test_viewport::Host::install(&ctx, egui::vec2(width as f32, height as f32))
        });
        let mut app = GemCraft::initial_state(None, None, "Offscreen GPU test".into(), false);
        app.doc = gemcraft::optimizer::demo().working_copy();
        // Optional interface theme for visual checks, e.g. GEMCRAFT_UI_THEME=aero.
        if let Ok(theme) = std::env::var("GEMCRAFT_UI_THEME") {
            app.workspace.preferences.theme = theme;
        }
        if let Some(v) = std::env::var("GEMCRAFT_RENDER_LIGHT")
            .ok()
            .and_then(|v| v.parse().ok())
        {
            app.optics.settings.light_intensity = v;
        }
        // Optional gem render background for lighting checks, e.g. "84,87,92".
        if let Ok(bg) = std::env::var("GEMCRAFT_RENDER_BG") {
            let v: Vec<u8> = bg
                .split(',')
                .filter_map(|c| c.trim().parse().ok())
                .collect();
            if let [r, g, b] = v[..] {
                app.optics.settings.background_color_srgb = [r, g, b];
            }
        }
        if tool.ends_with("-preparation") {
            let mut authored = app.doc.authoring();
            authored.tiers[2].spec.index = 6;
            for f in &mut authored.tiers[2].facets {
                f.tooth = (f.tooth + 6) % 96;
            }
            app.doc = Document::from_authoring(authored).unwrap().working_copy();
        }
        app.optics.gpu = Some(gemcraft::optical_gpu::GpuPreview::new(state.clone()));
        if tool == "workspace-dock" {
            app.selected = Some(0);
        } else if tool == "meetpoint-alignment" {
            app.spec = CutSpec {
                side: Side::Crown,
                angle: 35.0,
                index: 6,
                symmetry: 8,
                ..Default::default()
            };
            app.sync_fields();
            app.editing.meets_window = true;
            app.editing.pick = Some(editing::Pick::Edge);
        } else if tool.starts_with("frosted-") {
            let tier = &app.doc.tiers[2];
            let (_, _, eye) = app.camera.axes();
            let facet = (tool == "frosted-facet").then(|| {
                let index = tier
                    .planes
                    .iter()
                    .enumerate()
                    .max_by(|(_, a), (_, b)| a.normal.dot(eye).total_cmp(&b.normal.dot(eye)))
                    .unwrap()
                    .0;
                tier.facets[index].id
            });
            app.doc.set_frosting(tier.id, facet, true).unwrap();
            app.selected = Some(2);
            app.optics.expanded = tool == "frosted-tier";
            app.optics.quality.target_samples = 16;
        } else if tool == "girdle-resize" || tool == "tangent-edit" {
            app.open_shape_tool(if tool == "girdle-resize" { 4 } else { 5 });
        } else if tool.starts_with("live-cut") {
            app.doc = crate::index_dial::demo();
            app.spec = CutSpec {
                offset: if matches!(tool, "live-cut-outside" | "live-cut-cycle") {
                    1.7
                } else {
                    0.45
                },
                index: 12,
                ..Default::default()
            };
            app.sync_fields();
            app.refresh_preview();
            app.optics.quality.target_samples = 4;
            app.optics.quality.samples_per_update = 3;
            if tool == "live-cut-expanded" {
                app.optics.expanded = true;
            }
            if tool == "live-cut-edit" {
                app.begin_edit(1);
                app.offset_text = "2.4000".into();
                app.invalidate();
            }
        } else if tool.starts_with("index-dial") {
            app.doc = crate::index_dial::demo();
            if tool == "index-dial-dense" {
                let mut a = app.doc.authoring();
                a.gear = 360;
                app.doc = gemcraft::parametric::Document::from_authoring(a).unwrap();
            }
            app.spec = CutSpec {
                angle: 45.,
                offset: 0.52,
                gear: app.doc.gear,
                index: if tool == "index-dial-wrap" {
                    95
                } else if tool == "index-dial-far" {
                    48
                } else {
                    0
                },
                symmetry: if tool == "index-dial-dense" { 12 } else { 4 },
                ..Default::default()
            };
            if tool == "index-dial-front" {
                app.camera.elevation = 0.;
            } else if tool == "index-dial-crown" {
                app.camera.elevation = std::f64::consts::FRAC_PI_2;
            }
            app.sync_fields();
            app.refresh_preview();
        } else if tool.starts_with("light-guide-") {
            app.optics.expanded = tool != "light-guide-dock";
            if tool == "light-guide-small" || tool == "light-guide-occluded" {
                app.optics.settings.environment = Some(gemcraft::dispersion::inspection_light());
            }
            if tool == "light-guide-far" || tool == "light-guide-small" {
                app.optics.settings.light_azimuth = 30.;
                app.optics.settings.light_elevation = -30.;
            }
            if tool == "light-guide-occluded" {
                let camera: Camera =
                    serde_json::from_value(app.optics.diagnostics()["camera"].clone()).unwrap();
                let direction = -camera.axes().2;
                app.optics.settings.light_azimuth =
                    direction.x.atan2(direction.y).to_degrees() as f32;
                app.optics.settings.light_elevation = direction.z.asin().to_degrees() as f32;
            }
        } else if tool == "dispersion-preview" {
            app.optics.expanded = true;
            app.stone.ior = 2.42;
            app.stone.dispersion_bg = 0.044;
            app.optics.settings.spectral_bands = 12;
            app.optics.settings.background_color_srgb = [64; 3];
            app.optics.settings.environment = Some(gemcraft::dispersion::inspection_light());
            app.optics.settings.light_intensity = 30.;
        } else if tool.starts_with("material-") {
            if tool == "material-custom-sg" {
                app.stone.specific_gravity = Some(3.6);
                app.stone.custom_sg = true;
            }
            if tool == "material-unknown-sg" {
                let i = gemcraft::optics::MATERIALS
                    .iter()
                    .position(|m| m.name == "Rhodolite")
                    .unwrap();
                app.stone = gemcraft::material::GemMaterial::preset(i, [255; 3]).unwrap();
                app.size_yield.open_from(&app.doc);
            }
        } else if tool == "render-settings" {
            app.optics.settings_open = true;
            app.optics.settings.background_color_srgb = [96; 3];
        } else if tool == "tilt-outputs" {
            app.tilt.set_gpu(device.clone(), queue.clone());
            app.tilt.open = true;
            app.tilt
                .begin_embedded(&ctx, &app.doc, &app.optics.settings);
        } else if tool == "image-output" || tool == "animation-output" {
            app.optics.outputs.show_as(if tool == "image-output" {
                crate::outputs_ui::Kind::Image
            } else {
                crate::outputs_ui::Kind::Rotation
            });
        } else if tool == "design-library" {
            // GEMCRAFT_LIBRARY_DIR shows a real library; otherwise a small
            // catalog with long and short titles and several shapes.
            let folder = std::env::var("GEMCRAFT_LIBRARY_DIR")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|_| {
                    let root = std::env::temp_dir()
                        .join(format!("gemcraft-offscreen-library-{}", std::process::id()));
                    std::fs::create_dir_all(&root).unwrap();
                    let shapes = ["Round", "Cushion", "Trillion", "Shield", "Oval", ""];
                    let entries: Vec<_> = (0..60)
                        .map(|i| {
                            serde_json::json!({
                                "id": format!("d{i}"),
                                "title": if i % 7 == 0 {
                                    format!("A very long design title number {i} with extra words")
                                } else {
                                    format!("Design {i}")
                                },
                                "author": "", "author_last": "",
                                "outline": shapes[i % shapes.len()],
                                "ri": [], "length_width": null, "gear": 96, "facets": null,
                                "source_url": "", "source_asset_url": null, "references": [],
                                "design": null, "status": "missing_source", "note": ""
                            })
                        })
                        .collect();
                    std::fs::write(
                        root.join("catalog.json"),
                        serde_json::to_vec(&entries).unwrap(),
                    )
                    .unwrap();
                    root
                });
            app.design_library.open(Some(&folder));
        } else if tool == "assets" {
            app.optics.assets.open = true;
        } else if tool == "datavue" {
            app.datavue.open = true;
        } else if tool == "help" {
            app.help = true;
        } else if tool == "size-yield" {
            app.size_yield.open_from(&app.doc);
        } else if tool == "cutting-assistant" {
            app.cutting_assistant.open_from(&app.doc);
            // Facet 12: a pavilion main cut to the center and a meetpoint.
            for _ in 0..12 {
                app.cutting_assistant
                    .act(gemcraft::cutting_assistant::Action::NextFacet);
            }
        } else if tool == "bench-companion" {
            app.cutting_assistant.open_from(&app.doc);
            app.cutting_assistant.companion.open = true;
            let mut key = "ABCDEFGHJKLMNPQRSTUV".to_string();
            app.cutting_assistant.companion.start(&ctx, &mut key);
        } else if tool == "export" {
            app.exporting
                .open_from(&app.doc, app.optics.settings.ior as f64);
        } else if tool.starts_with("auto-optimizer") {
            app.auto_optimizer.set_gpu(state);
            // Lighting is shared, so the drag case moves the main light.
            if light_drag {
                app.optics.settings.light_azimuth = 90.;
                app.optics.settings.light_elevation = -53.13;
            }
            app.auto_optimizer.open_from(&app.optics.settings);
            if matches!(
                tool,
                "auto-optimizer-review" | "auto-optimizer-detached" | "auto-optimizer-light-drag"
            ) {
                app.auto_optimizer.start(&ctx, &app.doc);
            }
        } else if tool == "optimizer" || tool == "optimizer-preparation" {
            app.optimizer.set_gpu(state);
            app.optimizer.open_from(&app.optics.settings, &app.tilt);
        } else {
            app.printing.abbreviated_annotations = tool == "print-modern";
            app.printing.open_from(
                &app.doc,
                app.optics.settings.ior as f64,
                2,
                if tool == "print-modern" {
                    gemcraft::printing::Layout::Modern
                } else {
                    gemcraft::printing::Layout::Classic
                },
            );
        }
        if tool == "sizer" {
            app.printing.sizer = true;
        }
        app.sync_material();
        app.doc = app.doc.working_copy();
        let before = gemcraft::persistence::encode(&app.doc).unwrap();
        if tool == "optimizer-preparation" {
            app.optimizer.preparation.start(&ctx, &app.doc);
        }
        if tool == "auto-optimizer-preparation" {
            app.auto_optimizer.preparation.start(&ctx, &app.doc);
        }
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let target = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Headless GemCraft UI verification"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = target.create_view(&Default::default());
        let mut live_frames = vec![];
        let mut live_resets = vec![];
        let mut appearance_step = 0;
        let mut grey_pos = egui::Pos2::ZERO;
        for frame in 0..if tool == "live-cut-cycle" {
            24
        } else if tool == "material-tooltip" {
            8
        } else if matches!(
            tool,
            "auto-optimizer-review" | "auto-optimizer-detached" | "auto-optimizer-light-drag"
        ) || tool.ends_with("-preparation")
        {
            600
        } else if tool.starts_with("light-guide-")
            || tool.starts_with("frosted-")
            || tool == "girdle-resize"
            || tool == "tangent-edit"
        {
            16
        } else if tool == "optimizer" || tool == "tilt-outputs" {
            150
        } else {
            5
        } {
            if tool == "live-cut-cycle" {
                match frame {
                    6 => app.offset_text = "2.2500".into(),
                    12 => app.offset_text = "8.5000".into(),
                    18 => {
                        app.offset_text = "8.0000".into();
                        app.angle_text = "35.00".into();
                        app.index_text = "7".into();
                    }
                    _ => {}
                }
            }
            let events = if (tool == "girdle-resize" || tool == "tangent-edit")
                && (5..=7).contains(&frame)
            {
                let p = app.workspace.proportion_fields[0].unwrap().center();
                if frame < 7 {
                    vec![
                        egui::Event::PointerMoved(p),
                        egui::Event::PointerButton {
                            pos: p,
                            button: egui::PointerButton::Primary,
                            pressed: frame == 5,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ]
                } else {
                    vec![
                        egui::Event::Key {
                            key: egui::Key::A,
                            physical_key: None,
                            pressed: true,
                            repeat: false,
                            modifiers: egui::Modifiers {
                                ctrl: true,
                                command: true,
                                ..Default::default()
                            },
                        },
                        egui::Event::Text(
                            if tool == "girdle-resize" {
                                "3.116176877049387"
                            } else {
                                "95.123456789"
                            }
                            .into(),
                        ),
                    ]
                }
            } else if tool.starts_with("index-dial") && frame > 0 {
                let start = app.index_gear.rect.unwrap().center();
                if frame == 1 {
                    vec![
                        egui::Event::PointerMoved(start),
                        egui::Event::PointerButton {
                            pos: start,
                            button: egui::PointerButton::Primary,
                            pressed: true,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ]
                } else {
                    let phase = if tool == "index-dial-wrap" {
                        1.25
                    } else if tool == "index-dial-dense" {
                        45.25
                    } else {
                        12.25
                    };
                    vec![egui::Event::PointerMoved(
                        start - egui::vec2(phase * 12., 0.),
                    )]
                }
            } else if tool == "material-tooltip" && frame == 1 {
                vec![egui::Event::PointerMoved(
                    app.material_bar.dispersion_rect.unwrap().center(),
                )]
            } else {
                vec![]
            };
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events,
                    time: Some(frame as f64 * 0.25),
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        if child_host.is_some() {
                            egui::vec2(1264., 680.)
                        } else {
                            egui::vec2(width as f32, height as f32)
                        },
                    )),
                    ..Default::default()
                },
                |ui| app.draw(ui),
            );
            if let Some(host) = &child_host {
                let mut child = host
                    .output
                    .borrow_mut()
                    .take()
                    .expect("separate optimizer viewport");
                output.shapes = std::mem::take(&mut child.shapes);
                output.pixels_per_point = child.pixels_per_point;
                output
                    .textures_delta
                    .append(std::mem::take(&mut child.textures_delta));
                if light_drag {
                    let d = app.auto_optimizer.diagnostics();
                    if appearance_step == 0 && d["preview"]["samples"].as_u64().unwrap_or(0) >= 16 {
                        if let Some(p) = d["preview"]["light_guide"]["grab_point"].as_array() {
                            grey_pos = egui::pos2(
                                p[0].as_f64().unwrap() as f32,
                                p[1].as_f64().unwrap() as f32,
                            );
                            *host.events.borrow_mut() = vec![
                                egui::Event::PointerMoved(grey_pos),
                                egui::Event::PointerButton {
                                    pos: grey_pos,
                                    button: egui::PointerButton::Primary,
                                    pressed: true,
                                    modifiers: egui::Modifiers::NONE,
                                },
                            ];
                            appearance_step = 1;
                        }
                    } else if appearance_step == 1 {
                        *host.events.borrow_mut() =
                            vec![egui::Event::PointerMoved(grey_pos + egui::vec2(60., 20.))];
                        appearance_step = 2;
                    } else if appearance_step == 2 {
                        *host.events.borrow_mut() = vec![egui::Event::PointerButton {
                            pos: grey_pos + egui::vec2(60., 20.),
                            button: egui::PointerButton::Primary,
                            pressed: false,
                            modifiers: egui::Modifiers::NONE,
                        }];
                        appearance_step = 3;
                    }
                } else if appearance_step == 0 {
                    if let Some(pos) = output.shapes.iter().find_map(|s| match &s.shape {
                        egui::Shape::Text(t) if t.galley.text() == "Spotlights for fire" => {
                            Some(t.galley.rect.translate(t.pos.to_vec2()).center())
                        }
                        _ => None,
                    }) {
                        grey_pos = pos;
                        *host.events.borrow_mut() = vec![
                            egui::Event::PointerMoved(pos),
                            egui::Event::PointerButton {
                                pos,
                                button: egui::PointerButton::Primary,
                                pressed: true,
                                modifiers: egui::Modifiers::NONE,
                            },
                        ];
                        appearance_step = 1;
                    }
                } else if appearance_step == 1 {
                    *host.events.borrow_mut() = vec![egui::Event::PointerButton {
                        pos: grey_pos,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: egui::Modifiers::NONE,
                    }];
                    appearance_step = 2;
                }
            }
            if tool == "material-tooltip" && frame >= 6 {
                assert!(output.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text().contains("B–G dispersion"))));
            }
            let jobs = ctx.tessellate(output.shapes, output.pixels_per_point);
            let screen = egui_wgpu::ScreenDescriptor {
                size_in_pixels: [width, height],
                pixels_per_point: output.pixels_per_point,
            };
            let mut renderer = renderer.write();
            for (id, deltas) in &output.textures_delta.set {
                for delta in deltas {
                    renderer.update_texture(&device, &queue, *id, delta);
                }
            }
            let mut encoder = device.create_command_encoder(&Default::default());
            let commands = renderer.update_buffers(&device, &queue, &mut encoder, &jobs, &screen);
            {
                let mut pass = encoder
                    .begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: None,
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: &view,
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
            queue.submit(commands.into_iter().chain([encoder.finish()]));
            device
                .poll(wgpu::PollType::Wait {
                    submission_index: None,
                    timeout: Some(Duration::from_secs(30)),
                })
                .unwrap();
            if tool == "live-cut-cycle" && [5, 11, 17, 23].contains(&frame) {
                let image =
                    gemcraft::media::read_texture(&device, &queue, &target, [width, height])
                        .unwrap();
                let r = app.optics.dock_rect.unwrap().shrink(4.);
                let (x, y, w, h) = (
                    r.left().ceil() as usize,
                    r.top().ceil() as usize,
                    r.width().floor() as usize,
                    r.height().floor() as usize,
                );
                let bytes = (y..y + h)
                    .flat_map(|row| {
                        image.rgba
                            [(row * width as usize + x) * 4..(row * width as usize + x + w) * 4]
                            .iter()
                            .copied()
                    })
                    .collect::<Vec<_>>();
                let crop = gemcraft::media::Frame {
                    width: w as u32,
                    height: h as u32,
                    rgba: bytes.clone(),
                };
                std::fs::write(
                    out.join(format!("live-cycle-{width}-{frame}.png")),
                    crop.png().unwrap(),
                )
                .unwrap();
                live_frames.push(bytes);
                live_resets.push(app.optics.gpu.as_ref().unwrap().resets);
            }
            if tool == "live-cut-cycle" && frame > 0 {
                assert!(
                    app.optics.gpu.as_ref().unwrap().displayed_samples() > 0,
                    "Last completed optical frame must remain visible"
                );
            }
            for id in &output.textures_delta.free {
                renderer.free_texture(id);
            }
            output.textures_delta.clear();
            if tool == "tilt-outputs" {
                if app.tilt.diagnostics()["complete"] == true && frame > 4 {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            if tool == "optimizer" {
                if app.optimizer.diagnostics()["ready_cells"] == 25
                    && app.optimizer.diagnostics()["running"] == false
                    && frame > 4
                {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            if matches!(
                tool,
                "auto-optimizer-review" | "auto-optimizer-detached" | "auto-optimizer-light-drag"
            ) {
                let ready = child_host.is_none()
                    || (appearance_step == if light_drag { 3 } else { 2 }
                        && app.auto_optimizer.diagnostics()["preview"]["samples"]
                            .as_u64()
                            .unwrap_or(0)
                            >= 16);
                if app.auto_optimizer.diagnostics()["running"] == false && frame > 10 && ready {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            if tool.ends_with("-preparation") {
                let d = if tool == "optimizer-preparation" {
                    app.optimizer.preparation.diagnostics()
                } else {
                    app.auto_optimizer.preparation.diagnostics()
                };
                if d["running"] == false && frame > 8 {
                    break;
                }
                std::thread::sleep(Duration::from_millis(2));
            }
        }
        assert!(
            app.size_yield.open
                || app.cutting_assistant.open
                || app.exporting.open
                || app.printing.open
                || app.optimizer.open
                || app.auto_optimizer.open
                || app.optics.outputs.open
                || app.optics.assets.open
                || app.datavue.open
                || app.help
                || app.tilt.open
                || app.optics.settings_open
                || app.workspace.transforms_open
                || tool == "dispersion-preview"
                || tool == "design-library"
                || tool.starts_with("light-guide-")
                || tool.starts_with("material-")
                || tool.starts_with("index-dial")
                || tool.starts_with("live-cut")
                || tool == "workspace-dock"
                || tool == "meetpoint-alignment"
                || tool.starts_with("frosted-")
        );
        assert_eq!(gemcraft::persistence::encode(&app.doc).unwrap(), before);
        if tool.starts_with("frosted-") {
            let faces = app
                .doc
                .display_solid()
                .faces
                .iter()
                .filter(|f| f.frosted)
                .count();
            assert_eq!(faces, if tool == "frosted-tier" { 8 } else { 1 });
            assert_eq!(app.optics.diagnostics()["scene_kind"], "Committed");
            assert_eq!(app.optics.diagnostics()["samples"], 16);
        }
        if tool == "girdle-resize" || tool == "tangent-edit" {
            assert!(app.transform_scene().is_some());
            assert_eq!(app.optics.diagnostics()["scene_kind"], "Transform");
            let d = &app.workspace.transform.as_ref().unwrap().document;
            if tool == "girdle-resize" {
                assert!(
                    (gemcraft::proportions::girdle_percent(d).unwrap() - 3.116176877049387).abs()
                        < 1e-10
                );
            } else {
                assert!(
                    (d.tiers[1].spec.angle.to_radians().tan()
                        / app.doc.tiers[1].spec.angle.to_radians().tan()
                        - 0.95123456789)
                        .abs()
                        < 1e-10
                );
            }
        }
        if tool == "live-cut-cycle" {
            assert_eq!(live_frames.len(), 4);
            assert_ne!(
                live_frames[0], live_frames[1],
                "Pending cut must change the actual dock pixels"
            );
            assert_eq!(
                live_frames[0], live_frames[2],
                "Moving the plane clear must restore the committed image exactly"
            );
            assert_eq!(
                live_frames[2], live_frames[3],
                "Further noncutting plane changes must not change the optical image"
            );
            assert_eq!(live_resets, vec![1, 2, 3, 3]);
        }
        if tool == "live-cut-preview" || tool == "live-cut-expanded" {
            assert_eq!(app.optics.diagnostics()["scene_kind"], "PendingCut");
            assert_eq!(
                app.optics.diagnostics()["scene_volume"].as_f64().unwrap(),
                app.preview.as_ref().unwrap().solid.volume()
            );
        }
        if tool == "live-cut-outside" {
            assert_eq!(app.optics.diagnostics()["scene_kind"], "Committed");
        }
        if tool == "live-cut-edit" {
            assert_eq!(app.optics.diagnostics()["scene_kind"], "TierEdit");
        }

        if tool.starts_with("index-dial") {
            assert!(app.index_drag_preview().is_some());
        }
        if tool.starts_with("material-") {
            for r in [
                app.material_bar.preset_rect,
                app.material_bar.ri_rect,
                app.material_bar.dispersion_rect,
                app.material_bar.color_rect,
                app.material_bar.sg_rect,
                app.material_bar.library_rect,
            ] {
                assert!(
                    egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width as f32, height as f32)
                    )
                    .contains_rect(r.unwrap())
                );
            }
        }
        if tool == "material-unknown-sg" {
            assert!(app.size_yield.diagnostics()["values"]["weight_ct"].is_null());
        }
        if tool == "optimizer" {
            assert_eq!(app.optimizer.diagnostics()["ready_cells"], 25);
            assert_eq!(app.optimizer.diagnostics()["running"], false);
        }
        if tool.ends_with("-preparation") {
            let (p, r) = if tool == "optimizer-preparation" {
                (
                    &app.optimizer.preparation,
                    app.optimizer.preparation.review_rect,
                )
            } else {
                (
                    &app.auto_optimizer.preparation,
                    app.auto_optimizer.preparation.review_rect,
                )
            };
            assert_eq!(p.diagnostics()["running"], false);
            assert!(!p.diagnostics()["edits"].as_array().unwrap().is_empty());
            assert!(
                egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width as f32, height as f32)
                )
                .contains_rect(r.unwrap())
            );
            assert!(!app.doc.can_undo());
        }
        if matches!(
            tool,
            "auto-optimizer-review" | "auto-optimizer-detached" | "auto-optimizer-light-drag"
        ) {
            assert_eq!(app.auto_optimizer.diagnostics()["running"], false);
            assert_eq!(
                app.auto_optimizer.diagnostics()["suggestion"]["improved"],
                true
            );
            for rect in [
                app.auto_optimizer.apply_rect,
                app.auto_optimizer.manual_rect,
                app.auto_optimizer.reject_rect,
            ] {
                assert!(
                    egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width as f32, height as f32)
                    )
                    .contains_rect(rect.unwrap())
                );
            }
        }
        if child_host.is_some() {
            assert_eq!(app.auto_optimizer.diagnostics()["native_viewport"], true);
            if light_drag {
                assert_ne!(
                    app.auto_optimizer.diagnostics()["preview"]["light_azimuth"],
                    35.
                );
                assert_eq!(
                    app.auto_optimizer.diagnostics()["preview"]["light_guide"]["dragging"],
                    false
                );
                assert_eq!(
                    app.auto_optimizer.diagnostics()["preview"]["camera"]["yaw"],
                    0.
                );
            } else {
                // A preset chosen in the tool is the shared lighting.
                assert_eq!(
                    crate::optical_ui::LightingPreset::current(&app.optics.settings),
                    Some(crate::optical_ui::LightingPreset::Fire)
                );
            }
            // The tool preview shows exactly the shared material and lighting.
            assert_eq!(app.auto_optimizer.appearance(), &app.optics.settings);
            let r = app.auto_optimizer.preview_rect.unwrap();
            assert!(
                r.width() > 600. && r.height() > 150.,
                "{tool} {width}x{height}: {r:?}"
            );
            if width > 1264 {
                assert!(r.right() > 1264. && r.bottom() > 680.);
            }
        }
        if tool.starts_with("light-guide-") {
            let expected = matches!(tool, "light-guide-far" | "light-guide-small");
            assert_eq!(app.optics.light_guide.diagnostics()["shown"], expected);
            if !expected {
                assert!(app.optics.light_guide.grab_point.is_none());
            }
            assert!(app.optics.diagnostics()["samples"].as_u64().unwrap_or(0) >= 16);
            if tool == "light-guide-small" {
                assert!(
                    app.optics.light_guide.diagnostics()["diameter_degrees"]
                        .as_f64()
                        .unwrap()
                        < 12.
                );
            }
        }
        if tool == "tilt-outputs" {
            assert_eq!(app.tilt.diagnostics()["complete"], true);
        }
        if tool == "size-yield" {
            assert!(app.size_yield.fields["Weight"].bottom() < height as f32);
        } else if tool == "bench-companion" {
            let server = app.cutting_assistant.companion.server().unwrap();
            assert!(server.link.starts_with("http://127.0.0.1:"));
            assert!(app.cutting_assistant.companion.open);
        } else if tool == "cutting-assistant" {
            assert_eq!(app.cutting_assistant.diagnostics()["count"], 12);
            assert_eq!(app.cutting_assistant.diagnostics()["proof_closed"], true);
        }
        let row = (width * 4).div_ceil(256) * 256;
        let bytes = u64::from(row) * u64::from(height);
        let read = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: bytes,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            target.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &read,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(height),
                },
            },
            size,
        );
        queue.submit([encoder.finish()]);
        let (tx, rx) = mpsc::channel();
        read.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            tx.send(r).unwrap();
        });
        device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(Duration::from_secs(30)),
            })
            .unwrap();
        rx.recv_timeout(Duration::from_secs(5)).unwrap().unwrap();
        let data = read.slice(..).get_mapped_range().unwrap();
        let mut ppm = format!("P6\n{width} {height}\n255\n").into_bytes();
        for line in data.chunks(row as usize) {
            for pixel in line[..(width * 4) as usize].as_chunks::<4>().0 {
                ppm.extend(&pixel[..3]);
            }
        }
        drop(data);
        read.unmap();
        let path = format!("{tool}-{width}x{height}.ppm");
        std::fs::write(out.join(&path), ppm).unwrap();
        cases.push(serde_json::json!({"tool":tool,"size":[width,height],"image":path,"calculator":app.size_yield.diagnostics(),"cutting_assistant":app.cutting_assistant.diagnostics(),"export":app.exporting.diagnostics(),"printing":app.printing.diagnostics(),"optimizer":app.optimizer.diagnostics(),"auto_optimizer":app.auto_optimizer.diagnostics(),"shared_material":app.stone,"main_render":app.optics.diagnostics(),"dial_phase":app.index_gear.drag_dial(),"live_reset_sequence":live_resets,"document_unchanged":true}));
    }
    assert!(block_on(scope.pop()).is_none());
    std::fs::write(out.join("offscreen-ui-verification.json"),serde_json::to_vec_pretty(&serde_json::json!({"adapter":info.name,"backend":format!("{:?}",info.backend),"desktop_control_used":false,"cases":cases})).unwrap()).unwrap();
}
