use crate::controls::RaisedUi;
use eframe::egui;
use gemcraft::datavue::{self, Collection};
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver},
};
#[derive(Default)]
pub struct DataVue {
    pub open: bool,
    pub folder: String,
    pub remember: Option<PathBuf>,
    query: String,
    filter: Option<String>,
    matches: Vec<usize>,
    selected: Option<usize>,
    collection: Option<Collection>,
    job: Option<Receiver<Result<Collection, String>>>,
    message: String,
}
impl DataVue {
    pub fn window(&mut self, ctx: &egui::Context) -> Option<(String, Vec<u8>)> {
        if !self.open {
            return None;
        }
        if let Some(rx) = &self.job {
            match rx.try_recv() {
                Ok(Ok(c)) => {
                    self.collection = Some(c);
                    self.filter = None;
                    self.job = None;
                    self.selected = None;
                    self.message.clear();
                }
                Ok(Err(e)) => {
                    self.message = e;
                    self.job = None;
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(60))
                }
                Err(_) => {
                    self.job = None;
                    self.message = "Collection scan stopped".into();
                }
            }
        }
        let mut open = true;
        let mut output = None;
        egui::Window::new("DataVue collection · read only").open(&mut open).default_width(760.).max_height(ctx.content_rect().height()-35.).show(ctx,|ui|{
   ui.horizontal(|ui|{ui.label("Folder");ui.add_enabled(self.job.is_none(),egui::TextEdit::singleline(&mut self.folder).desired_width(410.));if ui.add_enabled(self.job.is_none(),crate::controls::RaisedButton::new("Browse…")).clicked()&&let Some(p)=rfd::FileDialog::new().set_title("Folder containing DLIST.DBF").pick_folder(){self.folder=p.to_string_lossy().into_owned();}});
   if ui.add_enabled(self.job.is_none(),crate::controls::RaisedButton::new("Load collection")).clicked(){let p=PathBuf::from(self.folder.trim());if !p.is_absolute(){self.message="Choose an absolute collection folder path".into();}else{let(tx,rx)=mpsc::channel();self.job=Some(rx);std::thread::spawn(move||{let _=tx.send(datavue::open(&p));});}}
   if self.job.is_some(){ui.label("Reading collection index…");if ui.raised_button("Cancel scan").clicked(){self.job=None;}}
   ui.horizontal(|ui|{ui.label("Search all fields");ui.add(egui::TextEdit::singleline(&mut self.query).desired_width(430.).char_limit(128));});
   if let Some(c)=&self.collection{
    if ui.raised_button("Remember this collection folder").clicked(){self.remember=Some(c.root.clone());}
    if self.filter.as_deref()!=Some(self.query.as_str()){self.matches=c.entries.iter().enumerate().filter(|(_,e)|e.matches(&self.query)).map(|(i,_)|i).collect();self.filter=Some(self.query.clone());}
    let matches=&self.matches;ui.small(format!("{} matching designs · {}",matches.len(),c.root.display()));
    egui::ScrollArea::vertical().id_salt("dv_records").max_height((ctx.content_rect().height()-370.).max(100.)).show_rows(ui,24.,matches.len(),|ui,range|{for row in range{let i=matches[row];let e=&c.entries[i];if ui.selectable_label(self.selected==Some(i),format!("{}   {}{}",e.code,e.title,if e.member.is_none(){"   [design unavailable]"}else{""})).clicked(){self.selected=Some(i);}}});
    if let Some(e)=self.selected.and_then(|i|c.entries.get(i)){ui.separator();ui.strong(format!("{} · {}",e.code,e.title));egui::ScrollArea::vertical().id_salt("dv_details").max_height(90.).show(ui,|ui|{for(k,v)in&e.fields{if !v.is_empty(){ui.small(format!("{k}: {v}"));}}});
     if ui.add_enabled(e.member.is_some(),crate::controls::RaisedButton::new("Open in import review")).clicked(){let m=e.member.as_ref().unwrap();match datavue::read(m){Ok(b)=>output=Some((format!("{} - {}",e.code,m.filename),b)),Err(e)=>self.message=e}}
    }
    egui::CollapsingHeader::new("Collection notes").show(ui,|ui|{egui::ScrollArea::vertical().id_salt("dv_notes").max_height(80.).show(ui,|ui|{for n in &c.notes{ui.small(n);}});});
   }
   ui.colored_label(egui::Color32::YELLOW,&self.message);ui.small("Only linked ASC members can be opened. Missing designs and unsupported libraries remain listed. Opening uses the normal gear/import review and protects unsaved work; the collection is never written.");
  });
        self.open = open;
        output
    }
}
