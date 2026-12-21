use crate::controls::RaisedUi;
use eframe::egui::{self, Color32, Pos2, Rect, Stroke};
use eframe::wgpu;
use gemcraft::{
    design_library::{Band, Catalog, Query, SHAPES, shape_family},
    design_preview::{self, Appearance},
    geometry::Solid,
    optical_gpu::Tracer,
    optics::{MATERIALS, OpticalSettings},
    parametric::MM_PER_UNIT,
};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
};

const THUMB_PX: u32 = 120;
const LARGE_PX: u32 = 200;
const TILE: egui::Vec2 = egui::vec2(120.0, 140.0);
const MAX_CACHED: usize = 360;
/// The selected design's path-traced image: rendered at this many pixels and
/// samples, then shown in the LARGE_PX slot (sharp on high-DPI screens).
const PHOTO_PX: u32 = 512;
const PHOTO_SAMPLES: u32 = 128;
const PAPER: Color32 = Color32::from_rgb(250, 250, 247);
const INK: Color32 = Color32::from_rgb(38, 42, 48);
const STAGE: Color32 = Color32::from_rgb(17, 23, 32);
/// Default stone colour for renders: a light sapphire blue that keeps facet
/// patterns readable where most library designs are colourless.
const DEFAULT_TINT: [u8; 3] = [120, 170, 235];

#[derive(Clone, Copy, Default, PartialEq)]
enum Mode {
    #[default]
    List,
    Gallery,
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Style {
    #[default]
    Render,
    PrintOut,
}

pub struct LibraryView {
    open: bool,
    catalog: Option<Arc<Catalog>>,
    folder: Option<PathBuf>,
    /// A folder the user picked this session, for the app to save as the default.
    pub remember: Option<PathBuf>,
    /// A folder chosen in the picker, loaded at the start of the next frame:
    /// swapping the catalog mid-frame would leave the drawn grid without its
    /// preview cache.
    picked: Option<PathBuf>,
    previews: Option<Previews>,
    gpu: Option<(wgpu::Device, wgpu::Queue)>,
    mode: Mode,
    style: Style,
    /// Colour every render uses; off shows each design's own material colour.
    tint_all: bool,
    tint: [u8; 3],
    /// Preview every design as this `optics::MATERIALS` preset; None keeps each design's own.
    material: Option<usize>,
    /// GPU renders under the studio dome, or under the main view's lighting.
    studio_lighting: bool,
    query: Query,
    /// Designs per shape family among the other filters' matches.
    shape_counts: Vec<(&'static str, usize)>,
    ri: String,
    ratio: String,
    gear: String,
    facets: String,
    selected: Option<String>,
    error: String,
}

impl Default for LibraryView {
    fn default() -> Self {
        Self {
            open: false,
            catalog: None,
            folder: None,
            remember: None,
            picked: None,
            previews: None,
            gpu: None,
            mode: Mode::default(),
            style: Style::default(),
            tint_all: true,
            tint: DEFAULT_TINT,
            material: None,
            studio_lighting: true,
            query: Query::default(),
            shape_counts: Vec::new(),
            ri: String::new(),
            ratio: String::new(),
            gear: String::new(),
            facets: String::new(),
            selected: None,
            error: String::new(),
        }
    }
}

/// Preset name with its refractive index, dispersion and common trade names.
fn material_label(index: usize) -> String {
    let Some(preset) = MATERIALS.get(index) else {
        return "Unknown".into();
    };
    let name = match preset.name {
        "Quartz" => "Quartz (amethyst, citrine)",
        "Beryl (emerald)" => "Beryl (aquamarine, emerald, morganite)",
        "Corundum (ruby / sapphire)" => "Corundum (sapphire, ruby)",
        other => other,
    };
    match gemcraft::dispersion::preset(preset.name) {
        Some(fire) => format!("{name} · RI {:.3} · fire {fire:.3}", preset.ri),
        None => format!("{name} · RI {:.3}", preset.ri),
    }
}

fn band(text: &str) -> Result<Option<Band>, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let invalid = || "Enter one number or a range such as 1.50-1.60.".to_owned();
    if let Some((min, max)) = text.split_once('-') {
        return Ok(Some(Band {
            min: min.trim().parse().map_err(|_| invalid())?,
            max: Some(max.trim().parse().map_err(|_| invalid())?),
        }));
    }
    Ok(Some(Band::exact(text.parse().map_err(|_| invalid())?)))
}

fn band_label(band: Band, decimals: usize) -> String {
    match band.max {
        Some(max) if max == band.min => format!("{:.*}", decimals, band.min),
        Some(max) => format!("{:.*}–{max:.*}", decimals, band.min, decimals),
        None => format!("{:.*} and up", decimals, band.min),
    }
}

impl LibraryView {
    /// Opens the window, loading `saved` (the remembered folder) first, then a
    /// `DesignLibrary` folder next to the executable.
    pub fn open(&mut self, saved: Option<&Path>) {
        self.open = true;
        if self.catalog.is_some() {
            return;
        }
        let mut saved_error = None;
        if let Some(folder) = saved {
            match self.load(folder.to_path_buf()) {
                Ok(()) => return,
                Err(error) => {
                    saved_error = Some(format!(
                        "Saved library folder {} could not be opened: {error}",
                        folder.display()
                    ))
                }
            }
        }
        if let Some(parent) = crate::paths::program_dir() {
            let folder = parent.join("DesignLibrary");
            if folder.join("catalog.json").is_file() {
                let _ = self.load(folder);
            }
        }
        if let Some(error) = saved_error {
            self.error = error;
        }
    }

    fn load(&mut self, folder: PathBuf) -> Result<(), String> {
        match Catalog::load(&folder) {
            Ok(catalog) => {
                self.folder = Some(folder);
                self.catalog = Some(Arc::new(catalog));
                self.previews = None;
                self.selected = None;
                self.error.clear();
                Ok(())
            }
            Err(error) => {
                self.error = error.clone();
                Err(error)
            }
        }
    }

