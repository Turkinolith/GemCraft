use crate::controls::RaisedUi;
use eframe::egui;
use gemcraft::{
    exports::{self, Artifact, Format},
    parametric::Document,
    persistence,
};
use std::path::{Path, PathBuf};

pub struct ExportView {
    pub open: bool,
    pub format: Format,
    pub path: String,
    pub filename_rect: Option<egui::Rect>,
    artifact: Option<Artifact>,
    source: Vec<u8>,
    replace: bool,
    replace_key: String,
    error: Option<String>,
    message: String,
    base_directory: Option<PathBuf>,
}
impl Default for ExportView {
    fn default() -> Self {
        Self {
            open: false,
            format: Format::Obj,
            path: String::new(),
            filename_rect: None,
            artifact: None,
            source: vec![],
            replace: false,
            replace_key: String::new(),
            error: None,
            message: String::new(),
            base_directory: crate::paths::output_dir(),
        }
    }
}
impl ExportView {
    fn destination(&self) -> Result<PathBuf, String> {
        if self.path.is_empty() {
            return Err("Choose a destination filename.".into());
        }
        let path = Path::new(&self.path);
        let path = if path.is_absolute() {
            path.to_path_buf()
        } else {
            self.base_directory
                .as_ref()
                .ok_or("Cannot locate the application folder; choose an absolute destination.")?
                .join(path)
        };
        exports::destination(&path, self.format)
    }
    pub fn open_from(&mut self, doc: &Document, ior: f64) {
        self.open = true;
        self.reconcile(doc, ior);
    }
    fn reconcile(&mut self, doc: &Document, ior: f64) {
        let mut key = persistence::encode(doc).unwrap_or_default();
        key.extend(format!("{:?}{ior:?}", self.format).bytes());
        if self.source == key {
            return;
        }
        self.source = key;
        self.replace = false;
        self.message =
            "Export preview refreshed from the committed stone. The pending cut is excluded."
                .into();
        match exports::encode(doc, self.format, ior) {
            Ok(a) => {
                self.artifact = Some(a);
                self.error = None;
            }
            Err(e) => {
                self.artifact = None;
                self.error = Some(e);
            }
        }
    }
    pub fn export_file(&mut self, doc: &Document, ior: f64) {
        self.reconcile(doc, ior);
        let Some(artifact) = &self.artifact else {
            return;
        };
        let current_key = format!("{:?}:{}", self.format, self.path);
        let replace = self.replace && self.replace_key == current_key;
        match self
            .destination()
            .and_then(|path| exports::write(&path, artifact, replace))
        {
            Ok(path) => {
                self.path = path.to_string_lossy().into_owned();
                self.message = format!(
                    "Exported {} ({} bytes). Native design, saved status and undo history are unchanged.",
                    path.display(),
                    artifact.bytes.len()
                );
                self.error = None;
                self.replace = false;
            }
            Err(e) => self.error = Some(e),
        }
    }
    pub fn window(&mut self, ctx: &egui::Context, doc: &Document, ior: f64) {
        if !self.open {
            return;
        }
        self.reconcile(doc, ior);
        let mut open = true;
        let mut close = false;
        let mut export = false;
        egui::Window::new("Export committed stone").id(egui::Id::new("export_stone")).open(&mut open).default_size([660.,525.]).min_width(540.).max_height((ctx.content_rect().height()-50.).max(300.)).show(ctx,|ui|{
   ui.spacing_mut().item_spacing.y=6.;
   ui.label("Export is a surface snapshot. Keep the .gemcraft file for editable design relationships.");
   egui::ComboBox::from_id_salt("export_format").selected_text(self.format.name()).show_ui(ui,|ui|{for format in Format::ALL{ui.selectable_value(&mut self.format,format,format.name());}});
   self.reconcile(doc,ior);
   egui::ScrollArea::vertical().max_height((ui.available_height()-145.).max(140.)).show(ui,|ui|{
    if let Some(a)=&self.artifact{
     ui.label(format!("{} faces · {} vertices · {} triangles · {:.3} mm³",a.report.faces,a.report.vertices,a.report.triangles,a.report.volume_mm3));
     ui.small(&a.report.coordinates);ui.separator();ui.label("Information not preserved");
     for loss in &a.report.losses{ui.label(loss);}
     if !a.report.notes.is_empty(){ui.separator();ui.label("Format notes");for note in &a.report.notes{ui.label(note);}}
    }
   });
   ui.label("File name");ui.horizontal(|ui|{
    self.filename_rect=Some(ui.add(egui::TextEdit::singleline(&mut self.path).desired_width((ui.available_width()-100.).max(250.))).rect);
    if ui.raised_button("Browse…").clicked(){
     let mut dialog=rfd::FileDialog::new().set_title("Export committed stone").add_filter(self.format.name(),&[self.format.extension()]).set_file_name(format!("{}.{}",file_stem(&doc.title),self.format.extension()));
     if let Some(parent)=self.destination().ok().and_then(|p|p.parent().map(Path::to_path_buf)).filter(|p|p.is_dir()).or_else(||self.base_directory.clone()){dialog=dialog.set_directory(parent);}
     if let Some(path)=dialog.save_file(){self.path=path.to_string_lossy().into_owned();}
    }
   });
   let key=format!("{:?}:{}",self.format,self.path);if key!=self.replace_key{self.replace=false;self.replace_key=key;}
   let destination=self.destination();
   if !self.path.is_empty()&&let Ok(path)=&destination{ui.small(format!("Destination: {}",path.display()));}
   let exists=destination.as_ref().is_ok_and(|p|p.exists());
   if exists{ui.checkbox(&mut self.replace,"Replace existing file (previous file becomes .bak)");}
   if let Some(error)=&self.error{ui.colored_label(crate::viewport::amber(),error);}
   if !self.path.is_empty()&&let Err(e)=&destination{ui.colored_label(crate::viewport::amber(),e);}
   ui.small(&self.message);
   ui.horizontal(|ui|{export=ui.add_enabled(self.artifact.is_some()&&destination.is_ok()&&(!exists||self.replace),crate::controls::RaisedButton::new("Export file")).clicked();if ui.raised_button("Cancel").clicked(){close=true;}});
  });
        if export {
            self.export_file(doc, ior);
        }
        self.open = open && !close;
    }
    pub fn diagnostics(&self) -> serde_json::Value {
        serde_json::json!({"open":self.open,"format":self.format,"path":self.path,"report":self.artifact.as_ref().map(|a|&a.report),"bytes":self.artifact.as_ref().map(|a|a.bytes.len()),"error":self.error,"message":self.message})
    }
}
pub fn file_stem(title: &str) -> String {
    let s = title
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .take(80)
        .collect::<String>()
        .trim_matches([' ', '.'])
        .to_string();
    if s.is_empty() { "Untitled".into() } else { s }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn source_format_and_ri_changes_refresh_artifacts_and_revoke_replacement() {
        let mut view = ExportView::default();
        let doc = gemcraft::optimizer::demo();
        view.open_from(&doc, 1.54);
        assert!(view.artifact.is_some());
        view.replace = true;
        view.format = Format::Gem;
        view.reconcile(&doc, 2.42);
        assert!(!view.replace);
        assert_eq!(view.artifact.as_ref().unwrap().report.format, Format::Gem);
        let mut a = doc.authoring();
        a.tiers[0].spec.offset = -100.;
        let invalid = Document::from_authoring(a).unwrap();
        view.reconcile(&invalid, 2.42);
        assert!(view.artifact.is_none() && view.error.is_some());
        view.reconcile(&doc, 2.42);
        assert!(view.artifact.is_some() && view.error.is_none());
        assert_eq!(file_stem("a/b"), "a_b");
        view.path = "stone".into();
        view.base_directory = Some(std::env::temp_dir());
        assert_eq!(
            view.destination().unwrap(),
            std::env::temp_dir().join("stone.gem")
        );
    }
}
