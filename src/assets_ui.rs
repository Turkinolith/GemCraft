use crate::controls::RaisedUi;
use eframe::egui;
use gemcraft::{
    assets::{Library, Lighting, LightingMap, Material},
    optics::OpticalSettings,
};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
/// Which part of the library the window shows. Saved materials open from the
/// main Material strip; saved lighting opens from Render settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Section {
    #[default]
    Materials,
    Lighting,
}
pub struct Assets {
    pub open: bool,
    pub section: Section,
    pub shared_material: gemcraft::material::GemMaterial,
    pub applied_material: Option<gemcraft::material::GemMaterial>,
    pub library: Library,
    pub path: String,
    name: String,
    light_name: String,
    selected: usize,
    selected_light: usize,
    replace: bool,
    replace_key: String,
    message: String,
    folder: Option<PathBuf>,
    loaded: bool,
}
impl Default for Assets {
    fn default() -> Self {
        let folder = crate::paths::data_dir();
        let path = folder
            .as_ref()
            .map(|p| p.join("assets.json").to_string_lossy().into_owned())
            .unwrap_or_default();
        Self {
            open: false,
            section: Section::Materials,
            shared_material: Default::default(),
            applied_material: None,
            // Saved materials start empty; the Material strip holds the sourced presets.
            library: Library::default(),
            path,
            name: "My material".into(),
            light_name: "My lighting".into(),
            selected: 0,
            selected_light: 0,
            replace: false,
            replace_key: String::new(),
            message: String::new(),
            folder,
            loaded: false,
        }
    }
}
impl Assets {
    pub fn show(&mut self, section: Section) {
        self.section = section;
        self.open = true;
    }
    pub fn set_folder(&mut self, folder: Option<PathBuf>) {
        if let Some(folder) = folder {
            self.path = folder.join("assets.json").to_string_lossy().into_owned();
            self.folder = Some(folder);
        }
    }
    fn load(&mut self) -> Result<(), String> {
        let path = Path::new(&self.path);
        if !path.is_absolute() {
            return Err(
                "Use an absolute library path; no current-directory fallback is used.".into(),
            );
        }
        let bytes = read_bounded(path, 32 * 1024 * 1024)?;
        self.library = if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("xml"))
        {
            Library::legacy_xml(&bytes)?
        } else {
            Library::decode(&bytes)?
        };
        self.selected = 0;
        self.selected_light = 0;
        self.replace = false;
        self.message = format!(
            "Loaded {} materials and {} lighting profiles. Apply a selection explicitly.",
            self.library.materials.len(),
            self.library.lighting.len()
        );
        Ok(())
    }
    pub fn window(&mut self, ctx: &egui::Context, settings: &mut OpticalSettings) {
        if !self.open {
            return;
        }
        if !self.loaded {
            self.loaded = true;
            if Path::new(&self.path).is_file()
                && let Err(e) = self.load()
            {
                self.message = e;
            }
        }
        let mut open = true;
        let mut message = None;
        let section = self.section;
        let title = match section {
            Section::Materials => "Saved materials",
            Section::Lighting => "Saved lighting",
        };
        egui::Window::new(title).id(egui::Id::new("materials_and_lighting_library")).open(&mut open).default_size([680.,600.]).max_height(ctx.content_rect().height()-40.).show(ctx,|ui|{
            egui::ScrollArea::vertical().show(ui,|ui|{
                if section == Section::Materials {
                ui.small("Applying a saved material sets the main Material strip, which every render, tool and calculation uses.");
                ui.strong("Materials");egui::ComboBox::from_id_salt("saved_material").selected_text(self.library.materials.get(self.selected).map(|m|m.name.as_str()).unwrap_or("No saved materials")).show_ui(ui,|ui|{for(i,m)in self.library.materials.iter().enumerate(){ui.selectable_value(&mut self.selected,i,format!("{} · {:.3}",m.name,m.ri));}});
                if ui.add_enabled(self.selected<self.library.materials.len(),crate::controls::RaisedButton::new("Apply material")).clicked(){self.applied_material=Some(self.library.materials[self.selected].shared());self.message="Applied the shared stone material, including specific gravity when available. Light and geometry unchanged.".into();}
                ui.horizontal(|ui|{ui.label("New name");ui.add(egui::TextEdit::singleline(&mut self.name).char_limit(128));if ui.raised_button("Add current material").clicked(){if self.name.trim().is_empty()||self.name.trim().len()>128||self.name.chars().any(char::is_control)||self.library.materials.len()>=256{self.message="Use a nonempty name; at most 256 materials.".into();}else if self.library.materials.iter().any(|m|m.name==self.name.trim()){self.message="That name already exists; choose a new name.".into();}else{self.library.materials.push(Material{name:self.name.trim().into(),ri:settings.ior,dispersion_bg:settings.dispersion_bg,specific_gravity:self.shared_material.specific_gravity,custom_sg:self.shared_material.custom_sg,color:settings.stone_color_srgb,source_fields:Default::default()});self.selected=self.library.materials.len()-1;}}});
                ui.small("Material profiles include B–G dispersion. Legacy values are used as B–G approximations; a legacy zero stays zero. Legacy clarity/density remain metadata; physical specific gravity comes from the sourced catalog or a saved custom specific gravity.").on_hover_text(crate::terms::DISPERSION);ui.separator();
                } else {
                ui.small("Lighting is shared by every render, preview and export. The quick presets are at the top of Render settings and under the gem render.");
                ui.strong("Lighting");egui::ComboBox::from_id_salt("saved_lighting").selected_text(self.library.lighting.get(self.selected_light).map(|m|m.name.as_str()).unwrap_or("No saved lighting")).show_ui(ui,|ui|{for(i,m)in self.library.lighting.iter().enumerate(){ui.selectable_value(&mut self.selected_light,i,&m.name);}});
                ui.horizontal(|ui|{if ui.add_enabled(self.selected_light<self.library.lighting.len(),crate::controls::RaisedButton::new("Apply lighting")).clicked(){self.library.lighting[self.selected_light].apply(settings);self.message="Applied lighting only. Material, SG and geometry unchanged.".into();}
if ui.raised_button("Use studio light").clicked(){crate::optical_ui::LightingPreset::Studio.apply(settings);}});
                if ui.raised_button("Load PNG light map…").clicked()&&let Some(path)=rfd::FileDialog::new().add_filter("256 x 256 PNG",&["png"]).pick_file(){message=Some(read_bounded(&path,32*1024*1024).and_then(|b|LightingMap::from_png(path.file_stem().unwrap_or_default().to_string_lossy().chars().take(128).collect(),&b)).map(|map|{let name=map.name.clone();settings.environment=Some(Arc::new(map));format!("Using light map {name}. Save a lighting profile to retain it.")}));}
                ui.small(settings.environment.as_ref().map(|m|format!("Map: {}",m.name)).unwrap_or_else(||"Fixed studio lamp".into()));
                ui.small("Light maps: 256 x 256 PNG, centered circular hemisphere. RGB 128 is normal white; brighter pixels add highlights. Azimuth/elevation orient the map; color/intensity remain active.");
                ui.horizontal(|ui|{ui.label("New name");ui.add(egui::TextEdit::singleline(&mut self.light_name).char_limit(128));if ui.raised_button("Add current lighting").clicked(){if self.light_name.trim().is_empty()||self.light_name.trim().len()>128||self.light_name.chars().any(char::is_control)||self.library.lighting.len()>=64{self.message="Use a nonempty name; at most 64 lighting profiles.".into();}else if self.library.lighting.iter().any(|m|m.name==self.light_name.trim()){self.message="That lighting name already exists; choose a new name.".into();}else{self.library.lighting.push(Lighting::from_settings(self.light_name.trim().into(),settings));self.selected_light=self.library.lighting.len()-1;}}});ui.separator();
                }
                ui.strong("Portable library file");ui.add(egui::TextEdit::singleline(&mut self.path).desired_width(ui.available_width()));
                if self.replace_key!=self.path{self.replace=false;self.replace_key=self.path.clone();}
                ui.horizontal(|ui|{if ui.raised_button("Load library").clicked(){message=Some(self.load().map(|_|self.message.clone()));}
if ui.raised_button("Choose library…").clicked()&&let Some(p)=rfd::FileDialog::new().add_filter("Asset libraries",&["json","xml"]).pick_file(){self.path=p.to_string_lossy().into_owned();message=Some(self.load().map(|_|self.message.clone()));}});
                if Path::new(&self.path).exists(){ui.checkbox(&mut self.replace,"Replace existing library (keep .bak)");}
                if ui.raised_button("Save library").clicked(){let path=Path::new(&self.path);message=Some((||{if !path.is_absolute(){return Err("Use an absolute library path; no current-directory fallback is used.".into());}
if path.extension().is_none_or(|e|!e.eq_ignore_ascii_case("json")){return Err("Save the portable library as .json; XML is import-only.".into());}
if path.parent()==self.folder.as_deref(){std::fs::create_dir_all(path.parent().unwrap()).map_err(|e|e.to_string())?;}self.library.write(path,self.replace)?;self.replace=false;Ok(format!("Saved {}. Profiles are available offline next launch.",path.display()))})());}
                ui.label(&self.message);ui.small("Library writes are explicit. An unwritable folder reports an error; no profile-directory fallback is used.");
            });
        });
        if let Some(m) = message {
            self.message = m.unwrap_or_else(|e| e);
        }
        self.open = open;
    }
}
fn read_bounded(path: &Path, limit: u64) -> Result<Vec<u8>, String> {
    gemcraft::file_access::read_path(path, limit, "Asset file is too large.")
}