    /// The Stone type preset chosen for previews; designs opened from the
    /// library take it as their material. None means "Design's own".
    pub fn stone_type(&self) -> Option<usize> {
        self.material.filter(|&i| i < MATERIALS.len())
    }

    /// Enables path-traced previews of the selected design on this GPU.
    pub fn set_gpu(&mut self, device: wgpu::Device, queue: wgpu::Queue) {
        self.gpu = Some((device, queue));
        self.previews = None;
    }

    /// `optics` is the main view's lighting, so library renders match it.
    pub fn window(&mut self, ctx: &egui::Context, optics: &OpticalSettings) -> Option<PathBuf> {
        if !self.open {
            if let Some(previews) = &self.previews {
                previews.cancel_pending();
            }
            return None;
        }
        if let Some(folder) = self.picked.take()
            && self.load(folder.clone()).is_ok()
        {
            self.remember = Some(folder);
        }
        if let Some(catalog) = &self.catalog
            && self.previews.is_none()
        {
            self.previews = Some(Previews::new(
                catalog.clone(),
                ctx.clone(),
                self.gpu.clone(),
            ));
        }
        if let Some(previews) = &mut self.previews {
            previews.begin_frame(ctx);
        }
        let mut open = self.open;
        let mut result = None;
        egui::Window::new("Design Library")
            .open(&mut open)
            .default_width(740.0)
            .default_height(ctx.content_rect().height() - 60.0)
            .max_height(ctx.content_rect().height() - 40.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui.raised_button("Choose library folder…").clicked()
                        && let Some(folder) = rfd::FileDialog::new()
                            .set_title("Choose a folder containing catalog.json")
                            .pick_folder()
                    {
                        self.picked = Some(folder);
                        ui.ctx().request_repaint();
                    }
                    if let Some(folder) = &self.folder {
                        ui.small(folder.display().to_string());
                    }
                });
                if !self.error.is_empty() {
                    ui.colored_label(crate::viewport::amber(), &self.error);
                }
                let Some(catalog) = &self.catalog else {
                    ui.label("Choose a folder containing the offline design catalog.");
                    return;
                };
                let field = |ui: &mut egui::Ui, name, value: &mut String, hint, width, help: &str| {
                    ui.horizontal(|ui| {
                        ui.label(name).on_hover_text(help);
                        ui.add(
                            egui::TextEdit::singleline(value)
                                .hint_text(hint)
                                .desired_width(width)
                                .char_limit(120),
                        )
                        .on_hover_text(help);
                    });
                };
                ui.horizontal_wrapped(|ui| {
                    field(ui, "Design", &mut self.query.title, "Any", 104.0,
                        "Part of the design's name, for example \"barion\" or \"star\".");
                    field(ui, "Author last name", &mut self.query.author_last, "Any", 104.0,
                        "The designer's last name, or part of it.");
                    if ui.small_button("Clear filters").on_hover_text("Show every design again.").clicked() {
                        self.query = Query::default();
                        self.ri.clear();
                        self.ratio.clear();
                        self.gear.clear();
                        self.facets.clear();
                    }
                });
                // Shape families; several can be on at once. Counts follow the other filters.
                ui.horizontal_wrapped(|ui| {
                    ui.label("Shape").on_hover_text(
                        "The outline seen face-up. Pick one or more shapes; All shows every shape. \
                         Close variants are grouped: Triangle includes trillions, Pear includes \
                         drops, and Other includes unusual and unlabelled outlines.",
                    );
                    if ui
                        .raised_selectable_label(self.query.shapes.is_empty(), "All")
                        .clicked()
                    {
                        self.query.shapes.clear();
                    }
                    for (shape, count) in &self.shape_counts {
                        let on = self.query.shapes.iter().any(|s| s == shape);
                        if ui
                            .raised_selectable_label(on, format!("{shape} {count}"))
                            .on_hover_text(format!(
                                "{count} designs with the other filters. Click to {} {shape} designs.",
                                if on { "hide" } else { "show" }
                            ))
                            .clicked()
                        {
                            if on {
                                self.query.shapes.retain(|s| s != shape);
                            } else {
                                self.query.shapes.push((*shape).to_owned());
                            }
                        }
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    field(ui, "Refractive index", &mut self.ri, "1.54 or range", 104.0,
                        "Show designs whose angles were worked out for this refractive index. \
                         Enter one value (1.54) or a range (1.54-1.60). Quartz is about 1.54, \
                         sapphire 1.76, cubic zirconia 2.17.");
                    field(ui, "Length / width", &mut self.ratio, "1.2 or range", 104.0,
                        "Outline proportion, face-up length divided by width. 1 is as long as \
                         wide (round, square); 1.5 is half again as long. One value or a range.");
                    field(ui, "Gear", &mut self.gear, "96", 52.0,
                        "Index gear the design was written for (teeth). Leave empty for any.");
                    field(ui, "Facets", &mut self.facets, "50-99", 62.0,
                        "Total number of facets. One value or a range, for example 50-99.");
                });
                ui.horizontal_wrapped(|ui| {
                    ui.checkbox(&mut self.query.openable_only, "Native designs only");
                    ui.separator();
                    ui.label("View");
                    ui.selectable_value(&mut self.mode, Mode::List, "List");
                    ui.selectable_value(&mut self.mode, Mode::Gallery, "Gallery");
                    if self.mode == Mode::Gallery {
                        ui.separator();
                        ui.label("Thumbnails");
                        ui.selectable_value(&mut self.style, Style::Render, "Render");
                        ui.selectable_value(&mut self.style, Style::PrintOut, "Print-out");
                    }
                    ui.separator();
                    ui.checkbox(&mut self.tint_all, "Stone colour")
                        .on_hover_text(
                            "Tint every render; turn off to use each design's own colour.",
                        );
                    ui.add_enabled_ui(self.tint_all, |ui| {
                        ui.color_edit_button_srgb(&mut self.tint);
                        if ui.small_button("Reset").clicked() {
                            self.tint = DEFAULT_TINT;
                        }
                    });
                    ui.separator();
                    ui.label("Stone type").on_hover_text(
                        "Previews every design as this stone. Opening a design uses it as the \
                         material; Design's own keeps the saved material.",
                    );
                    egui::ComboBox::from_id_salt("library_preview_material")
                        .selected_text(
                            self.material
                                .map_or("Design's own".to_owned(), material_label),
                        )
                        .height(420.0)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.material, None, "Design's own");
                            let mut order: Vec<usize> = (0..MATERIALS.len()).collect();
                            order.sort_by(|&a, &b| MATERIALS[a].ri.total_cmp(&MATERIALS[b].ri));
                            for i in order {
                                ui.selectable_value(&mut self.material, Some(i), material_label(i));
                            }
                        })
                        .response
                        .on_hover_text(
                            "Preview every design in this stone's refractive index and dispersion. \
                             Fire (dispersion) shows in the GPU render of the selected design.",
                        );
                    ui.separator();
                    ui.label("Lighting");
                    ui.selectable_value(&mut self.studio_lighting, true, "Studio dome")
                        .on_hover_text("Even overhead light, as in a face-up gem photograph.");
                    ui.selectable_value(&mut self.studio_lighting, false, "Main view")
                        .on_hover_text(
                            "The lighting set in the main optical view, so the selected stone \
                             renders exactly as it would there.",
                        );
                });
                let filters = (|| {
                    self.query.ri = band(&self.ri)?;
                    self.query.length_width = band(&self.ratio)?;
                    self.query.facets = band(&self.facets)?;
                    self.query.gear = if self.gear.trim().is_empty() {
                        None
                    } else {
                        Some(
                            self.gear
                                .trim()
                                .parse::<u32>()
                                .ok()
                                .filter(|&n| n >= 3)
                                .ok_or("Enter a whole gear count.")?,
                        )
                    };
                    // Count each shape among designs matching the other filters.
                    let mut others = self.query.clone();
                    others.shapes.clear();
                    let counts: Vec<(&'static str, usize)> = {
                        let all = catalog.search(&others)?;
                        SHAPES
                            .iter()
                            .map(|&shape| {
                                (shape, all.iter().filter(|e| shape_family(&e.outline) == shape).count())
                            })
                            .filter(|&(shape, n)| {
                                n > 0 || self.query.shapes.iter().any(|s| s == shape)
                            })
                            .collect()
                    };
                    if counts != self.shape_counts {
                        self.shape_counts = counts;
                        ui.ctx().request_repaint();
                    }
                    catalog.search(&self.query)
                })();
                let entries = match filters {
                    Ok(entries) => entries,
                    Err(error) => {
                        ui.colored_label(crate::viewport::amber(), error);
                        return;
                    }
                };
                let Some(previews) = self.previews.as_mut() else {
                    // Rebuilt at the start of the next frame.
                    ui.ctx().request_repaint();
                    return;
                };
                previews.look = Appearance {
                    tint: self.tint_all.then_some(self.tint),
                    material: self.material,
                };
                let selected = entries
                    .iter()
                    .find(|e| self.selected.as_deref() == Some(&e.id))
                    .copied();
                // The detail panel requests its large render before visible
                // tiles, so the selected stone is always traced first.
                let detail_render = selected
                    .filter(|e| e.design.is_some())
                    .map(|e| previews.texture(&e.id, LARGE_PX));
                let detail_solid = selected
                    .filter(|e| e.design.is_some())
                    .map(|e| previews.solid(&e.id));
                ui.small(match self.mode {
                    Mode::List => format!("{} matching designs", entries.len()),
                    Mode::Gallery => format!(
                        "{} matching designs · click to select, double-click to open",
                        entries.len()
                    ),
                });
                // Fill what the window has left below the filters, keeping room
                // for the selected design's details.
                let below = if detail_render.is_some() { 190.0 } else { 60.0 };
                let height = (ctx.content_rect().bottom() - 20.0 - ui.cursor().top() - below)
                    .max(145.0);
                match self.mode {
                    Mode::List => {
                        // A fixed-width, framed list with a solid scroll bar that never
                        // fades, so it is clear there is more to scroll to.
                        egui::Frame::group(ui.style()).show(ui, |ui| {
                        ui.spacing_mut().scroll = list_scroll_bar();
                        egui::ScrollArea::vertical()
                            .max_height(height)
                            .auto_shrink([false, true])
                            .scroll_bar_visibility(
                                egui::scroll_area::ScrollBarVisibility::AlwaysVisible,
                            )
                            .show_rows(
                            ui,
                            26.0,
                            entries.len(),
                            |ui, rows| {
                                for i in rows {
                                    let e = entries[i];
                                    let label = if e.author.is_empty() {
                                        format!("{}   ·   {}", e.title, e.status.label())
                                    } else {
                                        format!(
                                            "{}   ·   {}   ·   {}",
                                            e.title,
                                            e.author,
                                            e.status.label()
                                        )
                                    };
                                    if ui
                                        .add(
                                            egui::Button::selectable(
                                                self.selected.as_deref() == Some(&e.id),
                                                label,
                                            )
                                            .truncate()
                                            .min_size(egui::vec2(ui.available_width(), 0.)),
                                        )
                                        .clicked()
                                    {
                                        self.selected = Some(e.id.clone());
                                    }
                                }
                            },
                        );
                        });
                    }
                    Mode::Gallery => {
                        let spacing = ui.spacing().item_spacing.x;
                        let columns = ((ui.available_width() + spacing) / (TILE.x + spacing))
                            .floor()
                            .max(1.0) as usize;
                        ui.spacing_mut().scroll = list_scroll_bar();
                        egui::ScrollArea::vertical()
                            .max_height(height)
                            .auto_shrink([false, true])
                            .scroll_bar_visibility(
                                egui::scroll_area::ScrollBarVisibility::AlwaysVisible,
                            )
                            .show_rows(ui, TILE.y, entries.len().div_ceil(columns), |ui, rows| {
                                for row in rows {
                                    ui.horizontal(|ui| {
                                        for e in entries.iter().skip(row * columns).take(columns) {
                                            let chosen = self.selected.as_deref() == Some(&e.id);
                                            let response =
                                                tile(ui, previews, e, self.style, chosen);
                                            if response.clicked() {
                                                self.selected = Some(e.id.clone());
                                            }
                                            if response.double_clicked() && e.design.is_some() {
                                                match catalog.design_path(&e.id) {
                                                    Ok(path) => result = Some(path),
                                                    Err(error) => self.error = error,
                                                }
                                            }
                                        }
                                    });
                                }
                            });
                    }
                }
                if let Some(e) = selected {
                    ui.separator();
                    ui.horizontal_top(|ui| {
                        if let (Some(render), Some(solid)) = (detail_render, detail_solid) {
                            let photo = previews.photo(&e.id, optics, self.studio_lighting);
                            let (rect, _) = ui.allocate_exact_size(
                                egui::vec2(LARGE_PX as f32, LARGE_PX as f32),
                                egui::Sense::hover(),
                            );
                            match photo {
                                Photo::Ready(texture, refining) => paint_render(
                                    ui,
                                    rect,
                                    Ok(Some(texture)),
                                    if refining {
                                        "Optical render · updating…"
                                    } else {
                                        "Optical render"
                                    },
                                ),
                                Photo::Pending | Photo::Unavailable(_) => {
                                    let quick = match render {
                                        Ok(None) => previews.texture_if_ready(&e.id, THUMB_PX),
                                        other => other,
                                    };
                                    let caption = match &photo {
                                        Photo::Pending => {
                                            "Quick render · tracing on GPU…".to_owned()
                                        }
                                        Photo::Unavailable(why) => format!("Quick render · {why}"),
                                        Photo::Ready(..) => unreachable!(),
                                    };
                                    paint_render(ui, rect, quick, &caption);
                                }
                            }
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                                let side = (LARGE_PX as f32 - 4.0) / 2.0;
                                for pair in [[0, 1], [2, 3]] {
                                    ui.horizontal(|ui| {
                                        for view in pair {
                                            let (rect, _) = ui.allocate_exact_size(
                                                egui::vec2(side, side),
                                                egui::Sense::hover(),
                                            );
                                            paint_print_view(ui, rect, solid.clone(), view, true);
                                        }
                                    });
                                }
                            });
                        }
                        ui.vertical(|ui| {
                            ui.strong(&e.title);
                            ui.horizontal_wrapped(|ui| {
                                if !e.outline.is_empty() {
                                    ui.small(&e.outline);
                                }
                                if let Some(gear) = e.gear {
                                    ui.small(format!("Gear {gear}"));
                                }
                                if let Some(facets) = e.facets {
                                    ui.small(format!("{} facets", band_label(facets, 0)));
                                }
                                if let Some(ratio) = e.length_width {
                                    ui.small(format!("Length / width {}", band_label(ratio, 3)));
                                }
                            });
                            if !e.ri.is_empty() {
                                let ranges =
                                    e.ri.iter()
                                        .map(|&range| band_label(range, 3))
                                        .collect::<Vec<_>>();
                                ui.small(format!("Refractive index {}", ranges.join(", ")));
                            }
                            if !e.note.is_empty() {
                                ui.small(&e.note);
                            }
                            ui.horizontal_wrapped(|ui| {
                                if ui
                                    .add_enabled(
                                        e.design.is_some(),
                                        crate::controls::RaisedButton::new("Open design"),
                                    )
                                    .clicked()
                                {
                                    match catalog.design_path(&e.id) {
                                        Ok(path) => result = Some(path),
                                        Err(error) => self.error = error,
                                    }
                                }
                                if let Some(url) = e.source_page() {
                                    ui.hyperlink_to("Source page", url);
                                }
                                if !e.references.is_empty() {
                                    ui.menu_button("Open local reference", |ui| {
                                        for (index, reference) in e.references.iter().enumerate() {
                                            let kind = std::path::Path::new(reference)
                                                .extension()
                                                .and_then(|ext| ext.to_str())
                                                .unwrap_or("file")
                                                .to_ascii_uppercase();
                                            if ui
                                                .button(format!("{} · {kind}", index + 1))
                                                .clicked()
                                            {
                                                if let Err(error) = catalog
                                                    .reference_path(e, index)
                                                    .and_then(|path| {
                                                        crate::printing_ui::open_local_file(&path)
                                                    })
                                                {
                                                    self.error = error;
                                                }
                                                ui.close();
                                            }
                                        }
                                    });
                                }
                            });
                        });
                    });
                }
            });
        if let Some(previews) = &mut self.previews {
            previews.end_frame();
        }
        self.open = open && result.is_none();
        result
    }
}

