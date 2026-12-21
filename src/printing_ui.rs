use crate::controls::RaisedUi;
use eframe::egui;
use gemcraft::{
    parametric::Document,
    persistence,
    printing::{self, Artifact, Layout, Options},
};
use std::path::{Path, PathBuf};

pub struct PrintView {
    pub open: bool,
    pub layout: Layout,
    pub abbreviated_annotations: bool,
    pub sizer: bool,
    pub path: String,
    pub filename_rect: Option<egui::Rect>,
    artifact: Option<Artifact>,
    source: Vec<u8>,
    replace: bool,
    replace_key: String,
    error: Option<String>,
    message: String,
    base_directory: Option<PathBuf>,
    last_pdf: Option<PathBuf>,
}
impl Default for PrintView {
    fn default() -> Self {
        Self {
            open: false,
            layout: Layout::Modern,
            abbreviated_annotations: false,
            sizer: false,
            path: String::new(),
            filename_rect: None,
            artifact: None,
            source: vec![],
            replace: false,
            replace_key: String::new(),
            error: None,
            message: String::new(),
            base_directory: crate::paths::output_dir(),
            last_pdf: None,
        }
    }
}
impl PrintView {
    fn destination(&self) -> Result<PathBuf, String> {
        if self.path.trim().is_empty() {
            return Err("Choose a PDF filename.".into());
        }
        let p = Path::new(&self.path);
        let path = if p.is_absolute() {
            p.to_path_buf()
        } else {
            self.base_directory
                .as_ref()
                .ok_or("Cannot locate the app folder; choose an absolute destination.")?
                .join(p)
        };
        printing::destination(&path)
    }
    pub fn open_from(&mut self, doc: &Document, ior: f64, decimals: usize, layout: Layout) {
        self.open = true;
        self.sizer = false;
        self.layout = layout;
        self.reconcile(doc, ior, decimals);
    }
    fn reconcile(&mut self, doc: &Document, ior: f64, decimals: usize) {
        let mut key = persistence::encode(doc).unwrap_or_default();
        key.extend(
            format!(
                "{:?}{ior:?}{decimals}{}{}",
                self.layout, self.abbreviated_annotations, self.sizer
            )
            .bytes(),
        );
        if key == self.source {
            return;
        }
        self.source = key;
        self.last_pdf = None;
        self.replace = false;
        self.message = "Sheet uses the committed design. Pending cuts are excluded.".into();
        let result = if self.sizer {
            printing::size_chart(doc)
        } else {
            printing::encode(
                doc,
                Options {
                    layout: self.layout,
                    ior,
                    angle_decimals: decimals,
                    abbreviated_annotations: self.abbreviated_annotations,
                },
            )
        };
        match result {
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
    fn save_pdf(&mut self, doc: &Document, ior: f64, decimals: usize) {
        self.reconcile(doc, ior, decimals);
        if let Some(artifact) = &self.artifact {
            match self.destination().and_then(|p| {
                printing::write(&p, artifact, self.replace && self.replace_key == self.path)
            }) {
                Ok(path) => {
                    self.last_pdf = Some(path.clone());
                    self.path = path.to_string_lossy().into_owned();
                    self.message = format!(
                        "Created {} ({} pages). Open it in your PDF viewer to review or print. Native design and undo history are unchanged.",
                        path.display(),
                        artifact.report.pages
                    );
                    self.error = None;
                    self.replace = false;
                }
                Err(e) => self.error = Some(e),
            }
        }
    }
    pub fn window(&mut self, ctx: &egui::Context, doc: &Document, ior: f64, decimals: usize) {
        if !self.open {
            return;
        }
        self.reconcile(doc, ior, decimals);
        let (mut open, mut close, mut save) = (true, false, false);
        egui::Window::new("Print cutting sheet to PDF").id(egui::Id::new("print_cutting_sheet")).open(&mut open).default_size([660.,510.]).min_width(540.).max_height((ctx.content_rect().height()-50.).max(300.)).show(ctx,|ui|{
            ui.checkbox(&mut self.sizer,"Actual-size sizing chart (millimeters)");
            if !self.sizer {ui.label("US Letter cutting instructions and four vector diagrams. Choose a layout, then create a PDF.");
            ui.horizontal(|ui|{ui.selectable_value(&mut self.layout,Layout::Modern,"Modern");ui.selectable_value(&mut self.layout,Layout::Classic,"Classic");});self.reconcile(doc,ior,decimals);
            ui.checkbox(&mut self.abbreviated_annotations,"Abbreviate facet annotations").on_hover_text("Crown 4 becomes C4; Pavilion 2 becomes P2 in diagrams and the cutting table. Custom names stay unchanged.");
            }else{ui.label("Exact millimeter crown/front outlines on US Letter; print at Actual size/100%.");}self.reconcile(doc,ior,decimals);
            egui::ScrollArea::vertical().max_height((ui.available_height()-170.).max(100.)).show(ui,|ui|{
                if let Some(a)=&self.artifact{ui.label(format!("{} {} · {} tiers · {} visible faces",a.report.pages,if a.report.pages==1{"page"}else{"pages"},a.report.tiers,a.report.faces));ui.separator();for note in a.report.notes.iter().take(2).chain(a.report.notes.iter().skip(3)){ui.label(note);}}
                if !self.sizer{ui.label("Modern prints an authored refractive-index range when provided. Classic prints the active material refractive index. Long notes continue onto numbered pages with repeated instruction headings.");}
            });
            ui.label("PDF file name");
            ui.horizontal(|ui| {
                self.filename_rect = Some(ui.add(egui::TextEdit::singleline(&mut self.path).desired_width((ui.available_width()-100.).max(250.))).rect);
                if ui.raised_button("Browse…").clicked() {
                    let mut dialog = rfd::FileDialog::new().set_title("Create cutting sheet PDF").add_filter("PDF",&["pdf"]).set_file_name(format!("{}.pdf",crate::exports_ui::file_stem(&doc.title)));
                    if let Some(dir) = self.destination().ok().and_then(|p|p.parent().map(Path::to_path_buf)).filter(|p|p.is_dir()).or_else(||self.base_directory.clone()) {
                        dialog=dialog.set_directory(dir);
                    }
                    if let Some(p)=dialog.save_file() {
                        self.path=p.to_string_lossy().into_owned();
                    }
                }
            });
            if self.path!=self.replace_key{self.replace=false;self.replace_key=self.path.clone();}
            let destination=self.destination();if !self.path.is_empty()&&let Ok(p)=&destination{ui.small(format!("Destination: {}",p.display()));}
            let exists=destination.as_ref().is_ok_and(|p|p.exists());if exists{ui.checkbox(&mut self.replace,"Replace existing file (previous file becomes .bak)");}
            if let Some(e)=&self.error{ui.colored_label(crate::viewport::amber(),e);}
            if !self.path.is_empty()&&let Err(e)=&destination{ui.colored_label(crate::viewport::amber(),e);}
            ui.small(&self.message);
            ui.horizontal(|ui|{save=ui.add_enabled(self.artifact.is_some()&&destination.is_ok()&&(!exists||self.replace),crate::controls::RaisedButton::new("Create PDF")).clicked();if ui.raised_button("Cancel").clicked(){close=true;}});
            if let Some(path)=&self.last_pdf && path.to_string_lossy()==self.path && ui.raised_button("Open created PDF").clicked() && let Err(e)=open_pdf(path) {
                self.error=Some(e);
            }
        });
        if save {
            self.save_pdf(doc, ior, decimals);
        }
        self.open = open && !close;
    }
    pub fn diagnostics(&self) -> serde_json::Value {
        serde_json::json!({"open":self.open,"layout":self.layout,"abbreviated_annotations":self.abbreviated_annotations,"path":self.path,"report":self.artifact.as_ref().map(|a|&a.report),"bytes":self.artifact.as_ref().map(|a|a.bytes.len()),"error":self.error,"message":self.message})
    }
}
fn open_pdf(path: &Path) -> Result<(), String> {
    open_local_file(path)
}

#[cfg(windows)]
pub(crate) fn open_local_file(path: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    let wide = path
        .as_os_str()
        .encode_wide()
        .chain([0])
        .collect::<Vec<_>>();
    let verb = "open".encode_utf16().chain([0]).collect::<Vec<_>>();
    // User-activated system association; never invoked automatically after creating a PDF.
    let result = unsafe {
        windows_sys::Win32::UI::Shell::ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            wide.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
        )
    } as isize;
    if result <= 32 {
        Err(format!(
            "Windows could not open this file (code {result}). It is available at {}.",
            path.display()
        ))
    } else {
        Ok(())
    }
}
#[cfg(not(windows))]
pub(crate) fn open_local_file(path: &Path) -> Result<(), String> {
    // The desktop's own opener; the path is one argument, never a shell command.
    let opener = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(opener)
        .arg(path)
        .spawn()
        .map(drop)
        .map_err(|e| {
            format!(
                "Could not open this file ({e}). It is available at {}.",
                path.display()
            )
        })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn refreshes_invalidate_replacement_and_invalid_geometry_clears_sheet() {
        let mut v = PrintView::default();
        let d = gemcraft::optimizer::demo();
        v.open_from(&d, 1.54, 2, Layout::Modern);
        assert!(v.artifact.is_some());
        let full = v.artifact.as_ref().unwrap().bytes.clone();
        v.replace = true;
        v.last_pdf = Some(PathBuf::from("old.pdf"));
        v.abbreviated_annotations = true;
        v.reconcile(&d, 1.54, 2);
        assert!(!v.replace && v.last_pdf.is_none());
        assert!(v.artifact.as_ref().unwrap().report.abbreviated_annotations);
        assert_ne!(v.artifact.as_ref().unwrap().bytes, full);
        v.replace = true;
        v.layout = Layout::Classic;
        v.reconcile(&d, 2.42, 3);
        assert!(!v.replace);
        let mut a = d.authoring();
        a.tiers[0].spec.offset = -100.;
        v.reconcile(&Document::from_authoring(a).unwrap(), 1.54, 2);
        assert!(v.artifact.is_none() && v.error.is_some());
        v.reconcile(&d, 1.54, 2);
        assert!(v.artifact.is_some());
        v.path = "test".into();
        v.base_directory = Some(std::env::temp_dir());
        assert_eq!(
            v.destination().unwrap(),
            std::env::temp_dir().join("test.pdf")
        );
    }
}
