use crate::{camera::Camera, controls::RaisedUi};
use eframe::{egui, wgpu};
use gemcraft::{
    graph_output,
    media::{self, Gif},
    optical_gpu::{OpticalCamera, Tracer},
    optics::OpticalSettings,
    parametric::Document,
    persistence,
    tilt::{DiagnosticMode, TiltFrame},
};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc,
    },
};
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Image,
    Rotation,
    Recorded,
    Graph,
    Data,
    Tilt,
}
impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::Image => "PNG image",
            Self::Rotation => "GIF turntable",
            Self::Recorded => "GIF recorded orbit",
            Self::Graph => "PNG tilt graph",
            Self::Data => "CSV tilt data",
            Self::Tilt => "GIF tilt sweep",
        }
    }
    fn ext(self) -> &'static str {
        match self {
            Self::Image | Self::Graph => "png",
            Self::Data => "csv",
            _ => "gif",
        }
    }
}
#[derive(Clone, Copy)]
pub struct Analysis<'a> {
    pub frames: &'a [TiltFrame],
    pub mode: DiagnosticMode,
    pub head: f32,
}
struct Job {
    receiver: mpsc::Receiver<Result<Vec<u8>, String>>,
    cancel: Arc<AtomicBool>,
    progress: Arc<AtomicU32>,
    total: u32,
    path: PathBuf,
    replace: bool,
}
pub struct Outputs {
    pub open: bool,
    pub kind: Kind,
    pub path: String,
    pub filename_rect: Option<egui::Rect>,
    pub recorded: Vec<Camera>,
    pub width: u32,
    pub height: u32,
    pub frames: u32,
    pub fps: u32,
    pub samples: u32,
    replace: bool,
    replace_key: String,
    job: Option<Job>,
    pub message: String,
}
impl Default for Outputs {
    fn default() -> Self {
        Self {
            open: false,
            kind: Kind::Image,
            path: String::new(),
            filename_rect: None,
            recorded: vec![],
            width: 720,
            height: 720,
            frames: 48,
            fps: 24,
            samples: 16,
            replace: false,
            replace_key: String::new(),
            job: None,
            message: String::new(),
        }
    }
}
impl Drop for Outputs {
    fn drop(&mut self) {
        self.cancel();
    }
}
impl Outputs {
    pub fn cancel(&mut self) {
        if let Some(j) = self.job.take() {
            j.cancel.store(true, Ordering::Release);
            self.message = "Cancelled. No output was written.".into();
        }
    }
    pub fn show_as(&mut self, kind: Kind) {
        self.cancel();
        self.open = true;
        self.kind = kind;
        self.replace = false;
        self.message.clear();
    }
    fn destination(&self) -> Result<PathBuf, String> {
        if self.path.trim().is_empty() {
            return Err("Choose an output filename.".into());
        }
        let p = PathBuf::from(&self.path);
        let mut p = if p.is_absolute() {
            p
        } else {
            crate::paths::output_dir()
                .ok_or("Cannot locate the output folder.")?
                .join(p)
        };
        match p.extension() {
            None => {
                p.set_extension(self.kind.ext());
            }
            Some(e) if e.eq_ignore_ascii_case(self.kind.ext()) => {}
            _ => return Err(format!("Use a .{} filename.", self.kind.ext())),
        }
        Ok(p)
    }
    fn poll(&mut self) {
        let result = self.job.as_ref().and_then(|j| match j.receiver.try_recv() {
            Ok(r) => Some(r),
            Err(mpsc::TryRecvError::Disconnected) => {
                Some(Err("Output worker ended unexpectedly.".into()))
            }
            Err(_) => None,
        });
        if let Some(result) = result {
            let job = self.job.take().unwrap();
            self.message = match result.and_then(|bytes| {
                if job.path.exists() && !job.replace {
                    return Err("Output now exists; approve replacement and export again.".into());
                }
                persistence::atomic_write(&job.path, &bytes, true).map_err(|e| e.to_string())?;
                Ok(bytes.len())
            }) {
                Ok(n) => format!(
                    "Created {} ({n} bytes). Native design and undo history unchanged.",
                    job.path.display()
                ),
                Err(e) => e,
            };
        }
    }
    pub fn window(
        &mut self,
        ctx: &egui::Context,
        doc: &Document,
        settings: &OpticalSettings,
        camera: Camera,
        analysis: Option<Analysis<'_>>,
        gpu: Option<(wgpu::Device, wgpu::Queue)>,
    ) {
        self.poll();
        if !self.open {
            return;
        }
        let mut open = true;
        let mut close = false;
        let mut start = false;
        let id = self as *const Self as usize;
        egui::Window::new("Image, graph and animation output").id(egui::Id::new(("outputs",id))).open(&mut open).default_width(600.).max_height(ctx.content_rect().height()-45.).show(ctx,|ui|{
            ui.label(format!("Committed design: {}",doc.title));ui.small("Exports use a snapshot captured when you start. Relative paths resolve beside GemCraft.exe.");
            ui.add_enabled_ui(self.job.is_none(),|ui|{
                egui::ComboBox::from_id_salt((id,"format")).selected_text(self.kind.name()).show_ui(ui,|ui|{for kind in [Kind::Image,Kind::Rotation,Kind::Recorded,Kind::Graph,Kind::Data,Kind::Tilt]{if (!matches!(kind,Kind::Graph|Kind::Data|Kind::Tilt)||analysis.is_some())&&(kind!=Kind::Recorded||self.recorded.len()>=2){ui.selectable_value(&mut self.kind,kind,kind.name());}}});
                if !matches!(self.kind,Kind::Graph|Kind::Data){ui.horizontal(|ui|{ui.label("Pixels");ui.add(egui::DragValue::new(&mut self.width).range(64..=4096));ui.label("x");ui.add(egui::DragValue::new(&mut self.height).range(64..=4096));ui.label("Antialiasing samples").on_hover_text(crate::terms::AA);ui.add(egui::DragValue::new(&mut self.samples).range(1..=256));});}
                if matches!(self.kind,Kind::Rotation|Kind::Recorded|Kind::Tilt){ui.horizontal(|ui|{ui.label("Frames / second");ui.add(egui::DragValue::new(&mut self.fps).range(1..=50));if self.kind==Kind::Rotation{ui.label("Frames");ui.add(egui::DragValue::new(&mut self.frames).range(2..=240));}});ui.small("GIF has a 256-color palette. Use PNG for full-color stills. Maximum animation workload: 64 million pixels.");}
                ui.horizontal(|ui|{self.filename_rect=Some(ui.add(egui::TextEdit::singleline(&mut self.path).desired_width((ui.available_width()-95.).max(220.))).rect);if ui.raised_button("Browse…").clicked()&&let Some(p)=rfd::FileDialog::new().add_filter(self.kind.ext(),&[self.kind.ext()]).set_file_name(format!("{}.{}",crate::exports_ui::file_stem(&doc.title),self.kind.ext())).save_file(){self.path=p.to_string_lossy().into_owned();}});
                let key=format!("{:?}:{}:{}:{}:{}:{}:{}",self.kind,self.path,self.width,self.height,self.frames,self.fps,self.samples);if key!=self.replace_key{self.replace=false;self.replace_key=key;}
                let destination=self.destination();if let Ok(p)=&destination{ui.small(format!("Destination: {}",p.display()));if p.exists(){ui.checkbox(&mut self.replace,"Replace existing output (keep .bak)");}}
                let allowed=destination.as_ref().is_ok_and(|p|!p.exists()||self.replace)&&doc.is_valid();start=ui.add_enabled(allowed,crate::controls::RaisedButton::new("Create output")).clicked();
            });
            if let Some(job)=&self.job{ui.add(egui::ProgressBar::new(job.progress.load(Ordering::Acquire) as f32/job.total.max(1) as f32).text("Rendering / encoding output"));}
            ui.label(&self.message);if ui.raised_button(if self.job.is_some(){"Cancel output"}else{"Close output"}).clicked(){self.cancel();close=true;}
        });
        if close {
            open = false;
        }
        if !open {
            self.cancel();
        }
        self.open = open;
        if start && let Err(e) = self.start(ctx, doc, settings, camera, analysis, gpu) {
            self.message = e;
        }
    }
    fn start(
        &mut self,
        ctx: &egui::Context,
        doc: &Document,
        settings: &OpticalSettings,
        camera: Camera,
        analysis: Option<Analysis<'_>>,
        gpu: Option<(wgpu::Device, wgpu::Queue)>,
    ) -> Result<(), String> {
        if !doc.is_valid() {
            return Err("Repair invalid tiers before exporting.".into());
        }
        let path = self.destination()?;
        if path.exists() && !self.replace {
            return Err("Approve output replacement first.".into());
        }
        let kind = self.kind;
        let (w, h, samples, fps) = (self.width, self.height, self.samples, self.fps);
        let count = match kind {
            Kind::Rotation => self.frames,
            Kind::Recorded => self.recorded.len() as u32,
            Kind::Tilt => analysis.map_or(0, |a| a.frames.len() as u32),
            _ => 1,
        };
        if !matches!(kind, Kind::Graph | Kind::Data)
            && (w == 0
                || h == 0
                || u64::from(w) * u64::from(h) > 8_000_000
                || !(1..=256).contains(&samples))
        {
            return Err("Use 1-256 samples and at most 8 million pixels.".into());
        }
        if matches!(kind, Kind::Rotation | Kind::Recorded | Kind::Tilt)
            && (!(2..=240).contains(&count) || w > 2048 || h > 2048 || !(1..=50).contains(&fps))
        {
            return Err("GIF needs 2-240 frames, at most 2048 pixels per side and 1–50 frames per second. For a long tilt sweep, increase the analysis step or reduce its range.".into());
        }
        if count == 0
            || (matches!(kind, Kind::Rotation | Kind::Recorded | Kind::Tilt)
                && u64::from(w) * u64::from(h) * u64::from(count) > 64_000_000)
        {
            return Err(
                "Animation is empty or exceeds 64 million pixels. Reduce its size or duration."
                    .into(),
            );
        }
        let source = doc.working_copy();
        let settings = settings.clone();
        let recorded = self.recorded.clone();
        let data = analysis.map(|a| (a.frames.to_vec(), a.mode, a.head));
        let replace = self.replace;
        self.replace = false;
        let progress = Arc::new(AtomicU32::new(0));
        let status = progress.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        let (tx, receiver) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = (|| -> Result<Vec<u8>, String> {
                if matches!(kind, Kind::Graph | Kind::Data) {
                    let (frames, _, _) = data.as_ref().ok_or("Run a complete tilt sweep first.")?;
                    return if kind == Kind::Data {
                        graph_output::csv(frames)
                    } else {
                        graph_output::png(frames, true)
                    };
                }
                let (device, queue) =
                    gpu.ok_or("A compatible graphics processor is required for image output.")?;
                let tracer = if kind == Kind::Tilt {
                    Tracer::diagnostic(device, queue)
                } else {
                    Tracer::new(device, queue)
                };
                let mut gif = if count > 1 {
                    Some(Gif::new([w, h], fps)?)
                } else {
                    None
                };
                for i in 0..count {
                    if stop.load(Ordering::Acquire) {
                        return Err("Cancelled.".into());
                    }
                    let mut c = if kind == Kind::Recorded {
                        recorded[i as usize]
                    } else {
                        camera
                    };
                    if kind == Kind::Rotation {
                        c.yaw += std::f64::consts::TAU * i as f64 / count as f64;
                    }
                    c.extent = source.view_extent();
                    let (r, u, e) = c.axes();
                    let mut cam = OpticalCamera {
                        right: r,
                        up: u,
                        eye: e,
                        extent: c.extent,
                        zoom: c.zoom,
                    };
                    let mut frame = if kind == Kind::Tilt {
                        let (frames, mode, head) = data.as_ref().unwrap();
                        let f = &frames[i as usize];
                        cam = gemcraft::tilt::camera(f.axis, f.angle, source.view_extent());
                        let mut diagnostic = settings.clone();
                        diagnostic.stone_color_srgb = [255; 3];
                        let (planes, mut params) = gemcraft::optical_gpu::scene_bytes(
                            &source.solid,
                            cam,
                            &diagnostic,
                            [w, h],
                        )?;
                        params[144..148].copy_from_slice(&(mode.code() as f32).to_le_bytes());
                        params[152..156].copy_from_slice(
                            &(gemcraft::tilt::table_height(&source).unwrap_or(-1000.) as f32)
                                .to_le_bytes(),
                        );
                        params[156..160].copy_from_slice(
                            &(if *head == 0. {
                                2.
                            } else {
                                head.to_radians().cos()
                            })
                            .to_le_bytes(),
                        );
                        let target = tracer.target([w, h]);
                        tracer.render_blocking(&target, &planes, &params, 0, samples, &stop)?;
                        media::read_texture(&tracer.device, &tracer.queue, &target.texture, [w, h])?
                    } else {
                        media::render(
                            &tracer,
                            &source.solid,
                            cam,
                            &settings,
                            [w, h],
                            samples,
                            &stop,
                        )?
                    };
                    if kind == Kind::Tilt {
                        let f = &data.as_ref().unwrap().0[i as usize];
                        graph_output::caption(
                            &mut frame,
                            &format!("{:?} {:+} DEG", f.axis, f.angle),
                        );
                    }
                    status.store(i + 1, Ordering::Release);
                    ctx.request_repaint();
                    if let Some(g) = &mut gif {
                        g.push(&frame)?;
                    } else {
                        return frame.png();
                    }
                }
                gif.ok_or("No animation frames.")?.finish()
            })();
            let _ = tx.send(result);
            ctx.request_repaint();
        });
        self.job = Some(Job {
            receiver,
            cancel,
            progress,
            total: count,
            path,
            replace,
        });
        self.message =
            "Generating a committed-design snapshot; Cancel leaves the destination untouched."
                .into();
        Ok(())
    }
}
#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::*;
    #[test]
    fn cancel_and_failed_destinations_never_replace_files() {
        let path =
            std::env::temp_dir().join(format!("gemcraft-output-cancel-{}.png", std::process::id()));
        std::fs::write(&path, b"original").unwrap();
        let (tx, receiver) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let mut o = Outputs::default();
        o.job = Some(Job {
            receiver,
            cancel: stop.clone(),
            progress: Arc::new(AtomicU32::new(0)),
            total: 1,
            path: path.clone(),
            replace: true,
        });
        tx.send(Ok(b"new".to_vec())).unwrap();
        o.cancel();
        o.poll();
        assert!(stop.load(Ordering::Acquire));
        assert_eq!(std::fs::read(&path).unwrap(), b"original");
        std::fs::remove_file(path).unwrap();
        o.path = "wrong.txt".into();
        assert!(o.destination().is_err());
        o.path = "relative-image".into();
        assert!(o.destination().unwrap().is_absolute());
        o.kind = Kind::Rotation;
        o.frames = 1;
        o.path = "invalid.gif".into();
        assert!(
            o.start(
                &egui::Context::default(),
                &Document::default(),
                &OpticalSettings::default(),
                Camera::default(),
                None,
                None
            )
            .is_err()
        );
    }
    #[test]
    #[ignore = "Production output workers on an offscreen GPU; no desktop interaction"]
    fn production_output_workers_render_all_kinds_and_custom_map_channels() {
        use gemcraft::{
            tilt::{TiltAxis, TiltConfig},
            tilt_gpu::{AnalysisScene, Analyzer, block_on},
        };
        let instance = wgpu::Instance::default();
        let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: None,
            apply_limit_buckets: false,
        }))
        .unwrap();
        let (device, queue) = block_on(adapter.request_device(&Default::default())).unwrap();
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let doc = gemcraft::optimizer::demo();
        let before = persistence::encode(&doc).unwrap();
        let analyzer = Analyzer::new(device.clone(), queue.clone()).unwrap();
        let scene = AnalysisScene {
            doc: doc.working_copy(),
            ior: 1.54,
            max_bounces: 64,
            config: TiltConfig {
                resolution: 32,
                ..Default::default()
            },
            mode: DiagnosticMode::Iso,
        };
        let frames = [
            (TiltAxis::X, -10),
            (TiltAxis::X, 10),
            (TiltAxis::Y, -10),
            (TiltAxis::Y, 10),
        ]
        .into_iter()
        .map(|(axis, angle)| analyzer.frame(&scene, axis, angle).unwrap())
        .collect::<Vec<_>>();
        let analysis = Some(Analysis {
            frames: &frames,
            mode: DiagnosticMode::Iso,
            head: 10.,
        });
        let out = std::path::Path::new("output/verification/m4.6.1/workers");
        std::fs::create_dir_all(out).unwrap();
        let ctx = egui::Context::default();
        for kind in [
            Kind::Image,
            Kind::Rotation,
            Kind::Recorded,
            Kind::Graph,
            Kind::Data,
            Kind::Tilt,
        ] {
            let path = out
                .join(format!("{kind:?}.{}", kind.ext()))
                .canonicalize()
                .unwrap_or_else(|_| {
                    std::env::current_dir()
                        .unwrap()
                        .join(out)
                        .join(format!("{kind:?}.{}", kind.ext()))
                });
            let mut o = Outputs::default();
            o.kind = kind;
            o.path = path.to_string_lossy().into_owned();
            o.width = 96;
            o.height = 80;
            o.samples = 4;
            o.frames = 4;
            o.recorded = vec![
                Camera::default(),
                Camera {
                    yaw: 1.5,
                    ..Default::default()
                },
            ];
            o.replace = true;
            o.start(
                &ctx,
                &doc,
                &OpticalSettings::default(),
                Camera::default(),
                analysis,
                Some((device.clone(), queue.clone())),
            )
            .unwrap();
            let start = std::time::Instant::now();
            while o.job.is_some() {
                assert!(start.elapsed().as_secs() < 30, "{}", o.message);
                std::thread::sleep(std::time::Duration::from_millis(10));
                o.poll();
            }
            assert!(o.message.starts_with("Created"), "{}", o.message);
            assert!(std::fs::metadata(&path).unwrap().len() > 10);
        }
        let tracer = Tracer::new(device.clone(), queue.clone());
        let c = Camera::default();
        let (r, u, e) = c.axes();
        let camera = OpticalCamera {
            right: r,
            up: u,
            eye: e,
            extent: doc.view_extent(),
            zoom: c.zoom,
        };
        for (color, label) in [([0, 0, 255], "blue"), ([255, 0, 0], "red")] {
            let settings = OpticalSettings {
                environment: Some(Arc::new(
                    gemcraft::assets::LightingMap::from_rgb(label.into(), color.repeat(256 * 256))
                        .unwrap(),
                )),
                ..Default::default()
            };
            let im = media::render(
                &tracer,
                &doc.solid,
                camera,
                &settings,
                [96, 80],
                4,
                &AtomicBool::new(false),
            )
            .unwrap();
            let allowed = if label == "blue" { 2 } else { 0 };
            let mut sum = 0u64;
            for p in im.rgba.as_chunks::<4>().0 {
                sum += u64::from(p[allowed]);
                for (i, value) in p[..3].iter().enumerate() {
                    if i != allowed {
                        assert_eq!(*value, 0, "uncontrolled white/color illumination");
                    }
                }
            }
            assert!(sum > 1000);
            std::fs::write(out.join(format!("map-{label}.png")), im.png().unwrap()).unwrap();
        }
        assert_eq!(persistence::encode(&doc).unwrap(), before);
        for (label, color) in [("grey", [128; 3]), ("colored", [16, 96, 200])] {
            let settings = OpticalSettings {
                background_color_srgb: color,
                light_intensity: 0.,
                ..Default::default()
            };
            let im = media::render(
                &tracer,
                &doc.solid,
                camera,
                &settings,
                [96, 80],
                4,
                &AtomicBool::new(false),
            )
            .unwrap();
            let corner = &im.rgba[..3];
            assert!(corner.iter().all(|v| *v > 0));
            if label == "grey" {
                assert_eq!(corner[0], corner[1]);
                assert_eq!(corner[1], corner[2]);
            } else {
                assert!(corner[0] < corner[1] && corner[1] < corner[2]);
            }
            std::fs::write(
                out.join(format!("background-{label}.png")),
                im.png().unwrap(),
            )
            .unwrap();
        }
        assert!(block_on(scope.pop()).is_none());
        std::fs::write(out.join("adapter.json"),serde_json::to_vec_pretty(&serde_json::json!({"adapter":adapter.get_info().name,"all_six_output_kinds":true,"custom_map_channels_isolated":true,"document_unchanged":true,"desktop_control":false})).unwrap()).unwrap();
    }
}
