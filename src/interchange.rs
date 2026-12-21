//! Read-only interchange decoders. Source planes remain independent of machine teeth.
//! Parsing never infers persistent meetpoint constraints from names or cutting prose.
use crate::geometry::Vec3;
use quick_xml::{
    Reader,
    events::{BytesStart, Event},
};
use std::collections::BTreeMap;

pub const MAX_SOURCE_BYTES: usize = 2 * 1024 * 1024;
const MAX_TIERS: usize = 256;
const MAX_FACETS: usize = 2048;
const MAX_VERTICES_PER_FACET: usize = 4096;
pub type Attributes = BTreeMap<String, String>;
#[derive(Clone, Debug, PartialEq)]
pub struct SourceFacet {
    pub normal: Vec3,
    pub offset: f64,
    pub vertices: Vec<Vec3>,
    pub index_angle: Option<f64>,
    pub attributes: Attributes,
}
#[derive(Clone, Debug, PartialEq)]
pub struct SourceTier {
    pub name: String,
    pub instructions: String,
    pub facets: Vec<SourceFacet>,
    pub attributes: Attributes,
    pub guide: bool,
    pub visible: bool,
    pub frosting: f64,
}
#[derive(Clone, Debug, PartialEq)]
pub struct SourceDesign {
    pub format: String,
    pub gear: u32,
    pub tiers: Vec<SourceTier>,
    pub info: Attributes,
    pub attributes: Attributes,
    pub warnings: Vec<String>,
}
impl SourceDesign {
    fn new(format: &str) -> Self {
        Self {
            format: format.into(),
            gear: 96,
            tiers: vec![],
            info: Attributes::new(),
            attributes: Attributes::new(),
            warnings: vec![],
        }
    }
    fn finish(mut self) -> Result<Self, String> {
        let facets: usize = self.tiers.iter().map(|t| t.facets.len()).sum();
        if self.tiers.is_empty()
            || self.tiers.len() > MAX_TIERS
            || facets == 0
            || facets > MAX_FACETS
        {
            return Err("Source requires 1–256 tiers and 1–2,048 facets.".into());
        }
        if !(3..=1_000_000).contains(&self.gear) {
            return Err("Source gear must be between 3 and 1,000,000 teeth.".into());
        }
        if !crate::gears::is_supported(self.gear) {
            self.warnings.push(format!("Declared source gear {} is not an available standard gear (maximum 360); preserve its geometry and review a supported replacement gear.", self.gear));
        }
        for t in &self.tiers {
            if t.facets.len() > 360 || (t.facets.is_empty() && !t.guide) {
                return Err("A source tier requires 1–360 facets (empty guides excepted).".into());
            }
        }
        Ok(self)
    }
}
impl SourceTier {
    fn new(name: String) -> Self {
        Self {
            name,
            instructions: String::new(),
            facets: vec![],
            attributes: Attributes::new(),
            guide: false,
            visible: true,
            frosting: 0.,
        }
    }
}
pub fn parse(extension: &str, bytes: &[u8]) -> Result<SourceDesign, String> {
    if bytes.is_empty() || bytes.len() > MAX_SOURCE_BYTES {
        return Err("Source file must contain 1 byte–2 MiB.".into());
    }
    match extension
        .trim_start_matches('.')
        .to_ascii_lowercase()
        .as_str()
    {
        "gcs" => parse_gcs(bytes),
        "asc" => parse_asc(bytes),
        "gem" => parse_gem(bytes),
        _ => Err("Unsupported source extension; choose GCS, GEM or ASC.".into()),
    }
}
fn number(value: &str, field: &str) -> Result<f64, String> {
    let n = value
        .parse::<f64>()
        .map_err(|_| format!("Invalid {field}: {value}"))?;
    if !n.is_finite() || n.abs() > 1e9 {
        return Err(format!("Nonfinite or out-of-range {field}."));
    }
    Ok(n)
}
fn get_number(a: &Attributes, key: &str) -> Result<f64, String> {
    number(
        a.get(key)
            .ok_or_else(|| format!("Missing {key} attribute."))?,
        key,
    )
}
fn flag(a: &Attributes, key: &str, default: bool) -> Result<bool, String> {
    match a.get(key).map(String::as_str) {
        None => Ok(default),
        Some("true" | "1") => Ok(true),
        Some("false" | "0") => Ok(false),
        _ => Err(format!("Invalid {key} flag.")),
    }
}
fn geometry(
    normal: Vec3,
    vertices: Vec<Vec3>,
    index_angle: Option<f64>,
    attributes: Attributes,
) -> Result<SourceFacet, String> {
    if !normal.finite()
        || normal.length() < 1e-12
        || normal.length() > 1e9
        || vertices.len() < 3
        || vertices.len() > MAX_VERTICES_PER_FACET
    {
        return Err("Invalid source facet normal or polygon size.".into());
    }
    if vertices
        .iter()
        .any(|v| !v.finite() || v.x.abs().max(v.y.abs()).max(v.z.abs()) > 1e9)
    {
        return Err("Invalid source vertex coordinate.".into());
    }
    let normal = normal.normalized();
    let offset = normal.dot(vertices[0]);
    let tolerance = 1e-6 * vertices.iter().map(|v| v.length()).fold(1., f64::max);
    if vertices
        .iter()
        .any(|v| (normal.dot(*v) - offset).abs() > tolerance)
    {
        return Err("Source polygon does not lie on its declared facet plane.".into());
    }
    if !(1..vertices.len() - 1).any(|i| {
        (vertices[i] - vertices[0])
            .cross(vertices[i + 1] - vertices[0])
            .length()
            > 1e-16
    }) {
        return Err("Source facet polygon is degenerate.".into());
    }
    Ok(SourceFacet {
        normal,
        offset,
        vertices,
        index_angle,
        attributes,
    })
}
fn attrs(e: &BytesStart<'_>, reader: &Reader<&[u8]>) -> Result<Attributes, String> {
    let mut a = Attributes::new();
    for v in e.attributes() {
        let v = v.map_err(|e| format!("Invalid XML attribute: {e}"))?;
        let key = std::str::from_utf8(v.key.as_ref())
            .map_err(|e| e.to_string())?
            .to_owned();
        let value = v
            .decoded_and_normalized_value(quick_xml::XmlVersion::Implicit1_0, reader.decoder())
            .map_err(|e| e.to_string())?
            .into_owned();
        if key.len() > 256 || value.len() > 65536 || a.len() >= 64 {
            return Err("XML attributes exceed the supported limits.".into());
        }
        a.insert(key, value);
    }
    Ok(a)
}
fn xml_element(
    out: &mut SourceDesign,
    name: &str,
    a: Attributes,
    parent: &str,
    tier: &mut Option<SourceTier>,
    facet: &mut Option<(Vec3, Vec<Vec3>, Option<f64>, Attributes)>,
) -> Result<(), String> {
    match (parent, name) {
        ("", "GemCutStudio") => {
            if a.get("version").is_some_and(|v| v != "1000") {
                return Err(
                    "Unsupported GCS schema version (this reader supports version 1000).".into(),
                );
            }
            out.attributes = a;
        }
        ("GemCutStudio", "index") => {
            let gear = a
                .get("gear")
                .ok_or("Missing source index gear")?
                .parse::<u32>()
                .map_err(|_| "Invalid GCS gear")?;
            out.gear = gear;
            for (k, v) in a {
                out.attributes.insert(format!("index.{k}"), v);
            }
        }
        ("GemCutStudio", "info") => out.info = a,
        ("GemCutStudio", "render") => {
            for (k, v) in a {
                out.attributes.insert(format!("render.{k}"), v);
            }
            out.warnings.push("Source render/material settings are retained as provenance; optical rendering is not implemented yet.".into());
        }
        ("GemCutStudio", "tier") => {
            if tier.is_some() || out.tiers.len() >= MAX_TIERS {
                return Err("Invalid nested tier or source tier limit exceeded.".into());
            }
            let mut t = SourceTier::new(
                a.get("name")
                    .cloned()
                    .unwrap_or_else(|| format!("Tier {}", out.tiers.len() + 1)),
            );
            t.instructions = a.get("instructions").cloned().unwrap_or_default();
            t.guide = flag(&a, "guide", false)?;
            t.visible = flag(&a, "visible", true)?;
            t.frosting = a
                .get("frosting")
                .map(|v| number(v, "frosting"))
                .transpose()?
                .unwrap_or(0.);
            if t.guide {
                out.warnings.push(format!(
                    "{} is a source guide and must not be applied as a cutting tier.",
                    t.name
                ));
            }
            if t.frosting > 0. {
                out.warnings.push(format!(
                    "{} has positive source frosting. GemCraft uses its fixed frosted finish and preserves the original value in the source record.",
                    t.name
                ));
            }
            t.attributes = a;
            *tier = Some(t);
        }
        ("tier", "facet") => {
            if tier.is_none() || facet.is_some() {
                return Err("Invalid GCS facet nesting.".into());
            }
            let n = Vec3::new(
                get_number(&a, "nx")?,
                get_number(&a, "ny")?,
                get_number(&a, "nz")?,
            );
            let index = a
                .get("index_angle")
                .map(|v| number(v, "index_angle"))
                .transpose()?;
            *facet = Some((n, vec![], index, a));
        }
        ("facet", "vertex") => {
            let f = facet.as_mut().ok_or("Vertex without a facet")?;
            if f.1.len() >= MAX_VERTICES_PER_FACET {
                return Err("Source polygon vertex limit exceeded.".into());
            }
            f.1.push(Vec3::new(
                get_number(&a, "x")?,
                get_number(&a, "y")?,
                get_number(&a, "z")?,
            ));
        }
        (_, _) => {
            out.warnings.push(format!(
                "Uninterpreted GCS element {name}; retained in original source provenance."
            ));
            for (k, v) in a {
                out.attributes.insert(format!("{parent}.{name}.{k}"), v);
            }
        }
    }
    Ok(())
}
fn xml_end(
    out: &mut SourceDesign,
    name: &str,
    tier: &mut Option<SourceTier>,
    facet: &mut Option<(Vec3, Vec<Vec3>, Option<f64>, Attributes)>,
) -> Result<(), String> {
    if name == "facet" {
        let (n, vertices, index, a) = facet.take().ok_or("Unexpected facet end")?;
        let t = tier.as_mut().ok_or("Facet outside tier")?;
        if t.facets.len() >= 360 {
            return Err("Source tier facet limit exceeded.".into());
        }
        t.facets.push(geometry(n, vertices, index, a)?);
    } else if name == "tier" {
        out.tiers.push(tier.take().ok_or("Unexpected tier end")?);
    }
    Ok(())
}
fn parse_gcs(bytes: &[u8]) -> Result<SourceDesign, String> {
    let mut reader = Reader::from_reader(bytes);
    reader.config_mut().check_end_names = true;
    let mut out = SourceDesign::new("GCS XML 1000");
    let mut stack: Vec<String> = vec![];
    let mut tier = None;
    let mut facet = None;
    let mut root = false;
    let mut event_count = 0usize;
    loop {
        let event = reader
            .read_event()
            .map_err(|e| format!("Invalid GCS XML: {e}"))?;
        event_count += 1;
        if event_count > 100_000 {
            return Err("GCS XML event limit exceeded.".into());
        }
        let empty = matches!(&event, Event::Empty(_));
        match event {
            Event::Start(e) | Event::Empty(e) => {
                let name = std::str::from_utf8(e.name().as_ref())
                    .map_err(|e| e.to_string())?
                    .to_owned();
                if stack.is_empty() {
                    if root || name != "GemCutStudio" {
                        return Err("Expected exactly one GemCutStudio root.".into());
                    }
                    root = true;
                }
                if stack.len() >= 32 {
                    return Err("GCS XML nesting exceeds 32 elements.".into());
                }
                let a = attrs(&e, &reader)?;
                xml_element(
                    &mut out,
                    &name,
                    a,
                    stack.last().map(String::as_str).unwrap_or(""),
                    &mut tier,
                    &mut facet,
                )?;
                if empty {
                    xml_end(&mut out, &name, &mut tier, &mut facet)?;
                } else {
                    stack.push(name);
                }
            }
            Event::End(e) => {
                let name = std::str::from_utf8(e.name().as_ref())
                    .map_err(|e| e.to_string())?
                    .to_owned();
                if stack.pop().as_deref() != Some(name.as_str()) {
                    return Err("Mismatched GCS XML nesting.".into());
                }
                xml_end(&mut out, &name, &mut tier, &mut facet)?;
            }
            Event::Decl(e) => {
                if e.version().map_err(|e| e.to_string())?.as_ref() != b"1.0" {
                    return Err("GCS requires XML version 1.0.".into());
                }
            }
            Event::DocType(_) => return Err("GCS DTD/entity declarations are unsupported.".into()),
            Event::Text(e) => {
                if e.as_ref().iter().any(|c| !c.is_ascii_whitespace()) {
                    out.warnings.push("GCS text content is retained in original source provenance but not interpreted as constraints.".into());
                }
            }
            Event::GeneralRef(_) => {
                return Err("Unexpected XML entity outside an attribute.".into());
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if !root || !stack.is_empty() || tier.is_some() || facet.is_some() {
        return Err("Incomplete GCS document.".into());
    }
    if !out.attributes.contains_key("version") {
        out.warnings.push("GCS omitted its schema version; version1000 structure was assumed and must be reviewed.".into());
    }
    if !out.attributes.contains_key("index.gear") {
        out.warnings
            .push("GCS omitted its index gear; default96 was used and must be reviewed.".into());
    }
    out.warnings.sort();
    out.warnings.dedup();
    out.finish()
}
fn decode_text(bytes: &[u8]) -> (String, bool) {
    if let Ok(s) = std::str::from_utf8(bytes) {
        return (s.trim_start_matches('\u{feff}').to_owned(), false);
    }
    const WINDOWS_1252: [char; 32] = [
        '€', '\u{fffd}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{fffd}', 'Ž',
        '\u{fffd}', '\u{fffd}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ',
        '\u{fffd}', 'ž', 'Ÿ',
    ];
    (
        bytes
            .iter()
            .map(|b| {
                if (0x80..=0x9f).contains(b) {
                    WINDOWS_1252[(*b - 0x80) as usize]
                } else {
                    char::from(*b)
                }
            })
            .collect(),
        true,
    )
}
fn header_info(out: &mut SourceDesign, headers: &[String], footers: &[String]) {
    for (i, text) in headers.iter().enumerate() {
        out.info.insert(format!("header{}", i + 1), text.clone());
    }
    if let Some(title) = headers.first() {
        out.info.insert("title".into(), title.clone());
    }
    for (i, text) in footers.iter().enumerate() {
        out.info.insert(format!("footer{}", i + 1), text.clone());
    }
}
fn parse_asc(bytes: &[u8]) -> Result<SourceDesign, String> {
    let (text, legacy) = decode_text(bytes);
    let mut out = SourceDesign::new("GemCad ASCII 5.0");
    if legacy {
        out.warnings.push(
            "Legacy ASC text decoded as Windows-1252; original bytes are retained separately."
                .into(),
        );
    }
    let mut lines = text.lines().peekable();
    let header = lines.next().ok_or("Empty ASC source")?.trim();
    if header != "GemCad 5.0" {
        return Err("Unsupported ASC header; expected GemCad 5.0.".into());
    }
    let mut signed_gear: i32 = 96;
    let mut reference = 0.;
    let mut saw_gear = false;
    let mut headers = vec![];
    let mut footers = vec![];
    let mut records: Vec<String> = vec![];
    for raw in lines {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let (key, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let rest = rest.trim();
        match key {
            "g" => {
                if saw_gear {
                    return Err("Duplicate ASC gear declaration.".into());
                }
                let mut words = rest.split_whitespace();
                signed_gear = words
                    .next()
                    .ok_or("Missing ASC gear")?
                    .parse()
                    .map_err(|_| "Invalid ASC gear")?;
                reference = words
                    .next()
                    .map(|v| number(v, "gear reference"))
                    .transpose()?
                    .unwrap_or(0.);
                saw_gear = true;
                if words.next().is_some() {
                    return Err("Unexpected ASC gear fields.".into());
                }
            }
            "y" | "I" => {
                out.attributes.insert(key.into(), rest.into());
                if key == "I" {
                    number(rest, "source refractive index")?;
                }
            }
            "H" => {
                if headers.len() >= 4 {
                    return Err("ASC supports at most four header records.".into());
                }
                headers.push(rest.into());
            }
            "F" => {
                if footers.len() >= 4 {
                    return Err("ASC supports at most four footer records.".into());
                }
                footers.push(rest.into());
            }
            "a" => {
                if records.len() >= MAX_TIERS {
                    return Err("ASC tier limit exceeded.".into());
                }
                records.push(rest.into());
            }
            _ => {
                if let Some(last) = records.last_mut() {
                    last.push(' ');
                    last.push_str(line);
                } else {
                    return Err(format!("Unsupported ASC record {key}."));
                }
            }
        }
    }
    let gear = signed_gear
        .checked_abs()
        .and_then(|v| u32::try_from(v).ok())
        .ok_or("Invalid signed gear")?;
    if !(3..=1_000_000).contains(&gear) {
        return Err("Source gear must be between 3 and 1,000,000.".into());
    }
    out.gear = gear;
    out.attributes
        .insert("signed_gear".into(), signed_gear.to_string());
    out.attributes
        .insert("gear_reference".into(), reference.to_string());
    if !saw_gear {
        out.warnings.push(
            "ASC omitted its gear; the documented/default 96 gear was used and must be reviewed."
                .into(),
        );
    }
    if signed_gear < 0 || reference != 0. {
        out.warnings.push("ASC handedness and gear-reference offset were applied to source-plane directions; authoring indices are derived from those directions.".into());
    }
    header_info(&mut out, &headers, &footers);
    for record in records {
        let mut words = record.split_whitespace();
        let angle = number(words.next().ok_or("Missing ASC angle")?, "cutting angle")?;
        let distance = number(
            words.next().ok_or("Missing ASC distance")?,
            "plane distance",
        )?;
        if angle.abs() > 90.000001 {
            return Err("ASC cutting angle exceeds 90 degrees.".into());
        }
        let pavilion = angle.is_sign_negative() || (angle == 0. && distance.is_sign_negative());
        if distance < 0. && angle != 0. {
            out.warnings.push("ASC uses a negative nonzero-angle mast; the oriented plane distance is retained as supplied.".into());
        }
        let mut t = SourceTier::new(format!("Tier {}", out.tiers.len() + 1));
        t.attributes.insert("angle".into(), angle.to_string());
        t.attributes.insert("distance".into(), distance.to_string());
        let mut indices = vec![];
        while let Some(word) = words.next() {
            match word {
                "n" => {
                    let name = words.next().ok_or("ASC name marker without a name")?;
                    if indices.is_empty() {
                        return Err("ASC name precedes any facet index.".into());
                    }
                    if t.name.starts_with("Tier ") {
                        t.name = name.into();
                    } else if t.name != name {
                        out.warnings.push(format!("ASC tier {} contains facet-specific labels retained in its source attributes.",t.name));
                    }
                    t.attributes
                        .insert(format!("name_at_{}", indices.len() - 1), name.into());
                }
                "G" => {
                    t.instructions = words.collect::<Vec<_>>().join(" ");
                    break;
                }
                _ => {
                    indices.push(number(word, "facet index")?);
                    if indices.len() > 360 {
                        return Err("ASC tier facet limit exceeded.".into());
                    }
                }
            }
        }
        if indices.is_empty() {
            return Err("ASC tier has no explicit indices.".into());
        }
        let a = angle.abs().to_radians();
        for index in indices {
            let phi = ((index - reference) * std::f64::consts::TAU / signed_gear as f64)
                .rem_euclid(std::f64::consts::TAU);
            let normal = Vec3::new(
                phi.sin() * a.sin(),
                -phi.cos() * a.sin(),
                if pavilion { -a.cos() } else { a.cos() },
            );
            let offset = if angle == 0. {
                distance.abs()
            } else {
                distance
            };
            let mut attributes = Attributes::new();
            attributes.insert("index".into(), index.to_string());
            t.facets.push(SourceFacet {
                normal,
                offset,
                vertices: vec![],
                index_angle: Some(phi.to_degrees()),
                attributes,
            });
        }
        out.tiers.push(t);
    }
    out.finish()
}
struct Binary<'a> {
    bytes: &'a [u8],
    at: usize,
}
impl<'a> Binary<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self
            .at
            .checked_add(n)
            .filter(|e| *e <= self.bytes.len())
            .ok_or("Truncated GEM record")?;
        let b = &self.bytes[self.at..end];
        self.at = end;
        Ok(b)
    }
    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    fn i32(&mut self) -> Result<i32, String> {
        Ok(i32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn f64(&mut self) -> Result<f64, String> {
        let v = f64::from_le_bytes(self.take(8)?.try_into().unwrap());
        if !v.is_finite() || v.abs() > 1e9 {
            return Err("Invalid GEM floating-point value.".into());
        }
        Ok(v)
    }
    fn point(&mut self) -> Result<Vec3, String> {
        Ok(Vec3::new(self.f64()?, -self.f64()?, self.f64()?))
    }
    fn string(&mut self) -> Result<(String, bool), String> {
        let length = self.u8()? as usize;
        Ok(decode_text(self.take(length)?))
    }
}
fn parse_gem(bytes: &[u8]) -> Result<SourceDesign, String> {
    let mut input = Binary { bytes, at: 0 };
    let mut out = SourceDesign::new("GemCad binary GEM");
    let mut current = None;
    let mut facet_count = 0;
    let mut legacy = false;
    loop {
        let x = input.f64()?;
        if x == -99999. {
            break;
        }
        let normal = Vec3::new(x, -input.f64()?, input.f64()?);
        let tier = input.i32()?;
        if !(0..=65535).contains(&tier) {
            return Err("Invalid GEM tier marker.".into());
        }
        if current != Some(tier) {
            if out.tiers.len() >= MAX_TIERS {
                return Err("GEM tier limit exceeded.".into());
            }
            let mut t = SourceTier::new(format!("Tier {tier}"));
            t.attributes.insert("source_tier".into(), tier.to_string());
            out.tiers.push(t);
            current = Some(tier);
        }
        let (text, old) = input.string()?;
        legacy |= old;
        let mut parts = text.splitn(2, '\t');
        let name = parts.next().unwrap_or_default().trim();
        let notes = parts.next().unwrap_or_default().trim();
        let t = out.tiers.last_mut().unwrap();
        if !name.is_empty() {
            if t.name.starts_with("Tier ") {
                t.name = name.into();
            } else if t.name != name {
                out.warnings.push(format!(
                    "GEM tier {} contains additional facet labels retained in source attributes.",
                    t.name
                ));
            }
        }
        if !notes.is_empty() {
            if t.instructions.is_empty() {
                t.instructions = notes.into();
            } else if t.instructions != notes {
                out.warnings.push(format!(
                    "GEM tier {} has differing facet notes retained in source attributes.",
                    t.name
                ));
            }
        }
        let mut vertices = vec![];
        loop {
            match input.i32()? {
                0 => break,
                1 => {
                    if vertices.len() >= MAX_VERTICES_PER_FACET {
                        return Err("GEM polygon limit exceeded.".into());
                    }
                    vertices.push(input.point()?);
                }
                _ => return Err("Unsupported GEM polygon marker.".into()),
            }
        }
        let mut attributes = Attributes::new();
        attributes.insert("label_and_notes".into(), text);
        t.facets.push(geometry(normal, vertices, None, attributes)?);
        facet_count += 1;
        if facet_count > MAX_FACETS || t.facets.len() > 360 {
            return Err("GEM facet limit exceeded.".into());
        }
    }
    let symmetry = input.i32()?;
    let mirror = input.i32()?;
    let signed_gear = input.i32()?;
    let ri = input.f64()?;
    let trailer_flag = input.i32()?;
    let reference = input.f64()?;
    if !(1..=3600).contains(&symmetry) || ![0, 1].contains(&mirror) {
        return Err("Invalid GEM symmetry trailer.".into());
    }
    let gear = signed_gear
        .checked_abs()
        .and_then(|v| u32::try_from(v).ok())
        .ok_or("Invalid GEM gear")?;
    out.gear = gear;
    for (k, v) in [
        ("symmetry", symmetry.to_string()),
        ("mirror", mirror.to_string()),
        ("signed_gear", signed_gear.to_string()),
        ("refractive_index", ri.to_string()),
        ("trailer_flag", trailer_flag.to_string()),
        ("gear_reference", reference.to_string()),
    ] {
        out.attributes.insert(k.into(), v);
    }
    let mut headers = vec![];
    let mut footers = vec![];
    for i in 0..8 {
        let (s, old) = input.string()?;
        legacy |= old;
        if i < 4 {
            headers.push(s)
        } else {
            footers.push(s)
        }
    }
    header_info(&mut out, &headers, &footers);
    if input.at < bytes.len() {
        out.warnings.push(format!("{} trailing GEM bytes (possibly preform data) are retained as provenance and are not applied as cutting geometry.",bytes.len()-input.at));
    }
    if legacy {
        out.warnings.push(
            "Legacy GEM text decoded as Windows-1252; original bytes are retained separately."
                .into(),
        );
    }
    out.warnings.push("GEM's Y axis was reflected into the common GCS import frame; no tooth rounding was applied.".into());
    out.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn gcs() -> Vec<u8> {
        include_bytes!("../tests/fixtures/interchange/manual_square.gcs").to_vec()
    }
    #[test]
    fn gcs_reads_actual_surface_offsets_instead_of_tier_mast() {
        let d = parse("gcs", &gcs()).unwrap();
        assert_eq!(d.tiers.len(), 4);
        assert_eq!(d.tiers.iter().map(|t| t.facets.len()).sum::<usize>(), 13);
        assert_eq!(d.info["title"], "Manual Square");
        assert_eq!(d.info["author"], "GemCraft");
        assert_eq!(d.gear, 96);
        let f = &d.tiers[0].facets[0];
        assert!((f.offset - 0.464449397).abs() < 1e-7);
        assert!((f.offset - number(&d.tiers[0].attributes["depth"], "depth").unwrap()).abs() > 0.1);
        assert!(f.normal.z < 0.);
        assert_eq!(f.index_angle, Some(180.));
        assert!(!d.tiers[0].instructions.is_empty());
    }
    #[test]
    fn gcs_fixture_parses_without_guessed_links_and_matches_its_source_design() {
        // Written from assets/examples/Manual Square.gemcraft by examples/write_gcs_fixture.rs.
        let d = parse("GCS", &gcs()).unwrap();
        assert_eq!(d.tiers.iter().map(|t| t.facets.len()).sum::<usize>(), 13);
        assert!(d.tiers.iter().all(|t| !t.facets.is_empty()));
        let names: Vec<_> = d.tiers.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["P1", "G1", "C1", "T"]);
        // Every facet keeps the direction it had in the GemCraft design.
        let p1 = &d.tiers[0].facets;
        assert!(
            p1.iter()
                .all(|f| (f.normal.z + 0.7313537016191706).abs() < 1e-12)
        );
    }
    #[test]
    fn gcs_unknown_metadata_flags_and_fractional_source_directions_are_preserved() {
        let text = String::from_utf8(gcs())
            .unwrap()
            .replace(
                "name=\"P1\"",
                "name=\"P&amp;1\" custom=\"keep me\" guide=\"false\"",
            )
            .replacen("guide=\"false\"", "", 1);
        // A non-tooth direction is source data, not an integer authoring field.
        let text = text.replacen("index_angle=\"180\"", "index_angle=\"1.2345\"", 1);
        let d = parse("gcs", text.as_bytes()).unwrap();
        assert_eq!(d.tiers[0].name, "P&1");
        assert_eq!(d.tiers[0].attributes["custom"], "keep me");
        assert_eq!(d.tiers[0].facets[0].index_angle, Some(1.2345));
    }
    #[test]
    fn gcs_guides_and_hidden_tiers_are_distinct() {
        let text = String::from_utf8(gcs()).unwrap().replacen(
            "visible=\"true\" guide=\"false\"",
            "visible=\"false\" guide=\"true\"",
            1,
        );
        let d = parse("gcs", text.as_bytes()).unwrap();
        assert!(d.tiers[0].guide);
        assert!(!d.tiers[0].visible);
        assert!(d.warnings.iter().any(|w| w.contains("guide")));
    }
    #[test]
    fn malformed_unsafe_xml_and_wrong_versions_are_rejected() {
        for text in [
            "<wrong/>",
            "<GemCutStudio version=\"9999\"/>",
            "<!DOCTYPE x [<!ENTITY y SYSTEM 'file:///secret'>]><GemCutStudio/>",
            "<GemCutStudio><tier></GemCutStudio>",
        ] {
            assert!(parse("gcs", text.as_bytes()).is_err());
        }
        let text = String::from_utf8(gcs())
            .unwrap()
            .replacen("nx=\"0\"", "nx=\"NaN\"", 1);
        assert!(parse("gcs", text.as_bytes()).is_err());
    }
    #[test]
    fn gcs_duplicate_attributes_and_nonplanar_facets_are_rejected() {
        let text =
            String::from_utf8(gcs())
                .unwrap()
                .replacen("gear=\"96\"", "gear=\"96\" gear=\"80\"", 1);
        assert!(parse("gcs", text.as_bytes()).is_err());
        assert!(
            geometry(
                Vec3::new(0., 0., 1.),
                vec![
                    Vec3::new(0., 0., 0.),
                    Vec3::new(1., 0., 0.),
                    Vec3::new(0., 1., 1.)
                ],
                None,
                Attributes::new()
            )
            .is_err()
        );
    }
    #[test]
    fn real_gem_and_asc_pairs_have_matching_exact_plane_geometry() {
        for name in ["SRB", "CubeIllusionTri"] {
            let a = parse(
                "asc",
                &std::fs::read(format!("tests/fixtures/interchange/{name}.asc")).unwrap(),
            )
            .unwrap();
            let b = parse(
                "gem",
                &std::fs::read(format!("tests/fixtures/interchange/{name}.gem")).unwrap(),
            )
            .unwrap();
            assert_eq!(a.gear, b.gear);
            assert_eq!(a.tiers.len(), b.tiers.len());
            for (ta, tb) in a.tiers.iter().zip(&b.tiers) {
                assert_eq!(ta.facets.len(), tb.facets.len());
                for (fa, fb) in ta.facets.iter().zip(&tb.facets) {
                    assert!(
                        (fa.normal - fb.normal).length() < 1e-6,
                        "{name} {} {:?} {:?}",
                        ta.name,
                        fa.normal,
                        fb.normal
                    );
                    assert!((fa.offset - fb.offset).abs() < 1e-8);
                }
            }
            assert_eq!(a.info["title"], b.info["title"]);
        }
    }
    #[test]
    fn real_asymmetric_triangle_keeps_signed_gear_reference_and_explicit_counts() {
        let d = parse(
            "asc",
            include_bytes!("../tests/fixtures/interchange/CubeIllusionTri.asc"),
        )
        .unwrap();
        assert_eq!(d.gear, 96);
        assert_eq!(d.attributes["signed_gear"], "-96");
        assert_eq!(d.attributes["gear_reference"], "48");
        assert_eq!(d.tiers.len(), 10);
        assert_eq!(d.tiers.iter().map(|t| t.facets.len()).sum::<usize>(), 51);
        assert!(d.tiers[0].facets[0].normal.y > 0.);
        assert_eq!(d.tiers[1].facets.len(), 6);
    }
    #[test]
    fn asc_continuations_numeric_names_notes_and_fractional_indices_are_retained() {
        let text=b"GemCad 5.0\ng 96 0\ny 4 n\nH Own test\na -45 0.8 0.5 n 1\n24.5 48.5\n72.5 G Cut to selected meet\nF A footnote\n";
        let d = parse("asc", text).unwrap();
        let t = &d.tiers[0];
        assert_eq!(t.name, "1");
        assert_eq!(t.facets.len(), 4);
        assert_eq!(t.instructions, "Cut to selected meet");
        assert_eq!(t.facets[0].attributes["index"], "0.5");
        assert_eq!(d.info["footer1"], "A footnote");
    }
    #[test]
    fn asc_culet_and_table_do_not_depend_on_file_order() {
        let d=parse("asc",b"GemCad 5.0\ng 96 0\na 0 -0.4 96 n Culet\na -0 0.5 96 n OtherCulet\na 0 0.6 96 n Table\n").unwrap();
        assert!(d.tiers[0].facets[0].normal.z < 0.);
        assert!(d.tiers[1].facets[0].normal.z < 0.);
        assert!(d.tiers[2].facets[0].normal.z > 0.);
        assert_eq!(d.tiers[0].facets[0].offset, 0.4);
    }
    #[test]
    fn asc_bad_fields_and_unknown_records_fail_instead_of_fabricating_facets() {
        for text in [
            "GemCad 4.0\ng 96 0\na -45 .8 0",
            "GemCad 5.0\ng 0 0\na -45 .8 0",
            "GemCad 5.0\ng 96 0\na -45 NaN 0",
            "GemCad 5.0\ng 96 0\na 100 .8 0",
            "GemCad 5.0\ng 96 0\na -45 .8 n name",
            "GemCad 5.0\ng 96 0\na -45 .8 0\nunsupported record",
        ] {
            assert!(parse("asc", text.as_bytes()).is_err(), "{text}");
        }
    }
    #[test]
    fn legacy_text_decoding_is_explicit_and_never_executes_entities() {
        let d = parse("asc", b"GemCad 5.0\ng 96 0\nH Caf\xe9\na -45 .8 0 n P1\n").unwrap();
        assert_eq!(d.info["title"], "Caf\u{e9}");
        assert!(d.warnings.iter().any(|w| w.contains("Windows-1252")));
    }
    #[test]
    fn gem_truncation_and_invalid_markers_never_panic_or_return_partial_geometry() {
        let data = include_bytes!("../tests/fixtures/interchange/SRB.gem");
        for n in [0, 1, 7, 24, 28, 30, 100, data.len() - 1] {
            assert!(parse("gem", &data[..n]).is_err());
        }
        let mut bad = data.to_vec();
        let first_marker = 29 + bad[28] as usize;
        bad[first_marker..first_marker + 4].copy_from_slice(&2i32.to_le_bytes());
        assert!(parse("gem", &bad).is_err());
        let mut bad = data.to_vec();
        bad[..8].copy_from_slice(&f64::NAN.to_le_bytes());
        assert!(parse("gem", &bad).is_err());
    }
    #[test]
    fn gem_trailing_preform_bytes_are_reported_and_not_added_to_design() {
        let mut data = include_bytes!("../tests/fixtures/interchange/SRB.gem").to_vec();
        data.extend_from_slice(b"preform");
        let d = parse("gem", &data).unwrap();
        assert_eq!(d.tiers.len(), 7);
        assert!(d.warnings.iter().any(|w| w.contains("trailing GEM bytes")));
    }
    #[test]
    fn input_and_tier_limits_are_enforced_before_geometry_mapping() {
        assert!(parse("gcs", &vec![b' '; MAX_SOURCE_BYTES + 1]).is_err());
        assert!(parse("txt", b"data").is_err());
        let mut text = "GemCad 5.0\ng 96 0\n".to_owned();
        for _ in 0..257 {
            text.push_str("a -45 .8 0\n");
        }
        assert!(parse("asc", text.as_bytes()).is_err());
    }
    #[test]
    fn unsupported_authoring_gears_remain_source_data_for_explicit_review() {
        let d = parse("asc", b"GemCad 5.0\ng 10000 0\na -45 .8 1\n").unwrap();
        assert_eq!(d.gear, 10000);
        assert!(
            d.warnings
                .iter()
                .any(|w| w.contains("available standard gear"))
        );
        let text = String::from_utf8(gcs())
            .unwrap()
            .replace("gear=\"96\"", "gear=\"10000\"");
        assert_eq!(parse("gcs", text.as_bytes()).unwrap().gear, 10000);
    }
    #[test]
    fn synthetic_off_tooth_fixture_keeps_source_positions_without_rounding() {
        let d = parse(
            "asc",
            include_bytes!("../tests/fixtures/interchange/off_tooth.asc"),
        )
        .unwrap();
        assert_eq!(d.tiers.len(), 4);
        assert_eq!(d.tiers[0].facets[0].attributes["index"], "1.2");
        assert!((d.tiers[0].facets[0].index_angle.unwrap() - 4.5).abs() < 1e-12);
        assert_eq!(d.gear, 96);
    }
}