/// One gallery card: the stone in the chosen style with its title beneath.
fn tile(
    ui: &mut egui::Ui,
    previews: &mut Previews,
    e: &gemcraft::design_library::Entry,
    style: Style,
    chosen: bool,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(TILE, egui::Sense::click());
    let image = Rect::from_min_size(rect.min, egui::vec2(TILE.x, TILE.x));
    if ui.is_rect_visible(rect) {
        if e.design.is_none() {
            ui.painter().rect_filled(image, 4.0, STAGE);
            ui.painter().text(
                image.center(),
                egui::Align2::CENTER_CENTER,
                format!("{}\nNo native design", e.status.label()),
                egui::FontId::proportional(10.5),
                Color32::from_gray(130),
            );
        } else {
            match style {
                Style::Render => {
                    let texture = previews.texture(&e.id, THUMB_PX);
                    paint_render(ui, image, texture, "");
                }
                Style::PrintOut => {
                    let solid = previews.solid(&e.id);
                    paint_print_view(ui, image, solid, 0, false);
                }
            }
        }
        let stroke = if chosen {
            Stroke::new(2.0, crate::viewport::accent())
        } else if response.hovered() {
            Stroke::new(1.0, Color32::from_gray(150))
        } else {
            Stroke::new(1.0, Color32::from_rgb(44, 54, 66))
        };
        ui.painter()
            .rect_stroke(image, 4.0, stroke, egui::StrokeKind::Inside);
        let title = Rect::from_min_max(egui::pos2(rect.left(), image.bottom() + 2.0), rect.max);
        ui.put(
            title,
            egui::Label::new(egui::RichText::new(&e.title).small())
                .truncate()
                .selectable(false),
        );
    }
    response.on_hover_text(if e.author.is_empty() {
        e.title.clone()
    } else {
        format!("{}\n{}", e.title, e.author)
    })
}

