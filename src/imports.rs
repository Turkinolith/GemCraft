//! Source-preserving import, physical scale policy and explicit integer-gear conversion.
use crate::{
    geometry::{CutSpec, Plane, Side, Solid, Vec3},
    interchange::{self, SourceDesign},
    parametric::{Document, Facet, ImportRecord, MM_PER_UNIT, Metadata, SourcePlane, Tier},
};
use std::{collections::BTreeMap, fs, path::Path};
pub const DIRECTION_TOLERANCE_DEGREES: f64 = 1e-7;
const MAX_SOURCE_BYTES: usize = 2 * 1024 * 1024;
#[derive(Clone, Debug)]
pub struct ImportCandidate {
    pub document: Document,
    pub warnings: Vec<String>,
    pub source_width: f64,
}
#[derive(Clone, Debug)]
pub struct GearStatus {
    pub gear: u32,
    pub checked: usize,
    pub off_tooth: usize,
    pub worst_error_degrees: f64,
}
impl GearStatus {
    pub fn compatible(&self) -> bool {
        self.off_tooth == 0
    }
}
#[derive(Clone, Debug)]
pub struct Conversion {
    pub document: Document,
    pub changes: Vec<String>,
    pub max_error_degrees: f64,
    pub split_tiers: usize,
}
fn direction(normal: Vec3, gear: u32) -> (u32, f64) {
    if normal.x.hypot(normal.y) < 1e-10 {
        return (0, 0.);
    }
    let exact = normal.x.atan2(normal.y).rem_euclid(std::f64::consts::TAU) * gear as f64
        / std::f64::consts::TAU;
    let nearest = exact.round();
    (
        nearest as u32 % gear,
        (exact - nearest).abs() * 360. / gear as f64,
    )
}
fn orientation(normal: Vec3) -> (Side, f64) {
    (
        if normal.z < -1e-12 {
            Side::Pavilion
        } else {
            Side::Crown
        },
        normal.x.hypot(normal.y).atan2(normal.z.abs()).to_degrees(),
    )
}
pub fn gear_status(doc: &Document, gear: u32) -> Result<GearStatus, String> {
    crate::gears::validate(gear)?;
    let mut status = GearStatus {
        gear,
        checked: 0,
        off_tooth: 0,
        worst_error_degrees: 0.,
    };
    for p in doc
        .tiers
        .iter()
        .flat_map(|t| t.facets.iter())
        .filter_map(|f| f.source)
    {
        let error = direction(p.normal, gear).1;
        status.checked += 1;
        status.worst_error_degrees = status.worst_error_degrees.max(error);
        if error > DIRECTION_TOLERANCE_DEGREES {
            status.off_tooth += 1;
        }
    }
    Ok(status)
}
pub fn suggested_gears(doc: &Document) -> Vec<u32> {
    if !doc.has_source_geometry() {
        return vec![];
    }

    crate::gears::STANDARD_GEARS
        .iter()
        .copied()
        .filter(|gear| gear_status(doc, *gear).is_ok_and(|s| s.compatible()))
        .collect()
}
pub fn load(path: &Path) -> Result<ImportCandidate, String> {
    load_file(
        path,
        crate::file_access::open_regular(path).map_err(|e| e.to_string())?,
    )
}
pub fn load_file(path: &Path, file: fs::File) -> Result<ImportCandidate, String> {
    let bytes = crate::file_access::read(
        file,
        MAX_SOURCE_BYTES as u64,
        "Source import exceeds the 2 MiB limit.",
    )?;
    from_bytes(
        path.extension().and_then(|s| s.to_str()).unwrap_or(""),
        &path.file_name().unwrap_or_default().to_string_lossy(),
        &bytes,
    )
}
pub fn from_bytes(
    extension: &str,
    filename: &str,
    bytes: &[u8],
) -> Result<ImportCandidate, String> {
    if bytes.len() > MAX_SOURCE_BYTES {
        return Err("Source import exceeds the 2 MiB limit.".into());
    }
    let source = interchange::parse(extension, bytes)?;
    from_source(source, filename, bytes)
}
fn bounded_solid(source: &SourceDesign) -> Result<Solid, String> {
    let facets = source
        .tiers
        .iter()
        .filter(|t| !t.guide)
        .flat_map(|t| t.facets.iter())
        .collect::<Vec<_>>();
    if facets.is_empty() || facets.len() > 1024 {
        return Err(
            "Import requires 1–1024 cutting facets; guide-only records are not a solid.".into(),
        );
    }
    let base = facets.iter().map(|f| f.offset.abs()).fold(1., f64::max);
    for multiplier in [4., 16., 256., 4096.] {
        let radius = base * multiplier;
        let mut solid = Solid::cube();
        for face in &mut solid.faces {
            for p in &mut face.vertices {
                *p = *p * radius;
            }
        }
        for (i, facet) in facets.iter().enumerate() {
            solid = solid
                .clipped(Plane {
                    normal: facet.normal,
                    offset: facet.offset,
                    tier: i,
                })
                .map_err(|e| format!("Source planes do not form a usable convex solid: {e}"))?;
        }
        if solid.faces.iter().all(|f| f.tier.is_some()) {
            solid.validate_closed()?;
            return Ok(solid);
        }
    }
    Err("Source cutting planes are open/unbounded or exceed supported geometry bounds; no rough faces were silently substituted.".into())
}
fn metadata(source: &SourceDesign) -> Metadata {
    let value = |key: &str| source.info.get(key).cloned().unwrap_or_default();
    let range = |a: &str, b: &str| match (
        source.info.get(a).and_then(|s| s.parse::<f64>().ok()),
        source.info.get(b).and_then(|s| s.parse::<f64>().ok()),
    ) {
        (Some(a), Some(b)) if a.is_finite() && b.is_finite() && a <= b => Some([a, b]),
        _ => None,
    };
    Metadata {
        author: value("author"),
        date: value("date"),
        shape: value("shape"),
        comments: value("comments"),
        headers: [value("header1"), value("header2"), value("header3")],
        footers: [
            value("footer1"),
            value("footer2"),
            value("footer3"),
            value("footer4"),
        ],
        ri_range: range("ri_min", "ri_max").filter(|r| r[0] >= 1.0 && r[1] <= 10.0),
        size_range_mm: range("size_min", "size_max").filter(|r| r[0] >= 0.1 && r[1] <= 1000.0),
        material: Default::default(),
    }
}
fn from_source(
    source: SourceDesign,
    filename: &str,
    bytes: &[u8],
) -> Result<ImportCandidate, String> {
    let solid = bounded_solid(&source)?;
    let vertices = solid.vertices();
    let min_x = vertices.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
    let max_x = vertices
        .iter()
        .map(|p| p.x)
        .fold(f64::NEG_INFINITY, f64::max);
    let width = max_x - min_x;
    if !width.is_finite() || width < 1e-9 {
        return Err("Source has no usable X width.".into());
    }
    let mm_per_source_unit = 10. / width;
    let scale = mm_per_source_unit / MM_PER_UNIT;
    let mut warnings = source.warnings.clone();
    warnings.push(format!("Source coordinates have no established physical units. X width set to 10.000 mm ({mm_per_source_unit:.9} mm per source unit); use explicit scaling to change size."));
    warnings.push("Plane normals and geometric offsets are authoritative. Source index labels are preserved in the source record; GemCraft indices use its fixed clockwise coordinate convention.".into());
    warnings.push("No meetpoint relationships were inferred from geometry, symmetry, tier order or cutting notes.".into());
    warnings.push("Original source bytes are retained in native saves. Hidden cutting tiers remain in construction and are omitted from the previews. Positive tier frosting imports as the Frosted finish. Guide and unsupported rendering data remain provenance.".into());
    warnings.push("Suitability ranges are copied only when ordered and within supported ranges; other values remain in the preserved original data.".into());
    let mut a = Document::default().authoring();
    a.title = source
        .info
        .get("title")
        .filter(|s| !s.trim().is_empty())
        .cloned()
        .unwrap_or_else(|| {
            Path::new(filename)
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        });
    a.metadata = metadata(&source);
    a.gear = if crate::gears::is_supported(source.gear) {
        source.gear
    } else {
        warnings.push(format!("Source gear {} is not an available standard gear (maximum 360); authoring defaults to 96 while source directions remain unchanged.",source.gear));
        96
    };
    for (axis, value) in a.rough_mm.iter_mut().enumerate() {
        let bound = vertices
            .iter()
            .map(|v| match axis {
                0 => v.x.abs(),
                1 => v.y.abs(),
                _ => v.z.abs(),
            })
            .fold(0., f64::max);
        *value = (2. * bound * mm_per_source_unit + 0.2).max(0.1);
    }
    let original_hex = bytes.iter().map(|b| format!("{b:02x}")).collect();
    for tier in source.tiers.iter().filter(|t| !t.guide) {
        if tier.facets.is_empty() {
            continue;
        }
        if tier.facets.len() > 360 {
            return Err("A source tier exceeds the 360-facet limit.".into());
        }
        let id = a.next_id;
        a.next_id += 1;
        let mut facets = vec![];
        for f in &tier.facets {
            for point in &f.vertices {
                if !point.finite()
                    || solid
                        .faces
                        .iter()
                        .any(|p| p.normal.dot(*point) - p.normal.dot(p.vertices[0]) > 1e-6 * width)
                {
                    return Err(format!(
                        "{}: stored facet vertices disagree with the convex source planes.",
                        tier.name
                    ));
                }
            }
            let fid = a.next_id;
            a.next_id += 1;
            facets.push(Facet {
                id: fid,
                tooth: direction(f.normal, a.gear).0,
                frosted: tier.frosting > 0.,
                source: Some(SourcePlane {
                    normal: f.normal,
                    depth_mm: f.offset * mm_per_source_unit,
                    index_angle: f.index_angle,
                }),
            });
        }
        let first = facets[0].source.unwrap();
        let (side, angle) = orientation(first.normal);
        a.tiers.push(Tier {
            id,
            name: tier.name.clone(),
            instructions: tier.instructions.clone(),
            hidden: !tier.visible,
            preform: false,
            spec: CutSpec {
                side,
                angle,
                offset: first.depth_mm / MM_PER_UNIT,
                index: facets[0].tooth,
                gear: a.gear,
                symmetry: facets.len() as u32,
            },
            facets,
            meets: vec![],
            override_depth: false,
            planes: vec![],
            error: None,
        });
        a.instruction_order.push(id);
    }
    if a.tiers.len() > crate::parametric::MAX_TIERS {
        return Err("Source design exceeds the 256-tier limit.".into());
    }
    a.imported = Some(ImportRecord {
        format: source.format,
        filename: filename.into(),
        original_hex,
        millimeters_per_source_unit: mm_per_source_unit,
        notes: warnings.clone(),
    });
    let document = Document::from_authoring(a)?;
    let expected = vertices.iter().map(|p| *p * scale).collect::<Vec<_>>();
    let actual = document.solid.vertices();
    if expected.len() != actual.len()
        || expected
            .iter()
            .any(|p| !actual.iter().any(|v| (*p - *v).length() < 1e-6))
    {
        return Err("Regenerated import did not match the bounded source geometry; current design was not replaced.".into());
    }
    Ok(ImportCandidate {
        document,
        warnings,
        source_width: width,
    })
}
/// Explicit conversion; nearest-tooth changes are allowed only with a reviewed opt-in.
pub fn convert(doc: &Document, gear: u32, allow_rounding: bool) -> Result<Conversion, String> {
    let status = gear_status(doc, gear)?;
    if status.checked == 0 {
        return Err("This design has no preserved source planes to convert.".into());
    }
    if !allow_rounding && !status.compatible() {
        return Err(format!(
            "{} source facet(s) are between teeth on gear {gear}. Choose a compatible gear, preserve source geometry, or explicitly preview nearest-tooth adjustment.",
            status.off_tooth
        ));
    }
    let mut a = doc.authoring();
    a.gear = gear;
    let mut expanded = BTreeMap::new();
    let mut changes = vec![];
    let mut result = vec![];
    let mut split_tiers = 0;
    for tier in a.tiers {
        if !tier.has_source_geometry() {
            expanded.insert(tier.id, vec![tier.id]);
            result.push(tier);
            continue;
        }
        let mut groups: Vec<Tier> = vec![];
        for facet in &tier.facets {
            let p = facet.source.unwrap();
            let (side, angle) = orientation(p.normal);
            let (tooth, error) = direction(p.normal, gear);
            let mut converted = facet.clone();
            converted.tooth = tooth;
            converted.source = None;
            changes.push(format!("{} / facet {}: tooth {} on gear {}; azimuth adjustment {:.9}°; angle {:.5}°; depth {:.6} mm",tier.name,facet.id,if tooth==0{gear}else{tooth},gear,error,angle,p.depth_mm));
            // Never merge distinct source facets into the same physical tooth.
            let group = groups.iter().position(|g| {
                g.spec.side == side
                    && (g.spec.angle - angle).abs() < 1e-10
                    && (g.spec.offset - p.depth_mm / MM_PER_UNIT).abs() < 1e-10
                    && !g.facets.iter().any(|f| f.tooth == tooth)
            });
            if let Some(index) = group {
                groups[index].facets.push(converted);
            } else {
                let mut g = tier.clone();
                if !groups.is_empty() {
                    g.id = a.next_id;
                    a.next_id += 1;
                    g.name = format!("{} · source part {}", tier.name, groups.len() + 1);
                    split_tiers += 1;
                }
                g.spec = CutSpec {
                    side,
                    angle,
                    offset: p.depth_mm / MM_PER_UNIT,
                    index: tooth,
                    gear,
                    symmetry: 1,
                };
                g.facets = vec![converted];
                groups.push(g);
            }
        }
        for group in &mut groups {
            group.spec.symmetry = group.facets.len() as u32;
        }
        expanded.insert(tier.id, groups.iter().map(|g| g.id).collect::<Vec<_>>());
        result.extend(groups);
    }
    a.tiers = result;
    a.instruction_order = a
        .instruction_order
        .iter()
        .flat_map(|id| expanded[id].iter().copied())
        .collect();
    for tier in &mut a.tiers {
        for meet in &mut tier.meets {
            if let Some(group) = expanded.get(&meet.stage) {
                meet.stage = *group.last().unwrap();
            }
        }
    }
    let document = Document::from_authoring(a)?;
    Ok(Conversion {
        document,
        changes,
        max_error_degrees: status.worst_error_degrees,
        split_tiers,
    })
}
