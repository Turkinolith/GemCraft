//! Committed-surface exports. Authoring/relationships stay in native .gemcraft files.
use crate::{
    geometry::{Face, Vec3},
    parametric::{Document, MM_PER_UNIT},
    persistence,
};
use serde::Serialize;
use std::{
    fmt::Write,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Format {
    Gem,
    Asc,
    Obj,
    Stl,
    Dxf,
}
impl Format {
    pub const ALL: [Self; 5] = [Self::Gem, Self::Asc, Self::Obj, Self::Stl, Self::Dxf];
    pub fn extension(self) -> &'static str {
        match self {
            Self::Gem => "gem",
            Self::Asc => "asc",
            Self::Obj => "obj",
            Self::Stl => "stl",
            Self::Dxf => "dxf",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Gem => "GemCad GEM (.gem)",
            Self::Asc => "GemCad ASCII (.asc)",
            Self::Obj => "OBJ 3D model (.obj)",
            Self::Stl => "STL 3D model (.stl)",
            Self::Dxf => "Autodesk DXF (.dxf)",
        }
    }
}
#[derive(Clone, Debug, Serialize)]
pub struct Report {
    pub format: Format,
    pub faces: usize,
    pub vertices: usize,
    pub triangles: usize,
    pub volume_mm3: f64,
    pub coordinates: String,
    pub losses: Vec<String>,
    pub notes: Vec<String>,
}
#[derive(Debug)]
pub struct Artifact {
    pub bytes: Vec<u8>,
    pub report: Report,
}
struct Group<'a> {
    name: String,
    notes: String,
    faces: Vec<&'a Face>,
}
fn groups(doc: &Document) -> Vec<Group<'_>> {
    let mut groups = vec![];
    for id in &doc.instruction_order {
        let (ordinal, tier) = doc
            .tiers
            .iter()
            .enumerate()
            .find(|(_, t)| t.id == *id)
            .unwrap();
        let faces = doc
            .solid
            .faces
            .iter()
            .filter(|f| f.tier == Some(ordinal))
            .collect::<Vec<_>>();
        if !faces.is_empty() {
            groups.push(Group {
                name: tier.name.clone(),
                notes: tier.instructions.clone(),
                faces,
            });
        }
    }
    let rough = doc
        .solid
        .faces
        .iter()
        .filter(|f| f.tier.is_none())
        .collect::<Vec<_>>();
    if !rough.is_empty() {
        groups.push(Group {
            name: "Rough_boundary".into(),
            notes: "Visible original rough boundary".into(),
            faces: rough,
        });
    }
    groups
}
fn clean(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
fn legacy(text: &str, limit: usize, notes: &mut Vec<String>) -> Vec<u8> {
    const EXTRA: &str = "€\u{0081}‚ƒ„…†‡ˆ‰Š‹Œ\u{008d}Ž\u{008f}\u{0090}‘’“”•–—˜™š›œ\u{009d}žŸ";
    let mut replaced = false;
    let mut out = vec![];
    for c in clean(text).chars() {
        let b = if c as u32 <= 255 && !(0x80..=0x9f).contains(&(c as u32)) {
            c as u8
        } else if let Some(i) = EXTRA.chars().position(|x| x == c) {
            0x80 + i as u8
        } else {
            replaced = true;
            b'?'
        };
        out.push(b);
    }
    if replaced {
        notes.push("Text outside Windows-1252 was replaced with '?' in the legacy format.".into());
    }
    if out.len() > limit {
        out.truncate(limit);
        notes.push(format!("Legacy text was truncated to {limit} bytes."));
    }
    out
}
fn text_record(out: &mut Vec<u8>, s: &str, notes: &mut Vec<String>) {
    let data = legacy(s, 255, notes);
    out.push(data.len() as u8);
    out.extend(data);
}
fn point(out: &mut Vec<u8>, p: Vec3) {
    for v in [p.x, -p.y, p.z] {
        out.extend(v.to_le_bytes());
    }
}
fn vec_text(out: &mut String, p: Vec3) {
    write!(out, "{:.17} {:.17} {:.17}", p.x, p.y, p.z).unwrap();
}
pub fn encode(doc: &Document, format: Format, ior: f64) -> Result<Artifact, String> {
    persistence::encode(doc)?;
    if !doc.is_valid() {
        return Err(
            "Repair invalid tiers before exporting; partial geometry is not exported.".into(),
        );
    }
    doc.solid.validate_closed()?;
    if !ior.is_finite() || !(1.0..=10.).contains(&ior) {
        return Err("Export RI must be finite and between 1 and 10.".into());
    }
    let vertices = doc.solid.vertices();
    let triangles: usize = doc.solid.faces.iter().map(|f| f.vertices.len() - 2).sum();
    let mut report=Report{format,faces:doc.solid.faces.len(),vertices:vertices.len(),triangles,volume_mm3:doc.solid.volume()*MM_PER_UNIT.powi(3),coordinates:"Design axes; coordinate values in millimeters. OBJ/STL/GEM/ASC do not guarantee a consumer's physical unit interpretation; DXF declares millimeters.".into(),losses:vec!["Only the committed visible surface is exported. Pending cuts, hidden/removed cuts, construction history, undo, stable IDs and meetpoint relationships are omitted.".into(),"Optical lighting/color/dispersion, material presets, SG and suitability/author metadata are omitted. Preserve the .gemcraft file for editable authoring.".into()],notes:vec![]};
    if doc.solid.faces.iter().any(|f| f.tier.is_none()) {
        report.notes.push("Visible rough boundaries are included as ordinary faces, not retained as editable rough dimensions.".into());
    }
    if doc
        .tiers
        .iter()
        .flat_map(|tier| &tier.facets)
        .any(|facet| facet.frosted)
    {
        report
            .losses
            .push("Facet frosting is omitted. Save a native design to preserve finishes.".into());
    }
    let bytes = match format {
        Format::Obj => {
            let mut out =
                String::from("# GemCraft committed geometry; coordinates in millimeters\ns off\n");
            for v in &vertices {
                out.push_str("v ");
                vec_text(&mut out, *v * MM_PER_UNIT);
                out.push('\n');
            }
            for f in &doc.solid.faces {
                out.push_str("vn ");
                vec_text(&mut out, f.normal);
                out.push('\n');
            }
            for (i, f) in doc.solid.faces.iter().enumerate() {
                writeln!(out, "g facet_{}", i + 1).unwrap();
                out.push('f');
                for v in &f.vertices {
                    let index = vertices
                        .iter()
                        .position(|p| p.near(*v))
                        .ok_or("Cannot index surface vertex.")?
                        + 1;
                    write!(out, " {index}//{}", i + 1).unwrap();
                }
                out.push('\n');
            }
            report.losses.push("OBJ contains flat polygon normals/groups, without material/texture files or cutting instructions.".into());
            out.into_bytes()
        }
        Format::Stl | Format::Dxf => {
            let stl = format == Format::Stl;
            let mut out: String = if stl {
                "solid GemCraft_mm\n".into()
            } else {
                "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1015\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n".into()
            };
            for f in &doc.solid.faces {
                for i in 1..f.vertices.len() - 1 {
                    let points = [
                        f.vertices[0] * MM_PER_UNIT,
                        f.vertices[i] * MM_PER_UNIT,
                        f.vertices[i + 1] * MM_PER_UNIT,
                    ];
                    if stl {
                        out.push_str("  facet normal ");
                        vec_text(&mut out, f.normal);
                        out.push_str("\n    outer loop\n");
                        for p in points {
                            out.push_str("      vertex ");
                            vec_text(&mut out, p);
                            out.push('\n');
                        }
                        out.push_str("    endloop\n  endfacet\n");
                    } else {
                        out.push_str("0\n3DFACE\n100\nAcDbEntity\n8\n0\n100\nAcDbFace\n");
                        for (k, p) in [points[0], points[1], points[2], points[2]]
                            .into_iter()
                            .enumerate()
                        {
                            writeln!(
                                out,
                                "{}\n{:.17}\n{}\n{:.17}\n{}\n{:.17}",
                                10 + k,
                                p.x,
                                20 + k,
                                p.y,
                                30 + k,
                                p.z
                            )
                            .unwrap();
                        }
                        let invisible = 4
                            | if i > 1 { 1 } else { 0 }
                            | if i < f.vertices.len() - 2 { 8 } else { 0 };
                        writeln!(out, "70\n{invisible}").unwrap();
                    }
                }
            }
            out.push_str(if stl {
                "endsolid GemCraft_mm\n"
            } else {
                "0\nENDSEC\n0\nEOF\n"
            });
            report.losses.push("Triangulated surface only; cutting tiers, facet names, instructions and document text are omitted.".into());
            out.into_bytes()
        }
        Format::Gem => {
            let groups = groups(doc);
            if groups.len() > 256 || doc.solid.faces.len() > 1024 {
                return Err(
                    "GEM export supports up to 256 surviving groups and 1024 faces in this build."
                        .into(),
                );
            }
            let mut out = vec![];
            for (i, g) in groups.iter().enumerate() {
                for f in &g.faces {
                    point(&mut out, f.normal);
                    out.extend((i as i32 + 1).to_le_bytes());
                    // The record separator is TAB; sanitize the two user-controlled parts first.
                    let mut label = legacy(&g.name, 255, &mut report.notes);
                    let note = legacy(&g.notes, 255, &mut report.notes);
                    if !note.is_empty() {
                        label.push(b'\t');
                        label.extend(note);
                    }
                    if label.len() > 255 {
                        label.truncate(255);
                        report
                            .notes
                            .push("GEM facet name/notes record was truncated to 255 bytes.".into());
                    }
                    out.push(label.len() as u8);
                    out.extend(label);
                    // Reflect Y into GemCad coordinates; reverse winding to preserve outward order.
                    for p in f.vertices.iter().rev() {
                        out.extend(1i32.to_le_bytes());
                        point(&mut out, *p * MM_PER_UNIT);
                    }
                    out.extend(0i32.to_le_bytes());
                }
            }
            out.extend((-99999f64).to_le_bytes());
            for n in [1i32, 0, doc.gear as i32] {
                out.extend(n.to_le_bytes());
            }
            out.extend(ior.to_le_bytes());
            out.extend(0i32.to_le_bytes());
            out.extend(0f64.to_le_bytes());
            for s in std::iter::once(&doc.title)
                .chain(doc.metadata.headers.iter())
                .chain(doc.metadata.footers.iter())
            {
                text_record(&mut out, s, &mut report.notes);
            }
            report.notes.push("GEM reflects Y and polygon winding for GemCad coordinates. The scalar RI is copied from the current render; appearance is not.".into());
            out
        }
        Format::Asc => {
            let mut bytes = format!(
                "GemCad 5.0\ng -{} {:.17}\ny 1 n\nI {ior:.17}\n",
                doc.gear,
                doc.gear as f64 * 0.5
            )
            .into_bytes();
            for s in std::iter::once(&doc.title).chain(doc.metadata.headers.iter()) {
                bytes.extend(b"H ");
                bytes.extend(legacy(s, 255, &mut report.notes));
                bytes.push(b'\n');
            }
            let mut records = 0;
            for g in groups(doc) {
                // One visible plane per record preserves asymmetric and mixed-depth tiers.
                for (j, f) in g.faces.iter().enumerate() {
                    let n = f.normal;
                    let radial = n.x.hypot(n.y);
                    let offset = n.dot(f.vertices[0]) * MM_PER_UNIT;
                    if radial < 1e-10 && offset < 0. {
                        return Err("ASC cannot preserve a horizontal plane at negative signed depth. Choose GEM or a mesh format, or explicitly recenter the design.".into());
                    }
                    let exact = n.x.atan2(n.y).rem_euclid(std::f64::consts::TAU) * doc.gear as f64
                        / std::f64::consts::TAU;
                    let tooth = if radial < 1e-10 {
                        0
                    } else {
                        if (exact - exact.round()).abs() > 1e-7 {
                            return Err(format!(
                                "ASC direction falls between teeth on gear {}. Review/convert the gear first, or export GEM/OBJ/STL/DXF; no indices were rounded.",
                                doc.gear
                            ));
                        }
                        exact.round() as u32 % doc.gear
                    };
                    let angle =
                        radial.atan2(n.z.abs()).to_degrees() * if n.z < 0. { -1. } else { 1. };
                    bytes.extend(
                        format!(
                            "a {angle:.17} {offset:.17} {} n ",
                            if tooth == 0 { doc.gear } else { tooth }
                        )
                        .bytes(),
                    );
                    let name = clean(&g.name).replace(' ', "_");
                    bytes.extend(legacy(&format!("{name}_{}", j + 1), 180, &mut report.notes));
                    if !g.notes.is_empty() {
                        bytes.extend(b" G ");
                        bytes.extend(legacy(&g.notes, 1000, &mut report.notes));
                    }
                    bytes.push(b'\n');
                    records += 1;
                }
            }
            if records > 256 {
                return Err(
                    "ASC export supports up to 256 surviving plane records in this build.".into(),
                );
            }
            for s in &doc.metadata.footers {
                bytes.extend(b"F ");
                bytes.extend(legacy(s, 255, &mut report.notes));
                bytes.push(b'\n');
            }
            report.notes.push("ASC writes one record per surviving plane, with generated whitespace-free facet names. Gear sign/reference convert GemCraft's axes while retaining integer teeth; scalar RI is copied from the render.".into());
            bytes
        }
    };
    if bytes.len() > 32 * 1024 * 1024 {
        return Err("Export exceeds the 32 MiB output limit.".into());
    }
    report.notes.sort();
    if matches!(format, Format::Obj | Format::Stl | Format::Dxf) {
        report
            .losses
            .push("Scalar refractive index is not stored in this mesh format.".into());
    }
    report.notes.dedup();
    Ok(Artifact { bytes, report })
}

pub fn destination(path: &Path, format: Format) -> Result<PathBuf, String> {
    if path.as_os_str().is_empty() || path.file_name().is_none() {
        return Err("Choose a destination filename.".into());
    }
    let mut path = path.to_path_buf();
    if path.extension().is_none() {
        path.set_extension(format.extension());
    }
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(format.extension()))
    {
        return Err(format!(
            "Use a .{} filename for this format. Native/source files with a different extension are not overwritten.",
            format.extension()
        ));
    }
    if path.is_dir() {
        return Err("Destination is a folder, not a filename.".into());
    }
    std::path::absolute(path).map_err(|e| e.to_string())
}
pub fn write(path: &Path, artifact: &Artifact, replace: bool) -> Result<PathBuf, String> {
    let path = destination(path, artifact.report.format)?;
    if path.exists() && !replace {
        return Err(
            "Destination exists. Select Replace existing file or choose another name.".into(),
        );
    }
    persistence::atomic_write(&path, &artifact.bytes, true)
        .map_err(|e| format!("Could not export {}: {e}", path.display()))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        geometry::{CutSpec, Plane, Side, Solid},
        operations::{self, Transform},
        optimizer,
    };
    fn asym() -> Document {
        let mut d = Document::default();
        d.set_rough([10., 8., 12.]).unwrap();
        d.commit(CutSpec {
            angle: 47.,
            offset: 0.65,
            index: 7,
            symmetry: 1,
            ..Default::default()
        })
        .unwrap();
        operations::transform(&d, Transform::RotateTeeth(3))
            .unwrap()
            .document
    }
    fn source_solid(format: Format, bytes: &[u8]) -> Solid {
        let source = crate::interchange::parse(format.extension(), bytes).unwrap();
        let mut solid = Solid::cube();
        for f in &mut solid.faces {
            for p in &mut f.vertices {
                *p = *p * 10000.;
            }
        }
        for (i, f) in source.tiers.iter().flat_map(|t| &t.facets).enumerate() {
            solid = solid
                .clipped(Plane {
                    normal: f.normal,
                    offset: f.offset,
                    tier: i,
                })
                .unwrap();
        }
        solid.validate_closed().unwrap();
        solid
    }
    #[test]
    fn all_five_formats_are_deterministic_and_preserve_authoring_and_physical_surface() {
        let mut a = Document::default().authoring();
        a.gear = 77;
        let mut odd = Document::from_authoring(a).unwrap();
        for (side, angle, offset) in [
            (Side::Pavilion, 90., 0.7),
            (Side::Pavilion, 42., 0.6),
            (Side::Crown, 36., 0.55),
            (Side::Crown, 0., 0.4),
        ] {
            odd.commit(CutSpec {
                side,
                angle,
                offset,
                gear: 77,
                symmetry: 7,
                ..Default::default()
            })
            .unwrap();
        }
        for doc in [
            Document::default(),
            optimizer::demo().working_copy(),
            asym(),
            odd,
        ] {
            let before = persistence::encode(&doc).unwrap();
            for format in Format::ALL {
                let artifact = encode(&doc, format, 2.42).unwrap();
                assert!(!artifact.bytes.is_empty());
                assert_eq!(artifact.bytes, encode(&doc, format, 2.42).unwrap().bytes);
                assert_eq!(artifact.report.faces, doc.solid.faces.len());
                assert!((artifact.report.volume_mm3 - doc.solid.volume() * 125.).abs() < 1e-10);
                assert_eq!(persistence::encode(&doc).unwrap(), before);
                if matches!(format, Format::Gem | Format::Asc) {
                    let solid = source_solid(format, &artifact.bytes);
                    assert!((solid.volume() - doc.solid.volume() * 125.).abs() < 1e-6);
                    let points = doc
                        .solid
                        .vertices()
                        .iter()
                        .map(|p| *p * MM_PER_UNIT)
                        .collect::<Vec<_>>();
                    assert!(
                        solid
                            .vertices()
                            .iter()
                            .all(|v| points.iter().any(|p| (*v - *p).length() < 1e-6))
                    );
                    assert_eq!(solid.vertices().len(), points.len());
                }
            }
        }
    }
    #[test]
    fn asc_rejects_off_tooth_or_unrepresentable_depth_instead_of_rounding() {
        let off = crate::imports::from_bytes(
            "asc",
            "off.asc",
            include_bytes!("../tests/fixtures/interchange/off_tooth.asc"),
        )
        .unwrap()
        .document;
        assert!(
            encode(&off, Format::Asc, 1.5)
                .unwrap_err()
                .contains("between teeth")
        );
        assert!(encode(&off, Format::Gem, 1.5).is_ok());
        let mut d = Document::default();
        d.commit(CutSpec {
            side: Side::Crown,
            angle: 0.,
            offset: -0.1,
            ..Default::default()
        })
        .unwrap();
        assert!(
            encode(&d, Format::Asc, 1.5)
                .unwrap_err()
                .contains("negative signed depth")
        );
        assert!(encode(&d, Format::Gem, 1.5).is_ok());
    }
    #[test]
    fn legacy_text_is_bounded_and_cannot_inject_records() {
        let mut d = optimizer::demo();
        d.title = "Café € 汉\nH injected".repeat(5);
        d.tiers[0].name = "Name with\nspaces".into();
        d.tiers[0].instructions = "Cut\n a -90 1 0 n injected".repeat(80);
        for f in [Format::Gem, Format::Asc] {
            let a = encode(&d, f, 1.54).unwrap();
            assert!(a.report.notes.iter().any(|n| n.contains("truncated")));
            assert!(a.report.notes.iter().any(|n| n.contains("replaced")));
            let source = crate::interchange::parse(f.extension(), &a.bytes).unwrap();
            assert!(source.info["title"].starts_with("Café € ? H injected"));
            assert!(!a.bytes.windows(12).any(|b| b == b"\na -90 1 0 n"));
        }
    }
    #[test]
    fn filenames_overwrite_backups_and_failed_writes_preserve_files() {
        let dir = std::env::temp_dir().join(format!(
            "gemcraft-export-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&dir).unwrap();
        let a = encode(&Document::default(), Format::Obj, 1.54).unwrap();
        let bare = dir.join("stone");
        let path = write(&bare, &a, false).unwrap();
        assert_eq!(path.extension().unwrap(), "obj");
        std::fs::write(&path, b"prior export").unwrap();
        assert!(write(&path, &a, false).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"prior export");
        write(&path, &a, true).unwrap();
        assert_eq!(
            std::fs::read(persistence::backup_path(&path)).unwrap(),
            b"prior export"
        );
        assert_eq!(std::fs::read(&path).unwrap(), a.bytes);
        assert!(write(&dir.join("stone.gemcraft"), &a, true).is_err());
        assert!(write(&dir.join("missing/stone.obj"), &a, false).is_err());
        assert!(destination(Path::new(""), Format::Obj).is_err());
        std::fs::remove_file(persistence::backup_path(&path)).unwrap();
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn invalid_partial_documents_and_bad_ri_are_blocked_for_every_format() {
        let mut a = optimizer::demo().authoring();
        a.tiers[1].spec.offset = -100.;
        let invalid = Document::from_authoring(a).unwrap();
        for f in Format::ALL {
            assert!(encode(&invalid, f, 1.5).is_err());
            for ri in [f64::NAN, 0., f64::INFINITY] {
                assert!(encode(&Document::default(), f, ri).is_err());
            }
        }
    }
}