fn paint_render(
    ui: &egui::Ui,
    rect: Rect,
    texture: Result<Option<egui::TextureHandle>, String>,
    caption: &str,
) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, STAGE);
    match texture {
        Ok(Some(texture)) => {
            painter.image(
                texture.id(),
                rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        Ok(None) => {
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "Rendering…",
                egui::FontId::proportional(11.0),
                Color32::from_gray(120),
            );
        }
        Err(error) => {
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                error_line(&error),
                egui::FontId::proportional(10.0),
                crate::viewport::amber(),
            );
        }
    }
    if !caption.is_empty() {
        painter.text(
            rect.left_top() + egui::vec2(6.0, 5.0),
            egui::Align2::LEFT_TOP,
            caption,
            egui::FontId::proportional(10.0),
            Color32::from_gray(150),
        );
    }
}

fn error_line(error: &str) -> String {
    let short: String = error.chars().take(60).collect();
    format!("Preview unavailable\n{short}")
}

/// The same orthographic views, facet outlines and dimensions as the printed
/// cutting sheet (Crown, Side, Front, Pavilion), drawn on paper.
fn paint_print_view(
    ui: &egui::Ui,
    rect: Rect,
    solid: Result<Option<Arc<Solid>>, String>,
    view: usize,
    annotate: bool,
) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, PAPER);
    let (u, v, n, label) = gemcraft::printing::view_axes(view);
    let small = egui::FontId::proportional(9.5);
    if annotate {
        painter.text(
            egui::pos2(rect.center().x, rect.top() + 4.0),
            egui::Align2::CENTER_TOP,
            label,
            egui::FontId::proportional(10.5),
            INK,
        );
    }
    let solid = match solid {
        Ok(Some(solid)) => solid,
        Ok(None) => {
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "Loading…",
                small,
                Color32::from_gray(140),
            );
            return;
        }
        Err(error) => {
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                error_line(&error),
                small,
                Color32::from_rgb(170, 100, 20),
            );
            return;
        }
    };
    let vertices = solid.vertices();
    let (mut min_u, mut max_u, mut min_v, mut max_v) = (
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
    );
    for a in &vertices {
        min_u = min_u.min(a.dot(u));
        max_u = max_u.max(a.dot(u));
        min_v = min_v.min(a.dot(v));
        max_v = max_v.max(a.dot(v));
    }
    let frame = if annotate {
        Rect::from_min_max(
            rect.min + egui::vec2(8.0, 18.0),
            rect.max - egui::vec2(8.0, 16.0),
        )
    } else {
        rect.shrink(rect.width() * 0.08)
    };
    let scale =
        (frame.width() as f64 / (max_u - min_u)).min(frame.height() as f64 / (max_v - min_v));
    if !scale.is_finite() || scale <= 0.0 {
        return;
    }
    let point = |a: gemcraft::geometry::Vec3| {
        Pos2::new(
            frame.center().x + ((a.dot(u) - (min_u + max_u) / 2.0) * scale) as f32,
            frame.center().y - ((a.dot(v) - (min_v + max_v) / 2.0) * scale) as f32,
        )
    };
    let stroke = Stroke::new(if annotate { 0.8 } else { 0.9 }, INK);
    for face in solid.faces.iter().filter(|f| f.normal.dot(n) > 1e-8) {
        let points: Vec<Pos2> = face.vertices.iter().map(|&a| point(a)).collect();
        painter.add(egui::Shape::closed_line(points, stroke));
    }
    if annotate {
        painter.text(
            egui::pos2(rect.center().x, rect.bottom() - 3.0),
            egui::Align2::CENTER_BOTTOM,
            format!(
                "{:.2} x {:.2} mm",
                (max_u - min_u) * MM_PER_UNIT,
                (max_v - min_v) * MM_PER_UNIT
            ),
            small,
            Color32::from_gray(90),
        );
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct Job {
    id: String,
    /// Render size in pixels; 0 loads geometry only.
    size: u32,
    /// Colour/material overrides it is traced with (geometry-only jobs use the default).
    look: Appearance,
}

#[derive(Default)]
struct Queue {
    jobs: VecDeque<Job>,
    active: HashSet<Job>,
    stop: bool,
}

struct Done {
    job: Job,
    result: Result<(Arc<Solid>, Option<gemcraft::media::Frame>), String>,
}

#[derive(Default)]
struct Cached {
    solid: Option<Result<Arc<Solid>, String>>,
    /// Each texture remembers the appearance it was traced with, so a colour or
    /// material change keeps showing the old image until its replacement arrives.
    thumb: Option<(Appearance, egui::TextureHandle)>,
    large: Option<(Appearance, egui::TextureHandle)>,
    used: u64,
}

/// Background loading and tracing of library stones. Only what is on screen
/// is queued; scrolling away drops pending work, and old results are evicted.
struct Previews {
    shared: Arc<(Mutex<Queue>, Condvar)>,
    done: mpsc::Receiver<Done>,
    cache: HashMap<String, Cached>,
    wanted: Vec<Job>,
    frame: u64,
    look: Appearance,
    gpu: Option<GpuWorker>,
    /// Latest path-traced image of a selected design, with what it was traced from.
    photo: Option<(PhotoKey, egui::TextureHandle)>,
    photo_error: Option<(PhotoKey, String)>,
}

fn lock(shared: &(Mutex<Queue>, Condvar)) -> MutexGuard<'_, Queue> {
    shared
        .0
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Previews {
    fn new(
        catalog: Arc<Catalog>,
        ctx: egui::Context,
        gpu: Option<(wgpu::Device, wgpu::Queue)>,
    ) -> Self {
        let shared = Arc::new((Mutex::new(Queue::default()), Condvar::new()));
        let (tx, done) = mpsc::channel();
        let workers = std::thread::available_parallelism()
            .map_or(2, |n| n.get().saturating_sub(1))
            .clamp(1, 4);
        for _ in 0..workers {
            let (shared, catalog, tx, ctx) =
                (shared.clone(), catalog.clone(), tx.clone(), ctx.clone());
            let _ = std::thread::Builder::new()
                .name("library-preview".into())
                .spawn(move || work(&shared, &catalog, &tx, &ctx));
        }
        let gpu_catalog = catalog;
        Self {
            shared,
            done,
            cache: HashMap::new(),
            wanted: vec![],
            frame: 0,
            look: Appearance {
                tint: Some(DEFAULT_TINT),
                material: None,
            },
            gpu: gpu.map(|(device, queue)| GpuWorker::new(gpu_catalog, ctx, device, queue)),
            photo: None,
            photo_error: None,
        }
    }

    fn begin_frame(&mut self, ctx: &egui::Context) {
        self.frame += 1;
        self.wanted.clear();
        if let Some(gpu) = &mut self.gpu {
            while let Ok((key, result)) = gpu.done.try_recv() {
                if gpu.running.as_ref() == Some(&key) {
                    gpu.running = None;
                }
                match result {
                    Ok(frame) => {
                        let image = egui::ColorImage::from_rgba_unmultiplied(
                            [frame.width as usize, frame.height as usize],
                            &frame.rgba,
                        );
                        let texture = ctx.load_texture(
                            format!("library-photo-{}", key.id),
                            image,
                            egui::TextureOptions::LINEAR,
                        );
                        self.photo = Some((key, texture));
                    }
                    Err(error) if error != "Cancelled." => self.photo_error = Some((key, error)),
                    Err(_) => {}
                }
            }
        }
        while let Ok(Done { job, result }) = self.done.try_recv() {
            let cached = self.cache.entry(job.id.clone()).or_default();
            match result {
                Ok((solid, frame)) => {
                    cached.solid = Some(Ok(solid));
                    if let Some(frame) = frame
                        && job.look == self.look
                    {
                        let image = egui::ColorImage::from_rgba_unmultiplied(
                            [frame.width as usize, frame.height as usize],
                            &frame.rgba,
                        );
                        let texture = ctx.load_texture(
                            format!("library-{}-{}", job.id, job.size),
                            image,
                            egui::TextureOptions::LINEAR,
                        );
                        if job.size == LARGE_PX {
                            cached.large = Some((job.look, texture));
                        } else {
                            cached.thumb = Some((job.look, texture));
                        }
                    }
                }
                Err(error) => cached.solid = Some(Err(error)),
            }
        }
    }

    fn want(&mut self, job: Job) {
        if !self.wanted.contains(&job) {
            self.wanted.push(job);
        }
    }

    fn texture_if_ready(
        &mut self,
        id: &str,
        size: u32,
    ) -> Result<Option<egui::TextureHandle>, String> {
        let cached = self.cache.entry(id.to_owned()).or_default();
        cached.used = self.frame;
        if let Some(Err(error)) = &cached.solid {
            return Err(error.clone());
        }
        Ok(if size == LARGE_PX {
            &cached.large
        } else {
            &cached.thumb
        }
        .as_ref()
        .map(|(_, texture)| texture.clone()))
    }

    fn current(&self, id: &str, size: u32) -> bool {
        self.cache.get(id).is_some_and(|c| {
            if size == LARGE_PX { &c.large } else { &c.thumb }
                .as_ref()
                .is_some_and(|(look, _)| *look == self.look)
        })
    }

    /// A traced face-up image, queued for this frame when not yet available.
    fn texture(&mut self, id: &str, size: u32) -> Result<Option<egui::TextureHandle>, String> {
        let ready = self.texture_if_ready(id, size)?;
        if !self.current(id, size) {
            self.want(Job {
                id: id.to_owned(),
                size,
                look: self.look,
            });
        }
        Ok(ready)
    }

    /// The stone's cut geometry, queued for this frame when not yet loaded.
    fn solid(&mut self, id: &str) -> Result<Option<Arc<Solid>>, String> {
        let cached = self.cache.entry(id.to_owned()).or_default();
        cached.used = self.frame;
        match &cached.solid {
            Some(Ok(solid)) => Ok(Some(solid.clone())),
            Some(Err(error)) => Err(error.clone()),
            None => {
                // Any render job also delivers geometry.
                if !self.wanted.iter().any(|job| job.id == id) {
                    self.want(Job {
                        id: id.to_owned(),
                        size: 0,
                        look: Appearance::default(),
                    });
                }
                Ok(None)
            }
        }
    }

    fn end_frame(&mut self) {
        {
            let mut queue = lock(&self.shared);
            let active = &queue.active;
            let jobs: VecDeque<Job> = self
                .wanted
                .drain(..)
                .filter(|job| {
                    !active.contains(job) && !active.iter().any(|a| a.id == job.id && job.size == 0)
                })
                .collect();
            queue.jobs = jobs;
        }
        self.shared.1.notify_all();
        if self.cache.len() > MAX_CACHED {
            let mut ages: Vec<(u64, String)> = self
                .cache
                .iter()
                .filter(|(_, c)| c.used < self.frame)
                .map(|(id, c)| (c.used, id.clone()))
                .collect();
            ages.sort_unstable();
            for (_, id) in ages.into_iter().take(self.cache.len() - MAX_CACHED * 3 / 4) {
                self.cache.remove(&id);
            }
        }
    }

    fn cancel_pending(&self) {
        lock(&self.shared).jobs.clear();
        if let Some(gpu) = &self.gpu {
            gpu.submit(None);
        }
    }

    /// The GPU path-traced image of the selected design. A colour or lighting
    /// change keeps the previous image on screen until the new one is ready.
    fn photo(&mut self, id: &str, optics: &OpticalSettings, studio: bool) -> Photo {
        let Some(gpu) = &mut self.gpu else {
            return Photo::Unavailable("no compatible GPU".into());
        };
        let key = PhotoKey {
            id: id.to_owned(),
            look: self.look,
            studio,
            optics: optics.clone(),
        };
        if let Some((failed, error)) = &self.photo_error
            && *failed == key
        {
            return Photo::Unavailable(error.chars().take(40).collect());
        }
        let current = self.photo.as_ref().is_some_and(|(k, _)| *k == key);
        if !current && gpu.running.as_ref() != Some(&key) {
            gpu.running = Some(key.clone());
            gpu.submit(Some(key));
        }
        match &self.photo {
            Some((k, texture)) if k.id == id => Photo::Ready(texture.clone(), !current),
            _ => Photo::Pending,
        }
    }
}

enum Photo {
    Ready(egui::TextureHandle, bool),
    Pending,
    Unavailable(String),
}

#[derive(Clone, PartialEq)]
struct PhotoKey {
    id: String,
    look: Appearance,
    studio: bool,
    optics: OpticalSettings,
}

#[derive(Default)]
struct GpuSlot {
    next: Option<PhotoKey>,
    cancel: Option<Arc<AtomicBool>>,
    stop: bool,
}

type PhotoResult = (PhotoKey, Result<gemcraft::media::Frame, String>);

/// One thread owning a path tracer. Only the newest request matters: a new
/// selection, colour or lighting cancels the render in progress.
struct GpuWorker {
    slot: Arc<(Mutex<GpuSlot>, Condvar)>,
    done: mpsc::Receiver<PhotoResult>,
    running: Option<PhotoKey>,
}

impl GpuWorker {
    fn new(
        catalog: Arc<Catalog>,
        ctx: egui::Context,
        device: wgpu::Device,
        queue: wgpu::Queue,
    ) -> Self {
        let slot = Arc::new((Mutex::new(GpuSlot::default()), Condvar::new()));
        let (tx, done) = mpsc::channel();
        let shared = slot.clone();
        let _ = std::thread::Builder::new()
            .name("library-optical".into())
            .spawn(move || {
                let mut tracer = None;
                loop {
                    let (key, cancel) = {
                        let mut s = shared.0.lock().unwrap_or_else(|p| p.into_inner());
                        loop {
                            if s.stop {
                                return;
                            }
                            if let Some(key) = s.next.take() {
                                let cancel = Arc::new(AtomicBool::new(false));
                                s.cancel = Some(cancel.clone());
                                break (key, cancel);
                            }
                            s = shared.1.wait(s).unwrap_or_else(|p| p.into_inner());
                        }
                    };
                    let tracer =
                        tracer.get_or_insert_with(|| Tracer::new(device.clone(), queue.clone()));
                    let result = photo(tracer, &catalog, &key, &cancel);
                    if tx.send((key, result)).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                }
            });
        Self {
            slot,
            done,
            running: None,
        }
    }

    fn submit(&self, key: Option<PhotoKey>) {
        let mut s = self.slot.0.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(cancel) = s.cancel.take() {
            cancel.store(true, Ordering::Release);
        }
        s.next = key;
        drop(s);
        self.slot.1.notify_all();
    }
}

impl Drop for GpuWorker {
    fn drop(&mut self) {
        let mut s = self.slot.0.lock().unwrap_or_else(|p| p.into_inner());
        s.stop = true;
        if let Some(cancel) = s.cancel.take() {
            cancel.store(true, Ordering::Release);
        }
        drop(s);
        self.slot.1.notify_all();
    }
}

fn photo(
    tracer: &Tracer,
    catalog: &Catalog,
    key: &PhotoKey,
    cancel: &AtomicBool,
) -> Result<gemcraft::media::Frame, String> {
    let doc = catalog.open_design(&key.id)?;
    design_preview::optical_face_up(
        tracer,
        &doc,
        &key.optics,
        key.look,
        key.studio,
        PHOTO_PX,
        PHOTO_SAMPLES,
        cancel,
    )
}

impl Drop for Previews {
    fn drop(&mut self) {
        let mut queue = lock(&self.shared);
        queue.stop = true;
        queue.jobs.clear();
        drop(queue);
        self.shared.1.notify_all();
    }
}

fn work(
    shared: &(Mutex<Queue>, Condvar),
    catalog: &Catalog,
    tx: &mpsc::Sender<Done>,
    ctx: &egui::Context,
) {
    loop {
        let job = {
            let mut queue = lock(shared);
            loop {
                if queue.stop {
                    return;
                }
                if let Some(job) = queue.jobs.pop_front() {
                    queue.active.insert(job.clone());
                    break job;
                }
                queue = shared.1.wait(queue).unwrap_or_else(|p| p.into_inner());
            }
        };
        let result = catalog.open_design(&job.id).and_then(|doc| {
            let look = job.look.look(&doc);
            let frame = if job.size > 0 {
                Some(design_preview::face_up(&doc.solid, look, job.size, 2)?)
            } else {
                None
            };
            Ok((Arc::new(doc.solid), frame))
        });
        lock(shared).active.remove(&job);
        if tx.send(Done { job, result }).is_err() {
            return;
        }
        ctx.request_repaint();
    }
}

/// A solid, wide scroll bar with a bright handle: it never fades out, sits
/// at a fixed place, and stays easy to grab in a long list.
fn list_scroll_bar() -> egui::style::ScrollStyle {
    egui::style::ScrollStyle {
        bar_width: 10.0,
        handle_min_length: 36.0,
        foreground_color: true,
        ..egui::style::ScrollStyle::solid()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn library() -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "gemcraft-library-ui-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(root.join("designs")).unwrap();
        std::fs::copy(
            "assets/examples/Manual Square.gemcraft",
            root.join("designs/square.gemcraft"),
        )
        .unwrap();
        let entry = |id: &str, title: &str, design: Option<&str>| {
            serde_json::json!({
                "id": id, "title": title, "author": "", "author_last": "", "outline": "Square",
                "ri": [], "length_width": null, "gear": 96, "facets": null,
                "source_url": "", "source_asset_url": null, "references": [],
                "design": design, "status": if design.is_some() { "imported" } else { "missing_source" },
                "note": ""
            })
        };
        std::fs::write(
            root.join("catalog.json"),
            serde_json::to_vec(&[
                entry("square", "Test Square", Some("designs/square.gemcraft")),
                entry("missing", "Unavailable", None),
            ])
            .unwrap(),
        )
        .unwrap();
        root
    }

    fn frame(ctx: &egui::Context, view: &mut LibraryView) -> Option<PathBuf> {
        let mut result = None;
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1200.0, 900.0))),
                ..Default::default()
            },
            |ui| result = view.window(ui.ctx(), &OpticalSettings::default()),
        );
        output.textures_delta.clear();
        result
    }

    #[test]
    fn saved_folder_opens_by_default_and_missing_folder_is_reported() {
        let root = library();
        let mut view = LibraryView::default();
        view.open(Some(&root));
        assert_eq!(view.folder.as_deref(), Some(root.as_path()));
        assert!(view.catalog.is_some() && view.error.is_empty());
        assert!(view.remember.is_none(), "Only a user choice is re-saved");

        let gone = root.join("moved");
        let mut view = LibraryView::default();
        view.open(Some(&gone));
        assert!(
            view.error.contains("Saved library folder"),
            "{}",
            view.error
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn choosing_a_folder_loads_it_next_frame_and_remembers_it() {
        let first = library();
        let second = library();
        let ctx = egui::Context::default();
        // From an empty window (the rc.2 crash) and with a catalog already shown.
        let mut view = LibraryView::default();
        view.open(None);
        frame(&ctx, &mut view);
        for root in [&first, &second] {
            view.mode = Mode::Gallery;
            view.picked = Some(root.clone());
            frame(&ctx, &mut view);
            frame(&ctx, &mut view);
            assert_eq!(view.folder.as_deref(), Some(root.as_path()));
            assert!(view.previews.is_some() && view.error.is_empty());
            assert_eq!(view.remember.take().as_deref(), Some(root.as_path()));
        }
        // A folder without a catalog reports an error and is not remembered.
        view.picked = Some(first.join("designs"));
        frame(&ctx, &mut view);
        assert!(!view.error.is_empty() && view.remember.is_none());
        assert_eq!(view.folder.as_deref(), Some(second.as_path()));
        view.open = false;
        frame(&ctx, &mut view);
        drop(view);
        std::fs::remove_dir_all(first).unwrap();
        std::fs::remove_dir_all(second).unwrap();
    }

    #[test]
    fn gallery_traces_visible_stones_and_selection_gets_print_views() {
        let root = library();
        let ctx = egui::Context::default();
        let mut view = LibraryView::default();
        view.open(Some(&root));
        view.mode = Mode::Gallery;
        view.selected = Some("square".into());
        let ready = |view: &mut LibraryView| {
            let previews = view.previews.as_mut().unwrap();
            previews.cache.get("square").is_some_and(|c| {
                c.thumb.is_some() && c.large.is_some() && matches!(c.solid, Some(Ok(_)))
            })
        };
        for _ in 0..400 {
            assert!(frame(&ctx, &mut view).is_none());
            if ready(&mut view) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(
            ready(&mut view),
            "Thumbnail, large render and geometry load"
        );
        let red = [200, 40, 40];
        view.tint = red;
        let retinted = |view: &LibraryView| {
            let c = &view.previews.as_ref().unwrap().cache["square"];
            [&c.thumb, &c.large]
                .iter()
                .all(|t| t.as_ref().is_some_and(|(look, _)| look.tint == Some(red)))
        };
        for _ in 0..400 {
            frame(&ctx, &mut view);
            let c = &view.previews.as_ref().unwrap().cache["square"];
            assert!(
                c.large.is_some(),
                "The old render stays until its replacement"
            );
            if retinted(&view) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(retinted(&view), "A colour change re-renders visible stones");
        let previews = view.previews.as_ref().unwrap();
        assert!(
            !previews.cache.contains_key("missing") || previews.cache["missing"].solid.is_none(),
            "Records without a native design are never queued"
        );
        view.style = Style::PrintOut;
        frame(&ctx, &mut view);
        view.open = false;
        frame(&ctx, &mut view);
        assert!(
            lock(&view.previews.as_ref().unwrap().shared)
                .jobs
                .is_empty()
        );
        drop(view);
        std::fs::remove_dir_all(root).unwrap();
    }
}
