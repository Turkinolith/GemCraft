//! Offline vector cutting sheets. Coordinates are points on US Letter, never machine scale.
use crate::{
    geometry::{Side, Vec3},
    parametric::Document,
    size_yield::Measurements,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fmt::Write as _,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Layout {
    #[default]
    Modern,
    Classic,
}
impl Layout {
    pub fn name(self) -> &'static str {
        match self {
            Self::Modern => "Modern",
            Self::Classic => "Classic",
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub layout: Layout,
    pub ior: f64,
    pub angle_decimals: usize,
    pub abbreviated_annotations: bool,
}
#[derive(Clone, Debug, Serialize)]
pub struct Report {
    pub layout: Layout,
    pub abbreviated_annotations: bool,
    pub pages: usize,
    pub tiers: usize,
    pub faces: usize,
    pub notes: Vec<String>,
}
pub struct Artifact {
    pub bytes: Vec<u8>,
    pub report: Report,
}
const M: f64 = 36.;
const RIGHT: f64 = 576.;
const BOTTOM: f64 = 704.;
const EXTRA: &str = "€\u{0081}‚ƒ„…†‡ˆ‰Š‹Œ\u{008d}Ž\u{008f}\u{0090}‘’“”•--˜™š›œ\u{009d}žŸ";
/// Abbreviate standard numbered tiers only; custom names retain their meaning.
fn facet_annotation(name: &str, abbreviated: bool) -> String {
    if abbreviated {
        for (prefix, short) in [("Crown", "C"), ("Pavilion", "P")] {
            if name
                .get(..prefix.len())
                .is_some_and(|s| s.eq_ignore_ascii_case(prefix))
            {
                let number = name[prefix.len()..].trim();
                if !number.is_empty() && number.bytes().all(|c| c.is_ascii_digit()) {
                    return format!("{short}{number}");
                }
            }
        }
    }
    name.into()
}
fn encoded(s: &str) -> Vec<u8> {
    s.chars()
        .map(|c| match c {
            '\u{2010}'..='\u{2015}' | '\u{2212}' => b'-',
            '\t' | '\n' | '\r' => b' ',
            c if c.is_control() => b'?',
            c if (c as u32) <= 255 && !(0x80..=0x9f).contains(&(c as u32)) => c as u8,
            c => EXTRA
                .chars()
                .position(|x| x == c)
                .map_or(b'?', |i| 128 + i as u8),
        })
        .collect()
}
// AFM metrics for the PDF standard Helvetica family, generated once by scripts/pdf_font_metrics.py.
include!("printing_metrics.rs");
fn width(s: &str, size: f64, bold: bool) -> f64 {
    encoded(s).iter().map(|b| if bold { BOLD[*b as usize] } else { REGULAR[*b as usize] } as f64).sum::<f64>() * size / 1000.
}
fn wrap(s: &str, max: f64, size: f64, bold: bool) -> Vec<String> {
    let mut lines = vec![];
    for paragraph in s.split('\n') {
        let mut line = String::new();
        for word in paragraph.split_whitespace() {
            if !line.is_empty() && width(&format!("{line} {word}"), size, bold) > max {
                lines.push(std::mem::take(&mut line));
            }
            for c in word.chars() {
                if !line.is_empty() && width(&format!("{line}{c}"), size, bold) > max {
                    lines.push(std::mem::take(&mut line));
                }
                line.push(c);
            }
            line.push(' ');
        }
        lines.push(line.trim_end().to_string());
    }
    lines
}
#[derive(Default)]
struct Page {
    commands: String,
}
impl Page {
    fn text(&mut self, x: f64, y: f64, size: f64, bold: bool, s: &str) {
        let hex = encoded(s)
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect::<String>();
        writeln!(
            self.commands,
            "BT /{} {size:.2} Tf 0 g 1 0 0 1 {x:.3} {:.3} Tm <{hex}> Tj ET",
            if bold { "F2" } else { "F1" },
            792. - y
        )
        .unwrap();
    }
    fn line(&mut self, x: f64, y: f64, a: f64, b: f64, w: f64) {
        writeln!(
            self.commands,
            "0 G {w:.2} w {x:.3} {:.3} m {a:.3} {:.3} l S",
            792. - y,
            792. - b
        )
        .unwrap();
    }
    fn center(&mut self, x: f64, y: f64, size: f64, bold: bool, s: &str) {
        self.text(x - width(s, size, bold) / 2., y, size, bold, s);
    }
}
struct Sheet {
    pages: Vec<Page>,
    y: f64,
    title: String,
}
impl Sheet {
    fn page(&mut self) -> &mut Page {
        self.pages.last_mut().unwrap()
    }
    fn new_page(&mut self) -> Result<(), String> {
        if self.pages.len() >= 256 {
            return Err("PDF exceeds 256 pages; shorten the design notes or instructions.".into());
        }
        let mut p = Page::default();
        let title = wrap(&self.title, 460., 10., true)
            .first()
            .cloned()
            .unwrap_or_default();
        p.text(M, 42., 10., true, &format!("{title} - continued"));
        p.line(M, 50., RIGHT, 50., 0.8);
        self.pages.push(p);
        self.y = 70.;
        Ok(())
    }
    fn need(&mut self, h: f64) -> Result<bool, String> {
        if self.y + h > BOTTOM {
            self.new_page()?;
            Ok(true)
        } else {
            Ok(false)
        }
    }
    fn heading(&mut self, s: &str) -> Result<(), String> {
        self.need(44.)?;
        let y = self.y;
        self.page().text(M, y, 11., true, s);
        self.page().line(M, y + 5., RIGHT, y + 5., 1.2);
        self.y += 22.;
        Ok(())
    }
    fn paragraph(&mut self, s: &str) -> Result<(), String> {
        for line in wrap(s, RIGHT - M, 9., false) {
            self.need(12.)?;
            let y = self.y;
            self.page().text(M, y, 9., false, &line);
            self.y += 12.;
        }
        self.y += 5.;
        Ok(())
    }
    fn table_header(&mut self, side: &str) -> Result<(), String> {
        self.need(60.)?;
        self.heading(&format!("{side} - cutting instructions"))?;
        let y = self.y;
        for (x, s) in [
            (M, "Tier"),
            (118., "Angle"),
            (185., "Index / gear"),
            (380., "Notes"),
        ] {
            self.page().text(x, y, 8., true, s);
        }
        self.page().line(M, y + 5., RIGHT, y + 5., 0.5);
        self.y += 19.;
        Ok(())
    }
}
/// Print-out projection for view 0 Crown, 1 Side, 2 Front, 3 Pavilion:
/// horizontal axis, vertical axis, viewing normal (faces drawn when n·normal > 0), label.
pub fn view_axes(view: usize) -> (Vec3, Vec3, Vec3, &'static str) {
    match view {
        0 => (
            Vec3::new(1., 0., 0.),
            Vec3::new(0., 1., 0.),
            Vec3::new(0., 0., 1.),
            "Crown",
        ),
        1 => (
            Vec3::new(0., 1., 0.),
            Vec3::new(0., 0., 1.),
            Vec3::new(1., 0., 0.),
            "Side",
        ),
        2 => (
            Vec3::new(1., 0., 0.),
            Vec3::new(0., 0., 1.),
            Vec3::new(0., -1., 0.),
            "Front",
        ),
        _ => (
            Vec3::new(-1., 0., 0.),
            Vec3::new(0., 1., 0.),
            Vec3::new(0., 0., -1.),
            "Pavilion",
        ),
    }
}

fn diagram(p: &mut Page, doc: &Document, frame: [f64; 4], view: usize, abbreviated: bool) {
    let [x, y, w, h] = frame;
    let (u, v, n, label) = view_axes(view);
    p.center(x + w / 2., y + 9., 9., true, label);
    let vertices = doc.solid.vertices();
    let min_u = vertices
        .iter()
        .map(|a| a.dot(u))
        .fold(f64::INFINITY, f64::min);
    let max_u = vertices
        .iter()
        .map(|a| a.dot(u))
        .fold(f64::NEG_INFINITY, f64::max);
    let min_v = vertices
        .iter()
        .map(|a| a.dot(v))
        .fold(f64::INFINITY, f64::min);
    let max_v = vertices
        .iter()
        .map(|a| a.dot(v))
        .fold(f64::NEG_INFINITY, f64::max);
    let scale = ((w - 38.) / (max_u - min_u)).min((h - 44.) / (max_v - min_v));
    let point = |a: Vec3| {
        (
            x + w / 2. + (a.dot(u) - (min_u + max_u) / 2.) * scale,
            y + h / 2. + 4. - (a.dot(v) - (min_v + max_v) / 2.) * scale,
        )
    };
    for face in doc.solid.faces.iter().filter(|f| f.normal.dot(n) > 1e-8) {
        for (a, b) in face
            .vertices
            .iter()
            .zip(face.vertices.iter().cycle().skip(1))
            .take(face.vertices.len())
        {
            let (a, b) = (point(*a), point(*b));
            p.line(a.0, a.1, b.0, b.1, 0.45);
        }
        if let Some(tier) = face.tier {
            let center = face
                .vertices
                .iter()
                .copied()
                .fold(Vec3::default(), |a, b| a + b)
                / face.vertices.len() as f64;
            let (cx, cy) = point(center);
            let name = facet_annotation(&doc.tiers[tier].name, abbreviated);
            let half_width = width(&name, 5.0, false) * 0.5 + 0.75;
            let bounds = [
                (cx - half_width, cy - 3.0),
                (cx + half_width, cy - 3.0),
                (cx - half_width, cy + 3.0),
                (cx + half_width, cy + 3.0),
            ];
            let projected: Vec<_> = face.vertices.iter().copied().map(point).collect();
            if name.chars().count() <= 8
                && bounds
                    .iter()
                    .all(|&corner| inside_polygon(&projected, corner))
            {
                p.center(cx, cy + 2., 5., false, &name);
            }
        }
    }
    p.center(
        x + w / 2.,
        y + h - 3.,
        7.,
        false,
        &format!(
            "{:.2} x {:.2} mm",
            (max_u - min_u) * 5.,
            (max_v - min_v) * 5.
        ),
    );
    if view == 0 {
        // Major gear positions follow the same XY/azimuth convention as the editor.
        for i in 0..8 {
            let tooth = i * doc.gear / 8;
            let a = tooth as f64 / doc.gear as f64 * std::f64::consts::TAU;
            let rx = (max_u - min_u) * scale / 2. + 9.;
            let ry = (max_v - min_v) * scale / 2. + 7.;
            let radius = 1. / (a.sin().abs() / rx).max(a.cos().abs() / ry);
            let cx = x + w / 2. + a.sin() * radius;
            let cy = y + h / 2. + 4. - a.cos() * radius;
            p.center(
                cx,
                cy,
                6.,
                false,
                &format!("{}", if tooth == 0 { doc.gear } else { tooth }),
            );
        }
    }
}

fn inside_polygon(polygon: &[(f64, f64)], point: (f64, f64)) -> bool {
    let mut winding = 0.0;
    for (&a, &b) in polygon.iter().zip(polygon.iter().cycle().skip(1)) {
        let cross = (b.0 - a.0) * (point.1 - a.1) - (b.1 - a.1) * (point.0 - a.0);
        if cross.abs() > 1e-8 {
            if winding != 0.0 && winding != cross.signum() {
                return false;
            }
            winding = cross.signum();
        }
    }
    winding != 0.0
}

fn headers(doc: &Document) -> String {
    if doc.metadata.headers.iter().any(|s| !s.is_empty()) {
        doc.metadata.headers.join("\n")
    } else {
        [doc.metadata.author.as_str(), doc.metadata.date.as_str()]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" - ")
    }
}
fn metric_summary(doc: &Document, m: &Measurements, o: Options) -> Vec<String> {
    let r = m.ratios();
    let opt = |v: Option<f64>| v.map_or_else(|| "unavailable".into(), |v| format!("{v:.3}"));
    let mut lines = vec![
        format!(
            "{} facets / {} authored tiers",
            doc.solid.faces.len(),
            doc.tiers.len()
        ),
        format!(
            "L {:.3} / W {:.3} / H {:.3} mm",
            m.length, m.width, m.height
        ),
        format!("Volume {:.3} mm3", m.volume),
        format!("L/W {:.3}   T/W {}", r.length_width, opt(r.table_length)),
        format!("P/W {}   C/W {}", opt(r.pavilion_width), opt(r.crown_width)),
        format!("H/W {:.3}   P/C {}", r.height_width, opt(r.pavilion_crown)),
        format!(
            "V/W^3 {:.3}   U/W {}",
            r.volume_width_cubed,
            opt(r.table_width)
        ),
        format!("Index gear {}", doc.gear),
    ];
    let symmetries = doc
        .tiers
        .iter()
        .map(|t| t.spec.symmetry)
        .collect::<BTreeSet<_>>();
    if !symmetries.is_empty() {
        lines.push(format!(
            "Symmetry {}",
            symmetries
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(" / ")
        ));
    }
    if o.layout == Layout::Modern {
        for (label, test) in [("Pavilion", -1.), ("Girdle", 0.), ("Crown", 1.)] {
            let count = doc
                .solid
                .faces
                .iter()
                .filter(|f| {
                    if test == 0. {
                        f.normal.z.abs() < 1e-8
                    } else {
                        f.normal.z * test > 1e-8
                    }
                })
                .count();
            lines.push(format!("{label}: {count} visible facets"));
        }
    }
    if o.layout == Layout::Modern
        && let Some([a, b]) = doc.metadata.ri_range.filter(|[a, b]| a != b)
    {
        lines.push(format!("R.I. range {a:.2}-{b:.2}"));
    } else {
        lines.push(format!(
            "Angles for R.I. {:.*}",
            if o.layout == Layout::Classic { 3 } else { 2 },
            o.ior
        ));
    }
    if let Some([a, b]) = doc.metadata.size_range_mm.filter(|[a, b]| a != b) {
        lines.push(if a == 0. {
            format!("Size range <{b} mm")
        } else if b == 0. {
            format!("Size range >{a} mm")
        } else {
            format!("Size range {a}-{b} mm")
        });
    }
    lines
}
pub fn encode(doc: &Document, o: Options) -> Result<Artifact, String> {
    crate::persistence::encode(doc)?;
    if !(1.0001..=5.).contains(&o.ior) || !(2..=4).contains(&o.angle_decimals) {
        return Err("PDF needs RI 1.0001-5 and 2-4 angle decimals.".into());
    }
    let m = Measurements::from_document(doc)?;
    let mut notes=vec!["US Letter (612 x 792 pt). Diagrams fit their frames. Annotations that do not fit inside a facet are listed in the instruction table.".into(),"T/W and U/W use the table's length and width axes. Separate height ratios need a level-rim girdle.".into(),"PDF text uses standard Helvetica/Helvetica-Bold with Windows-1252 encoding; fonts are not embedded.".into()];
    if let Some(note) = &m.component_note {
        notes.push(note.clone());
    }
    notes.extend(doc.instruction_warnings());
    let mut unsupported = BTreeSet::new();
    for s in std::iter::once(&doc.title)
        .chain([
            &doc.metadata.author,
            &doc.metadata.date,
            &doc.metadata.shape,
            &doc.metadata.comments,
        ])
        .chain(doc.metadata.headers.iter())
        .chain(doc.metadata.footers.iter())
        .chain(doc.tiers.iter().flat_map(|t| [&t.name, &t.instructions]))
    {
        for c in s.chars() {
            if c != '?' && !c.is_whitespace() && encoded(&c.to_string()) == b"?" {
                unsupported.insert(c);
            }
        }
    }
    if !unsupported.is_empty() {
        notes.push(format!(
            "Unsupported PDF characters are replaced with '?': {}",
            unsupported
                .iter()
                .map(|c| format!("U+{:04X}", *c as u32))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    let title = if doc.title.trim().is_empty() {
        "Untitled"
    } else {
        &doc.title
    };
    let mut sheet = Sheet {
        pages: vec![Page::default()],
        y: 425.,
        title: title.into(),
    };
    let modern = o.layout == Layout::Modern;
    if modern {
        for (view, x, y) in [
            (0, 246., 40.),
            (1, 412., 40.),
            (2, 246., 225.),
            (3, 412., 225.),
        ] {
            diagram(
                sheet.page(),
                doc,
                [x, y, 164., 164.],
                view,
                o.abbreviated_annotations,
            );
        }
    } else {
        for (view, x, y) in [
            (0, 36., 36.),
            (1, 216., 36.),
            (3, 396., 36.),
            (2, 36., 222.),
        ] {
            diagram(
                sheet.page(),
                doc,
                [x, y, 180., 166.],
                view,
                o.abbreviated_annotations,
            );
        }
    }
    let (sx, mut sy, sw) = if modern {
        (M, 48., 194.)
    } else {
        (246., 225., 330.)
    };
    let mut title_size = if modern { 20. } else { 13. };
    while title_size > 10. && wrap(title, sw, title_size, true).len() > 2 {
        title_size -= 0.5;
    }
    for line in wrap(title, sw, title_size, true).iter().take(2) {
        sheet.page().text(sx, sy, title_size, true, line);
        sy += title_size + 3.;
    }
    // Full metadata is repeated in a flowing section, so long titles and headers never disappear.
    for line in wrap(&headers(doc), sw, 8., false)
        .iter()
        .take(if modern { 3 } else { 2 })
    {
        sheet.page().text(sx, sy, 8., false, line);
        sy += 10.;
    }
    sy += 5.;
    for line in metric_summary(doc, &m, o) {
        for line in wrap(&line, sw, 8., false) {
            sheet.page().text(sx, sy, 8., false, &line);
            sy += 10.;
        }
    }
    if sy > 405. {
        return Err("Summary exceeds the first-page diagram region.".into());
    }
    let mut side = "";
    for (_, tier) in doc.instruction_tiers() {
        let current = match tier.spec.side {
            Side::Crown => "Crown",
            Side::Pavilion => "Pavilion",
        };
        if current != side {
            sheet.table_header(current)?;
            side = current;
        }
        let mut angles = vec![];
        let mut indices = vec![];
        let mut placements = vec![];
        let mut frosted = vec![];
        let all_frosted = tier.facets.iter().all(|facet| facet.frosted);
        for (facet, plane) in tier.facets.iter().zip(&tier.planes) {
            let angle = plane
                .normal
                .x
                .hypot(plane.normal.y)
                .atan2(plane.normal.z.abs())
                .to_degrees();
            let a = format!("{:.*}", o.angle_decimals, angle);
            if !angles.contains(&a) {
                angles.push(a.clone());
            }
            let index = if plane.normal.x.hypot(plane.normal.y) < 1e-10 {
                if plane.normal.z > 0. {
                    "Table".into()
                } else {
                    "Culet".into()
                }
            } else if facet.source.is_some() {
                format!(
                    "az {:.4} deg",
                    plane
                        .normal
                        .x
                        .atan2(plane.normal.y)
                        .to_degrees()
                        .rem_euclid(360.)
                )
            } else {
                let tooth = doc.instruction_tooth(facet.tooth, tier.spec.gear);
                format!("{}", if tooth == 0 { tier.spec.gear } else { tooth })
            };
            if !indices.contains(&index) {
                indices.push(index.clone());
            }
            let placement = format!("{a} deg @ {index}");
            if facet.frosted && !all_frosted {
                frosted.push(placement.clone());
            }
            if !placements.contains(&placement) {
                placements.push(placement);
            }
        }
        let varied = angles.len() > 1;
        let mut notes = Vec::new();
        if tier.preform {
            notes.push("Preform.".to_owned());
        }
        if !tier.instructions.is_empty() {
            notes.push(tier.instructions.clone());
        }
        if all_frosted {
            notes.push("Frost all facets.".into());
        } else if !frosted.is_empty() {
            notes.push(format!("Frost: {}.", frosted.join("; ")));
        }
        let index = format!(
            "{} / gear {}",
            if varied {
                placements.join("; ")
            } else {
                indices.join(" - ")
            },
            tier.spec.gear
        );
        let cols = [
            wrap(
                &facet_annotation(&tier.name, o.abbreviated_annotations),
                74.,
                9.,
                true,
            ),
            wrap(
                &if varied {
                    "varies".into()
                } else {
                    angles.join(" / ")
                },
                59.,
                8.,
                false,
            ),
            wrap(&index, 186., 8., false),
            wrap(&notes.join(" "), 196., 9., false),
        ];
        let rows = cols.iter().map(Vec::len).max().unwrap_or(1);
        for row in 0..rows {
            if sheet.y + 13. > BOTTOM {
                sheet.new_page()?;
                sheet.table_header(&format!("{current} (continued)"))?;
                if row > 0 {
                    let y = sheet.y;
                    sheet.page().text(M, y, 8., true, "Tier continued");
                    sheet.y += 13.;
                }
            }
            let y = sheet.y;
            for (i, x) in [M, 118., 185., 380.].iter().enumerate() {
                if let Some(line) = cols[i].get(row) {
                    sheet
                        .page()
                        .text(*x, y, if i == 0 || i == 3 { 9. } else { 8. }, i == 0, line);
                }
            }
            sheet.y += 12.;
        }
        let y = sheet.y - 7.;
        sheet.page().line(M, y, RIGHT, y, 0.25);
        sheet.y += 8.;
    }
    if doc.tiers.is_empty() {
        sheet.heading("Cutting instructions")?;
        sheet.paragraph("No authored cuts. The diagrams show the current rough boundary.")?;
    }
    sheet.y += 8.;
    if wrap(title, sw, title_size, true).len() > 2
        || wrap(&headers(doc), sw, 8., false).len() > if modern { 3 } else { 2 }
    {
        sheet.heading("Full design heading")?;
        sheet.paragraph(&format!("Title: {title}"))?;
        sheet.paragraph(&headers(doc))?;
    }
    if !doc.metadata.shape.is_empty() {
        sheet.paragraph(&format!("Shape: {}", doc.metadata.shape))?;
    }
    if !doc.metadata.comments.is_empty() {
        sheet.heading("Comments")?;
        sheet.paragraph(&doc.metadata.comments)?;
    }
    if doc.metadata.footers.iter().any(|s| !s.is_empty()) {
        sheet.heading("Footer notes")?;
        for s in &doc.metadata.footers {
            if !s.is_empty() {
                sheet.paragraph(s)?;
            }
        }
    }
    if notes.len() > 3 {
        sheet.heading("Sheet notes")?;
        for note in notes.iter().skip(3) {
            sheet.paragraph(note)?;
        }
    }
    let count = sheet.pages.len();
    for (i, p) in sheet.pages.iter_mut().enumerate() {
        p.text(
            M,
            716.,
            7.,
            false,
            "Diagrams are scaled to fit. Dimensions are in mm.",
        );
        p.line(M, 730., RIGHT, 730., 0.5);
        p.text(
            M,
            746.,
            8.,
            false,
            &format!(
                "GemCraft | {} | US Letter | committed design",
                o.layout.name()
            ),
        );
        p.text(515., 746., 8., false, &format!("{} / {count}", i + 1));
    }
    let bytes = serialize(&sheet.pages);
    if bytes.len() > 32 * 1024 * 1024 {
        return Err("PDF exceeds 32 MiB.".into());
    }
    Ok(Artifact {
        bytes,
        report: Report {
            layout: o.layout,
            abbreviated_annotations: o.abbreviated_annotations,
            pages: count,
            tiers: doc.instruction_tiers().count(),
            faces: doc.solid.faces.len(),
            notes,
        },
    })
}
/// Physical sizing chart: all outlines share an exact mm-to-point transform.
pub fn size_chart(doc: &Document) -> Result<Artifact, String> {
    if !doc.is_valid() {
        return Err("Repair invalid tiers before creating a size chart.".into());
    }
    let vertices = doc.solid.vertices();
    let bounds = |axis: usize| {
        let values = vertices
            .iter()
            .map(|p| [p.x, p.y, p.z][axis])
            .collect::<Vec<_>>();
        (
            values.iter().copied().fold(f64::INFINITY, f64::min),
            values.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        )
    };
    let [(xmin, xmax), (ymin, ymax), (zmin, zmax)] = [bounds(0), bounds(1), bounds(2)];
    if xmax - xmin <= 1e-8 {
        return Err("Stone has no measurable X width.".into());
    }
    let mut sheet = Sheet {
        pages: vec![Page::default()],
        y: 145.,
        title: "Actual-size gemstone chart".into(),
    };
    sheet
        .page()
        .text(M, 42., 16., true, "Actual-size gemstone chart");
    for (i, line) in wrap(&doc.title, 530., 10., true)
        .into_iter()
        .take(2)
        .enumerate()
    {
        sheet.page().text(M, 62. + i as f64 * 13., 10., true, &line);
    }
    sheet.page().text(
        M,
        96.,
        9.,
        false,
        "Print at 100% / Actual size. Disable Fit to page; verify the 50 mm ruler.",
    );
    sheet.page().line(M, 115., M + 50. * 72. / 25.4, 115., 0.7);
    for mm in (0..=50).step_by(5) {
        let x = M + mm as f64 * 72. / 25.4;
        sheet.page().line(x, 111., x, 119., 0.5);
    }
    sheet.page().text(M + 150., 118., 9., false, "50 mm");
    for mm in [5., 6., 7., 8., 10., 12., 14., 16.] {
        let scale = mm * 72. / 25.4 / (xmax - xmin);
        let height = ((ymax - ymin).max(zmax - zmin) * scale + 34.).max(54.);
        if !height.is_finite() || height > BOTTOM - 80. {
            return Err("Outline is too elongated for an actual-size Letter chart.".into());
        }
        sheet.need(height)?;
        let top = sheet.y;
        sheet
            .page()
            .text(M, top + 18., 10., true, &format!("{mm:.0} mm wide"));
        for (view, cx, label) in [(0, 240., "Crown"), (1, 440., "Front")] {
            sheet.page().center(cx, top + 10., 8., true, label);
            let middle = top + 22. + (height - 30.) / 2.;
            for face in &doc.solid.faces {
                let n = face.normal;
                if (if view == 0 { n.z } else { -n.y }) <= 1e-8 {
                    continue;
                }
                for i in 0..face.vertices.len() {
                    let p = face.vertices[i];
                    let q = face.vertices[(i + 1) % face.vertices.len()];
                    let pos = |p: Vec3| {
                        (
                            cx + (p.x - (xmin + xmax) / 2.) * scale,
                            middle
                                - ((if view == 0 { p.y } else { p.z })
                                    - (if view == 0 { ymin + ymax } else { zmin + zmax }) / 2.)
                                    * scale,
                        )
                    };
                    let (a, b) = pos(p);
                    let (c, d) = pos(q);
                    sheet.page().line(a, b, c, d, 0.4);
                }
            }
        }
        sheet.y += height;
    }
    for (i, p) in sheet.pages.iter_mut().enumerate() {
        p.text(
            M,
            758.,
            8.,
            false,
            &format!("GemCraft | Exact physical outlines | Page {}", i + 1),
        );
    }
    Ok(Artifact{bytes:serialize(&sheet.pages),report:Report{layout:Layout::Modern,abbreviated_annotations:false,pages:sheet.pages.len(),tiers:doc.tiers.len(),faces:doc.solid.faces.len(),notes:vec!["Actual-size chart in millimeters; print at 100%, then measure the 50 mm calibration ruler.".into()]}})
}
fn serialize(pages: &[Page]) -> Vec<u8> {
    let kids = (0..pages.len())
        .map(|i| format!("{} 0 R", 5 + i * 2))
        .collect::<Vec<_>>()
        .join(" ");
    let mut objects = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        format!("<< /Type /Pages /Count {} /Kids [{kids}] >>", pages.len()).into_bytes(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
            .to_vec(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>"
            .to_vec(),
    ];
    for (i, page) in pages.iter().enumerate() {
        objects.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> /Contents {} 0 R >>",6+i*2).into_bytes());
        let stream = &page.commands;
        objects.push(
            format!("<< /Length {} >>\nstream\n{stream}endstream", stream.len()).into_bytes(),
        );
    }
    let mut out = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets = vec![0];
    for (i, o) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend(format!("{} 0 obj\n", i + 1).bytes());
        out.extend(o);
        out.extend(b"\nendobj\n");
    }
    let xref = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len()).bytes());
    for offset in offsets.iter().skip(1) {
        out.extend(format!("{offset:010} 00000 n \n").bytes());
    }
    out.extend(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            offsets.len()
        )
        .bytes(),
    );
    out
}
pub fn destination(path: &Path) -> Result<PathBuf, String> {
    if path.as_os_str().is_empty() {
        return Err("Choose a PDF filename.".into());
    }
    let mut p = path.to_path_buf();
    match path.extension() {
        None => {
            p.set_extension("pdf");
        }
        Some(e) if e.eq_ignore_ascii_case("pdf") => {}
        _ => return Err("PDF destination must end in .pdf.".into()),
    }
    Ok(p)
}
pub fn write(path: &Path, artifact: &Artifact, replace: bool) -> Result<PathBuf, String> {
    let path = destination(path)?;
    if path.exists() && !replace {
        return Err("PDF exists; explicitly approve replacement first.".into());
    }
    crate::persistence::atomic_write(&path, &artifact.bytes, true).map_err(|e| e.to_string())?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn optional_annotations_preserve_custom_names_and_design() {
        for (name, short) in [
            ("Crown 4", "C4"),
            ("Pavilion 2", "P2"),
            ("crown12", "C12"),
            ("Pavilion 002", "P002"),
        ] {
            assert_eq!(facet_annotation(name, true), short);
            assert_eq!(facet_annotation(name, false), name);
        }
        for name in [
            "Crown Jewel",
            "Pavilion 2A",
            "C4",
            "Girdle 1",
            "Crown",
            "Crown 4 · independent",
            "💎 Crown 4",
        ] {
            assert_eq!(facet_annotation(name, true), name);
        }
        let doc = crate::optimizer::demo();
        let source = crate::persistence::encode(&doc).unwrap();
        for layout in [Layout::Modern, Layout::Classic] {
            for abbreviated_annotations in [false, true] {
                let pdf = encode(
                    &doc,
                    Options {
                        layout,
                        ior: 1.54,
                        angle_decimals: 2,
                        abbreviated_annotations,
                    },
                )
                .unwrap();
                let contains = |text: &str| {
                    let hex = format!(
                        "<{}>",
                        text.as_bytes()
                            .iter()
                            .map(|b| format!("{b:02X}"))
                            .collect::<String>()
                    );
                    pdf.bytes.windows(hex.len()).any(|w| w == hex.as_bytes())
                };
                assert_eq!(pdf.report.abbreviated_annotations, abbreviated_annotations);
                assert_eq!(contains("C4"), abbreviated_annotations);
                assert_eq!(contains("P2"), abbreviated_annotations);
                assert_eq!(contains("Crown 4"), !abbreviated_annotations);
                assert_eq!(contains("Pavilion 2"), !abbreviated_annotations);
            }
        }
        assert_eq!(crate::persistence::encode(&doc).unwrap(), source);
    }
    #[test]
    fn layouts_validate_paginate_and_do_not_edit() {
        let mut doc = crate::optimizer::demo();
        let mut a = doc.authoring();
        a.metadata.comments = "Long design notes (with parentheses) \\ and café. ".repeat(900);
        a.metadata.headers[0] = "LongHeader".repeat(40);
        a.tiers[0].instructions = "Cut carefully to the meet point. ".repeat(220);
        a.metadata.ri_range = Some([1.4, 1.81]);
        doc = Document::from_authoring(a).unwrap();
        let source = crate::persistence::encode(&doc).unwrap();
        for layout in [Layout::Modern, Layout::Classic] {
            let pdf = encode(
                &doc,
                Options {
                    layout,
                    ior: 2.42,
                    angle_decimals: 2,
                    abbreviated_annotations: false,
                },
            )
            .unwrap();
            assert!(pdf.report.pages > 5);
            assert!(pdf.bytes.starts_with(b"%PDF-1.4"));
            assert_eq!(
                pdf.bytes
                    .windows(b"/MediaBox [0 0 612 792] /Re".len())
                    .filter(|w| *w == b"/MediaBox [0 0 612 792] /Re")
                    .count(),
                pdf.report.pages
            );
            assert_eq!(crate::persistence::encode(&doc).unwrap(), source);
        }
    }
    #[test]
    fn unsupported_text_and_partial_dimensions_are_explicit() {
        let mut a = Document::default().authoring();
        a.title = "Café (test) \\ 漢字".into();
        let d = Document::from_authoring(a).unwrap();
        let p = encode(
            &d,
            Options {
                layout: Layout::Modern,
                ior: 1.54,
                angle_decimals: 2,
                abbreviated_annotations: false,
            },
        )
        .unwrap();
        assert!(p.report.notes.iter().any(|s| s.contains("U+6F22")));
        assert!(p.report.notes.iter().any(|s| s.contains("level-rim")));
        assert!(
            encode(
                &d,
                Options {
                    layout: Layout::Modern,
                    ior: f64::NAN,
                    angle_decimals: 2,
                    abbreviated_annotations: false,
                }
            )
            .is_err()
        );
    }
    #[test]
    fn text_metrics_and_hard_wrap_fit() {
        for s in ["W".repeat(500), "a b   c".into(), "éØ€°漢".repeat(70)] {
            for b in [false, true] {
                for line in wrap(&s, 95., 9., b) {
                    assert!(width(&line, 9., b) <= 95.01);
                }
            }
        }
    }
    #[test]
    fn paths_and_backups_preserve_prior_output() {
        let dir = std::env::temp_dir().join(format!("gemcraft-pdf-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("test");
        let a = encode(
            &Document::default(),
            Options {
                layout: Layout::Classic,
                ior: 1.54,
                angle_decimals: 2,
                abbreviated_annotations: false,
            },
        )
        .unwrap();
        let path = write(&p, &a, false).unwrap();
        assert!(write(&p, &a, false).is_err());
        std::fs::write(&path, b"original").unwrap();
        write(&path, &a, true).unwrap();
        let bak = path.with_extension("pdf.bak");
        assert_eq!(std::fs::read(&bak).unwrap(), b"original");
        assert!(destination(&dir.join("stone.obj")).is_err());
        assert!(write(&dir.join("missing/stone.pdf"), &a, false).is_err());
        for p in [path, bak] {
            std::fs::remove_file(p).unwrap();
        }
        std::fs::remove_dir(dir).unwrap();
    }
}
