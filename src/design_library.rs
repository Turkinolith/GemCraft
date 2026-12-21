//! Portable index shared by the desktop library and MCP.
use crate::{file_access, parametric::Document, persistence};
use serde::{Deserialize, Serialize};
use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
pub struct Band {
    pub min: f64,
    pub max: Option<f64>,
}

impl Band {
    pub fn exact(value: f64) -> Self {
        Self {
            min: value,
            max: Some(value),
        }
    }

    fn overlaps(self, query: Self) -> bool {
        self.max.is_none_or(|end| end >= query.min) && query.max.is_none_or(|end| end >= self.min)
    }

    fn validate(self) -> bool {
        self.min.is_finite()
            && self.min >= 0.0
            && self
                .max
                .is_none_or(|max| max.is_finite() && max >= self.min)
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Imported,
    Reconstructed,
    NeedsReconstruction,
    ImportFailed,
    MissingSource,
}

impl Status {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Imported => "Imported",
            Self::Reconstructed => "Reconstructed",
            Self::NeedsReconstruction => "Needs reconstruction",
            Self::ImportFailed => "Import needs review",
            Self::MissingSource => "Source unavailable",
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Entry {
    pub id: String,
    pub title: String,
    pub author: String,
    pub author_last: String,
    pub outline: String,
    pub ri: Vec<Band>,
    pub length_width: Option<Band>,
    pub gear: Option<u32>,
    pub facets: Option<Band>,
    pub source_url: String,
    pub source_asset_url: Option<String>,
    pub references: Vec<String>,
    pub design: Option<String>,
    pub status: Status,
    pub note: String,
}

impl Entry {
    pub fn source_page(&self) -> Option<&str> {
        let url = self.source_url.as_str();
        ([
            "https://www.gemologyproject.com/wiki/",
            "https://gemologyproject.com/wiki/",
        ]
        .iter()
        .any(|prefix| url.starts_with(prefix))
            && !url.chars().any(char::is_control))
        .then_some(url)
    }
}

/// Broad outline families for browsing, in display order. Every catalog
/// outline belongs to exactly one; see [`shape_family`].
pub const SHAPES: [&str; 14] = [
    "Round",
    "Oval",
    "Cushion",
    "Square",
    "Rectangle",
    "Octagon",
    "Hexagon",
    "Pentagon",
    "Triangle",
    "Pear",
    "Navette",
    "Heart",
    "Shield",
    "Other",
];

/// The broad family of a catalog outline. Close variants share a family
/// (trillion with triangle, drop with pear, marquise with navette); anything
/// unrecognised or unlabelled is "Other".
pub fn shape_family(outline: &str) -> &'static str {
    let o = outline.trim().to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| o.contains(w));
    if has(&["round", "circle", "brilliant"]) {
        "Round"
    } else if has(&["oval"]) {
        "Oval"
    } else if has(&["cushion"]) {
        "Cushion"
    } else if has(&["square", "princess"]) {
        "Square"
    } else if has(&["rectangle", "rectangular", "emerald", "baguette"]) {
        "Rectangle"
    } else if has(&["octagon"]) {
        "Octagon"
    } else if has(&["hexagon"]) {
        "Hexagon"
    } else if has(&["pentagon"]) {
        "Pentagon"
    } else if has(&["triangle", "trillion", "trilliant"]) {
        "Triangle"
    } else if has(&["pear", "drop"]) {
        "Pear"
    } else if has(&["navette", "marquise"]) {
        "Navette"
    } else if has(&["heart"]) {
        "Heart"
    } else if has(&["shield"]) {
        "Shield"
    } else {
        "Other"
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Query {
    pub title: String,
    pub author_last: String,
    /// Text the catalog's outline label must contain.
    pub outline: String,
    /// Broad families from [`SHAPES`]; empty means every shape.
    pub shapes: Vec<String>,
    pub ri: Option<Band>,
    pub length_width: Option<Band>,
    pub gear: Option<u32>,
    pub facets: Option<Band>,
    pub openable_only: bool,
}

pub struct Catalog {
    root: PathBuf,
    pub entries: Vec<Entry>,
}

impl Catalog {
    pub fn load(folder: &Path) -> Result<Self, String> {
        let root = folder
            .canonicalize()
            .map_err(|e| format!("Design Library folder: {e}"))?;
        let (file, _) = file_access::open_scoped(&root, Path::new("catalog.json"))
            .map_err(|e| format!("Cannot open catalog.json: {e}"))?;
        let bytes = file_access::read(file, 16 * 1024 * 1024, "Catalog exceeds 16 MiB.")?;
        let entries: Vec<Entry> =
            serde_json::from_slice(&bytes).map_err(|e| format!("Invalid catalog: {e}"))?;
        if entries.len() > 10_000 {
            return Err("Catalog exceeds 10,000 entries.".into());
        }
        let mut ids = std::collections::HashSet::new();
        for entry in &entries {
            if entry.id.is_empty()
                || !entry
                    .id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
                || !ids.insert(&entry.id)
            {
                return Err("Catalog contains an invalid or duplicate design ID.".into());
            }
            if entry.id.len() > 128
                || entry.title.len() > 1024
                || [&entry.author, &entry.author_last, &entry.outline]
                    .iter()
                    .any(|text| text.len() > 512)
                || entry.note.len() > 8192
                || entry.references.len() > 128
                || entry.ri.len() > 64
                || entry.source_url.len() > 4096
                || entry
                    .source_asset_url
                    .as_ref()
                    .is_some_and(|url| url.len() > 4096)
                || entry
                    .references
                    .iter()
                    .any(|reference| reference.len() > 1024)
                || entry.design.as_ref().is_some_and(|path| path.len() > 1024)
            {
                return Err("Catalog contains an entry exceeding its field limits.".into());
            }
        }
        Ok(Self { root, entries })
    }

    pub fn search(&self, query: &Query) -> Result<Vec<&Entry>, String> {
        if ![query.ri, query.length_width, query.facets]
            .into_iter()
            .flatten()
            .all(Band::validate)
        {
            return Err("Enter finite, ordered search ranges.".into());
        }
        if query.shapes.len() > SHAPES.len()
            || query.shapes.iter().any(|s| !SHAPES.contains(&s.as_str()))
        {
            return Err(format!("Shapes must be from: {}.", SHAPES.join(", ")));
        }
        let title = query.title.trim().to_lowercase();
        let author = query.author_last.trim().to_lowercase();
        let outline = query.outline.trim().to_lowercase();
        Ok(self
            .entries
            .iter()
            .filter(|entry| {
                (!query.openable_only || entry.design.is_some())
                    && entry.title.to_lowercase().contains(&title)
                    && entry.author_last.to_lowercase().contains(&author)
                    && entry.outline.to_lowercase().contains(&outline)
                    && (query.shapes.is_empty()
                        || query
                            .shapes
                            .iter()
                            .any(|s| s == shape_family(&entry.outline)))
                    && query.gear.is_none_or(|gear| entry.gear == Some(gear))
                    && query
                        .ri
                        .is_none_or(|wanted| entry.ri.iter().any(|band| band.overlaps(wanted)))
                    && query.length_width.is_none_or(|wanted| {
                        entry.length_width.is_some_and(|band| band.overlaps(wanted))
                    })
                    && query
                        .facets
                        .is_none_or(|wanted| entry.facets.is_some_and(|band| band.overlaps(wanted)))
            })
            .collect())
    }

    pub fn design_path(&self, id: &str) -> Result<PathBuf, String> {
        self.design_file(id).map(|(_, path)| path)
    }

    pub fn open_design(&self, id: &str) -> Result<Document, String> {
        persistence::load_file(self.design_file(id)?.0)
    }

    fn design_file(&self, id: &str) -> Result<(File, PathBuf), String> {
        let entry = self
            .entries
            .iter()
            .find(|entry| entry.id == id)
            .ok_or("Unknown design ID.")?;
        let relative = Path::new(
            entry
                .design
                .as_deref()
                .ok_or("No native design is available for this record.")?,
        );
        if relative
            .extension()
            .is_none_or(|ext| !ext.eq_ignore_ascii_case("gemcraft"))
        {
            return Err("Design Library entries must point to native .gemcraft files.".into());
        }
        let (file, path) = file_access::open_scoped(&self.root, relative)?;
        if path
            .extension()
            .is_none_or(|ext| !ext.eq_ignore_ascii_case("gemcraft"))
        {
            return Err("Catalog design resolves to a different file type.".into());
        }
        Ok((file, path))
    }

    pub fn reference_path(&self, entry: &Entry, index: usize) -> Result<PathBuf, String> {
        let relative = Path::new(
            entry
                .references
                .get(index)
                .ok_or("Unknown reference file.")?,
        );
        let extension = relative.extension().and_then(|ext| ext.to_str());
        if !matches!(
            extension,
            Some("pdf" | "jpg" | "jpeg" | "png" | "gif" | "webp")
        ) {
            return Err("This reference has an unsupported file type.".into());
        }
        let (mut file, path) = file_access::open_scoped(&self.root, relative)?;
        if path.extension().and_then(|ext| ext.to_str()) != extension {
            return Err("This reference points to a different file type.".into());
        }
        let mut header = [0; 12];
        file.read_exact(&mut header)
            .map_err(|e| format!("Cannot read reference: {e}"))?;
        let valid = match extension {
            Some("pdf") => header.starts_with(b"%PDF-"),
            Some("jpg" | "jpeg") => header.starts_with(b"\xFF\xD8\xFF"),
            Some("png") => header.starts_with(b"\x89PNG\r\n\x1A\n"),
            Some("gif") => header.starts_with(b"GIF87a") || header.starts_with(b"GIF89a"),
            Some("webp") => header.starts_with(b"RIFF") && header.ends_with(b"WEBP"),
            _ => false,
        };
        if !valid {
            return Err("The reference contents do not match its file type.".into());
        }
        Ok(path)
    }
}

#[cfg(test)]
mod shape_tests {
    use super::*;

    fn entry(id: &str, outline: &str) -> Entry {
        Entry {
            id: id.into(),
            title: id.into(),
            author: String::new(),
            author_last: String::new(),
            outline: outline.into(),
            ri: vec![],
            length_width: None,
            gear: Some(96),
            facets: None,
            source_url: String::new(),
            source_asset_url: None,
            references: vec![],
            design: None,
            status: serde_json::from_value(serde_json::json!("missing_source")).unwrap(),
            note: String::new(),
        }
    }

    #[test]
    fn every_catalog_outline_has_one_broad_family() {
        for (outline, family) in [
            ("Round", "Round"),
            ("Cushion", "Cushion"),
            ("Square", "Square"),
            ("Rectangle", "Rectangle"),
            ("Trillion", "Triangle"),
            ("Triangle", "Triangle"),
            ("Drop", "Pear"),
            ("Pear", "Pear"),
            ("Navette", "Navette"),
            ("Marquise", "Navette"),
            ("Shield", "Shield"),
            ("Heart", "Heart"),
            ("Pentagon", "Pentagon"),
            ("Hexagon", "Hexagon"),
            ("Octagon", "Octagon"),
            ("Oval", "Oval"),
            ("Other", "Other"),
            ("", "Other"),
        ] {
            assert_eq!(shape_family(outline), family, "{outline}");
            assert!(SHAPES.contains(&family));
        }
    }

    #[test]
    fn shape_filter_matches_any_chosen_family_and_rejects_unknown_names() {
        let catalog = Catalog {
            root: PathBuf::new(),
            entries: vec![
                entry("a", "Round"),
                entry("b", "Trillion"),
                entry("c", "Triangle"),
                entry("d", "Shield"),
                entry("e", ""),
            ],
        };
        let ids = |shapes: &[&str]| {
            let query = Query {
                shapes: shapes.iter().map(|s| s.to_string()).collect(),
                ..Default::default()
            };
            catalog
                .search(&query)
                .unwrap()
                .iter()
                .map(|e| e.id.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(&[]).len(), 5);
        assert_eq!(ids(&["Triangle"]), ["b", "c"]);
        assert_eq!(ids(&["Round", "Shield"]), ["a", "d"]);
        assert_eq!(ids(&["Other"]), ["e"]);
        let bad = Query {
            shapes: vec!["Blob".into()],
            ..Default::default()
        };
        assert!(catalog.search(&bad).is_err());
    }
}
