//! Convert a cached Gemology Project inventory with the official import path.
use gemcraft::{
    design_library::{Band, Entry, Status},
    file_access,
    geometry::{CutSpec, Side},
    imports, interchange,
    material::GemMaterial,
    parametric::{Document, Facet, MM_PER_UNIT, Tier},
    persistence,
    size_yield::Measurements,
};
use serde::Deserialize;
use std::{collections::HashSet, fs, path::Path};

#[derive(Deserialize)]
struct Inventory {
    records: Vec<Record>,
}

#[derive(Deserialize)]
struct Record {
    id: String,
    title: String,
    page_url: String,
    heading: String,
    categories: Vec<String>,
    files: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    url: Option<String>,
    path: Option<String>,
    error: Option<String>,
}

impl Asset {
    fn extension(&self) -> String {
        Path::new(&self.name)
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_lowercase()
    }
}

fn parse_band(text: &str) -> Option<Band> {
    if let Some(min) = text.trim().strip_suffix("and up") {
        return Some(Band {
            min: min.trim().parse().ok()?,
            max: None,
        });
    }
    if let Some((min, max)) = text.split_once('-') {
        return Some(Band {
            min: min.trim().parse().ok()?,
            max: Some(max.trim().parse().ok()?),
        });
    }
    Some(Band::exact(text.trim().parse().ok()?))
}

fn entry(record: &Record) -> Entry {
    let title_text = record.title.replace(['–', '—'], "-");
    let (prefix, title) = title_text
        .split_once(" - ")
        .or_else(|| {
            title_text
                .strip_prefix("Henk Prins ")
                .map(|title| ("Henk Prins", title.trim_start_matches('-').trim()))
        })
        .or_else(|| {
            title_text
                .strip_prefix("Castelblanco- ")
                .map(|title| ("Castelblanco", title))
        })
        .unwrap_or(("", &title_text));
    let author_last = prefix.split_whitespace().last().unwrap_or_default();
    let author = record
        .heading
        .rsplit(" - ")
        .find(|part| {
            !author_last.is_empty()
                && part
                    .split_whitespace()
                    .last()
                    .is_some_and(|last| last.eq_ignore_ascii_case(author_last))
        })
        .filter(|part| part.trim() != title)
        .unwrap_or(prefix)
        .trim()
        .to_owned();
    let category = |prefix| {
        record
            .categories
            .iter()
            .find_map(|item| item.strip_prefix(prefix))
    };
    let references: Vec<_> = record
        .files
        .iter()
        .filter(|asset| !matches!(asset.extension().as_str(), "gcs" | "gem" | "asc"))
        .filter_map(|asset| asset.path.clone())
        .collect();
    let status = if references.is_empty() {
        Status::MissingSource
    } else {
        Status::NeedsReconstruction
    };
    Entry {
        id: record.id.clone(),
        title: title.into(),
        author,
        author_last: author_last.into(),
        outline: category("Design Shape ").unwrap_or_default().into(),
        ri: record
            .categories
            .iter()
            .filter_map(|item| item.strip_prefix("RI = "))
            .filter_map(parse_band)
            .collect(),
        length_width: category("L/W = ").and_then(parse_band),
        gear: category("Gear = ").and_then(|s| s.trim().parse().ok()),
        facets: record
            .categories
            .iter()
            .find_map(|item| item.strip_suffix(" Facets").and_then(parse_band)),
        source_url: record.page_url.clone(),
        source_asset_url: None,
        references,
        design: None,
        status,
        note: String::new(),
    }
}

fn convert(root: &Path, mut item: Entry, asset: &Asset) -> Result<Entry, String> {
    let relative = asset.path.as_deref().ok_or_else(|| {
        asset
            .error
            .clone()
            .unwrap_or_else(|| "Missing source file".into())
    })?;
    let (file, _) = file_access::open_scoped(root, Path::new(relative))?;
    let bytes = file_access::read(
        file,
        interchange::MAX_SOURCE_BYTES as u64,
        "Source exceeds the import size limit.",
    )?;
    let format = asset.extension();
    let source = interchange::parse(&format, &bytes)?;
    let candidate = imports::from_bytes(&format, &asset.name, &bytes)?;
    let mut doc = candidate.document;
    doc.solid.validate_closed()?;
    if !doc.is_valid() {
        return Err("The source did not produce a valid construction.".into());
    }
    let ri = source
        .attributes
        .get("refractive_index")
        .or_else(|| source.info.get("refractive_index"))
        .and_then(|s| s.parse::<f32>().ok())
        .filter(|n| (1.0..=3.0).contains(n));
    if let Some(ior) = ri {
        if item.ri.is_empty() {
            item.ri.push(Band::exact(f64::from(ior)));
        }
        doc.set_material(
            GemMaterial {
                name: "Custom".into(),
                ior,
                dispersion_bg: 0.0,
                specific_gravity: None,
                custom_sg: false,
                color: [255; 3],
            },
            false,
        )?;
    }
    if !item.author.is_empty() {
        doc.metadata.author.clone_from(&item.author);
    } else {
        if doc.metadata.author.is_empty()
            && let Some(credit) = doc.metadata.headers.iter().find_map(|line| {
                line.trim()
                    .strip_prefix("by ")
                    .or_else(|| line.trim().strip_prefix("By "))
            })
        {
            doc.metadata.author = credit
                .split_once(" (")
                .map_or(credit, |(name, _)| name)
                .trim()
                .into();
        }
        item.author.clone_from(&doc.metadata.author);
        item.author_last = item
            .author
            .split_whitespace()
            .last()
            .unwrap_or_default()
            .into();
        if doc.title != item.title && !doc.title.is_empty() && doc.title != "(unnamed)" {
            item.title = format!("{} ({})", doc.title, item.title);
        }
    }
    if !item.outline.is_empty() {
        doc.metadata.shape.clone_from(&item.outline);
    }
    doc.title.clone_from(&item.title);
    if let Some(record) = &mut doc.imported {
        record
            .notes
            .push(format!("Catalog source {}", item.source_url));
    }
    item.gear = Some(source.gear);
    item.source_asset_url.clone_from(&asset.url);
    item.status = Status::Imported;
    item.note = match (item.id.as_str(), relative) {
        ("gp-4705", "source/files/bc9150cf1ad66b9c42e9e08d791a9bd70b65246d.gem") |
        ("gp-4578", "source/files/9a458eb069867eacf9285b084fbe3b098eda1f90.gem") |
        ("gp-5263", "source/files/023f3a74af691454e9745f55c948e6a1ff75c08d.gem") =>
            "Closed geometry and native round trip verified. Crown, pavilion and profile diagrams match the source sheet.",
        _ => "Closed geometry and native round trip verified. Visual comparison with source is pending.",
    }.into();
    save(root, item, &doc)
}

fn save(root: &Path, mut item: Entry, doc: &Document) -> Result<Entry, String> {
    let m = Measurements::from_document(doc)?;
    let ratio = m.length.max(m.width) / m.length.min(m.width);
    item.length_width = Some(Band::exact((ratio * 1000.).round() / 1000.));
    item.facets = Some(Band::exact(doc.solid.faces.len() as f64));
    let filename = format!("designs/{}.gemcraft", item.id);
    let native = persistence::encode(doc)?;
    let reopened = persistence::decode(&native)?;
    if reopened.solid != doc.solid {
        return Err("Native round trip changed the geometry.".into());
    }
    persistence::atomic_write(&root.join(&filename), &native, false).map_err(|e| e.to_string())?;
    item.design = Some(filename);
    Ok(item)
}

struct NonaryDiagram {
    hash: &'static str,
    gear: u32,
    main: [u32; 9],
    split_teeth: u32,
    split_angle: f64,
    half_gap: f64,
    plan_y: [f64; 2],
    side_y: [f64; 5],
    ratio: f64,
    volume: f64,
}

// Measurements in PDF points from the crown and elevation drawings on page 1.
const NONARY_DIAGRAMS: [NonaryDiagram; 2] = [
    NonaryDiagram {
        hash: "cebd79ac99de251bc902e20df04c3dc675642da8.pdf",
        gear: 120,
        main: [0, 13, 27, 40, 53, 67, 80, 93, 107],
        split_teeth: 3,
        split_angle: 44.,
        half_gap: 21.,
        plan_y: [42.84733, 186.47977],
        side_y: [233.77477, 241.87477, 256.41733, 265.96477, 328.46233],
        ratio: 1.007,
        volume: 0.235,
    },
    NonaryDiagram {
        hash: "1b13284ac71e6565ab73cc1973e1ccb5ccd87cba.pdf",
        gear: 72,
        main: [0, 8, 16, 24, 32, 40, 48, 56, 64],
        split_teeth: 2,
        split_angle: 44.30,
        half_gap: 20.,
        plan_y: [63.44233, 167.63233],
        side_y: [234.26977, 240.17233, 250.76977, 258.11977, 303.56233],
        ratio: 1.015,
        volume: 0.240,
    },
];

fn reconstruct_nonary(
    root: &Path,
    item: Entry,
    source: &Asset,
    drawing: &NonaryDiagram,
) -> Result<Entry, String> {
    let width = drawing.plan_y[1] - drawing.plan_y[0];
    let scale = 10. / width;
    let girdle_apothem = width / (1. + 1. / drawing.half_gap.to_radians().cos());
    let [table, crown_break, girdle_top, pavilion_break, culet] = drawing.side_y;
    let pavilion_height = culet - girdle_top;
    let pavilion_split = pavilion_break - girdle_top;
    let crown_split = girdle_top - crown_break;
    let table_height = girdle_top - table;
    let main = drawing.main;
    let mut split: Vec<_> = main
        .into_iter()
        .flat_map(|tooth| {
            [
                (tooth + drawing.gear - drawing.split_teeth) % drawing.gear,
                (tooth + drawing.split_teeth) % drawing.gear,
            ]
        })
        .collect();
    split.sort_unstable();
    let crown_split_radius = girdle_apothem - crown_split / 40_f64.to_radians().tan();
    let split_phi =
        std::f64::consts::TAU * f64::from(drawing.split_teeth) / f64::from(drawing.gear);
    let split_angle = drawing.split_angle.to_radians();
    let split_offset =
        girdle_apothem * split_phi.cos() * split_angle.sin() + pavilion_split * split_angle.cos();
    let tiers = [
        (
            "P1",
            Side::Pavilion,
            42.,
            pavilion_height * 42_f64.to_radians().cos(),
            &main[..],
            "Cut to center point.",
        ),
        (
            "G1",
            Side::Pavilion,
            90.,
            girdle_apothem,
            &main[..],
            "Level girdle.",
        ),
        (
            "P2",
            Side::Pavilion,
            drawing.split_angle,
            split_offset,
            &split[..],
            "Meet P1 and G1.",
        ),
        (
            "C1",
            Side::Crown,
            40.,
            girdle_apothem * 40_f64.to_radians().sin(),
            &main[..],
            "Level girdle.",
        ),
        (
            "C2",
            Side::Crown,
            25.,
            crown_split_radius * 25_f64.to_radians().sin()
                + crown_split * 25_f64.to_radians().cos(),
            &main[..],
            "Cut until 25% of C1 remains.",
        ),
        (
            "T",
            Side::Crown,
            0.,
            table_height,
            &[0][..],
            "Cut to match the diagram's table width.",
        ),
    ];
    save_reconstruction(
        root,
        item,
        source,
        &DiagramModel {
            gear: drawing.gear,
            scale,
            ri: 1.540,
            ri_range: [1.540, 1.650],
            facets: 55,
            ratio: drawing.ratio,
            volume: drawing.volume,
            tiers: &tiers,
        },
    )
}

fn reconstruct_neutrino(root: &Path, item: Entry, source: &Asset) -> Result<Entry, String> {
    // Plan and elevation coordinates in Shifter55's Neutrino PDF, page 1.
    let width = 170.925 - 63.44256;
    let half_height = (353.34 - 205.76256) / 2.;
    let point_depth = half_height * 55_f64.to_radians().cos();
    let girdle_depth = (168.83233 - 117.13477) * 21_f64.to_radians().cos();
    let tiers = [
        (
            "P1",
            Side::Pavilion,
            55.,
            point_depth,
            &[0, 40, 80][..],
            "Cut to center point.",
        ),
        (
            "G1",
            Side::Pavilion,
            90.,
            girdle_depth,
            &[7, 33, 47, 73, 87, 113][..],
            "Initially cut enough to realign the gear after transfer. Finish after transfer.",
        ),
        (
            "C1",
            Side::Crown,
            55.,
            point_depth,
            &[0, 40, 80][..],
            "Meet P1 and G1.",
        ),
    ];
    save_reconstruction(
        root,
        item,
        source,
        &DiagramModel {
            gear: 120,
            scale: 10. / width,
            ri: 1.760,
            ri_range: [1.70, 2.14],
            facets: 12,
            ratio: 1.058,
            volume: 0.462,
            tiers: &tiers,
        },
    )
}

type DiagramTier<'a> = (&'a str, Side, f64, f64, &'a [u32], &'a str);

struct DiagramModel<'a> {
    gear: u32,
    scale: f64,
    ri: f32,
    ri_range: [f64; 2],
    facets: usize,
    ratio: f64,
    volume: f64,
    tiers: &'a [DiagramTier<'a>],
}

fn save_reconstruction(
    root: &Path,
    mut item: Entry,
    source: &Asset,
    model: &DiagramModel<'_>,
) -> Result<Entry, String> {
    let mut a = Document::default().authoring();
    a.title.clone_from(&item.title);
    a.gear = model.gear;
    a.rough_mm = [18.; 3];
    a.metadata.author.clone_from(&item.author);
    a.metadata.shape.clone_from(&item.outline);
    a.metadata.material.ior = model.ri;
    a.metadata.material.name = "Custom".into();
    a.metadata.ri_range = Some(model.ri_range);
    a.metadata.comments = format!(
        "Reconstructed from the dimensioned vector diagram and cutting table on page 1. Depths are approximate. {}",
        item.source_url
    );
    for &(name, side, angle, depth, teeth, instructions) in model.tiers {
        let id = a.next_id;
        a.next_id += 1;
        let facets = teeth
            .iter()
            .map(|&tooth| {
                let id = a.next_id;
                a.next_id += 1;
                Facet {
                    id,
                    tooth,
                    frosted: false,
                    source: None,
                }
            })
            .collect();
        a.tiers.push(Tier {
            id,
            name: name.into(),
            instructions: instructions.into(),
            hidden: false,
            preform: false,
            spec: CutSpec {
                side,
                angle,
                offset: depth * model.scale / MM_PER_UNIT,
                index: teeth[0],
                gear: model.gear,
                symmetry: teeth.len() as u32,
            },
            facets,
            meets: vec![],
            override_depth: false,
            planes: vec![],
            error: None,
        });
        a.instruction_order.push(id);
    }
    let doc = Document::from_authoring(a)?;
    let measurements = Measurements::from_document(&doc)?;
    let width_mm = measurements.length.min(measurements.width);
    let ratio = measurements.length.max(measurements.width) / width_mm;
    let volume_ratio = measurements.volume / width_mm.powi(3);
    if !doc.is_valid()
        || doc.solid.faces.len() != model.facets
        || (ratio - model.ratio).abs() > 0.003
        || (volume_ratio - model.volume).abs() > 0.003
    {
        return Err(format!(
            "Reconstruction differs from the diagram: {} faces, L/W {ratio:.4}, volume/W³ {volume_ratio:.4}.",
            doc.solid.faces.len()
        ));
    }
    doc.solid.validate_closed()?;
    item.gear = Some(model.gear);
    item.source_asset_url.clone_from(&source.url);
    item.status = Status::Reconstructed;
    item.note = format!(
        "Reconstructed from the {}-tooth PDF. Matches {} facets, L/W {ratio:.3}, and volume/W³ {volume_ratio:.3}. Depths are approximate and taken from its vector drawings.",
        model.gear, model.facets,
    );
    save(root, item, &doc)
}

fn build(root: &Path) -> Result<(), String> {
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    let (inventory_file, _) = file_access::open_scoped(&root, Path::new("inventory.json"))?;
    let bytes = file_access::read(
        inventory_file,
        16 * 1024 * 1024,
        "Library inventory exceeds 16 MiB.",
    )?;
    let inventory: Inventory = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    let designs = root.join("designs");
    fs::create_dir_all(&designs).map_err(|e| e.to_string())?;
    if designs.canonicalize().map_err(|e| e.to_string())? != designs {
        return Err("Designs output must be a regular subfolder of the library.".into());
    }
    let mut entries = Vec::new();
    let mut ids = HashSet::new();
    for record in inventory.records {
        if record.id.is_empty()
            || record.id.len() > 100
            || !record
                .id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-')
            || !ids.insert(record.id.clone())
        {
            return Err(format!("Invalid or duplicate inventory ID {}", record.id));
        }
        let mut base = entry(&record);
        let assets: Vec<_> = record
            .files
            .iter()
            .filter(|asset| matches!(asset.extension().as_str(), "gem" | "asc" | "gcs"))
            .collect();
        if record.title == "Shifter55 - Nonary Token" && assets.is_empty() {
            let entry_count = entries.len();
            for drawing in &NONARY_DIAGRAMS {
                let Some(pdf) = record.files.iter().find(|asset| {
                    asset
                        .path
                        .as_deref()
                        .is_some_and(|path| path.ends_with(drawing.hash))
                }) else {
                    continue;
                };
                let mut variant = base.clone();
                variant.id = format!("{}-{}", variant.id, drawing.gear);
                variant.title = format!("{} ({} gear)", variant.title, drawing.gear);
                let item = reconstruct_nonary(&root, variant.clone(), pdf, drawing).unwrap_or_else(
                    |error| {
                        variant.gear = Some(drawing.gear);
                        variant.note = error;
                        variant
                    },
                );
                entries.push(item);
            }
            if entries.len() > entry_count {
                continue;
            }
        }
        if record.title == "Shifter55 - Neutrino"
            && assets.is_empty()
            && let Some(pdf) = record.files.iter().find(|asset| {
                asset.path.as_deref().is_some_and(|path| {
                    path.ends_with("e18dda2164c81fb5bd14da5a358cc856d259ac35.pdf")
                })
            })
        {
            match reconstruct_neutrino(&root, base.clone(), pdf) {
                Ok(item) => {
                    entries.push(item);
                    continue;
                }
                Err(error) => base.note = error,
            }
        }
        if assets.is_empty() {
            entries.push(base);
            continue;
        }
        let (gem, alternate): (Vec<_>, Vec<_>) = assets
            .iter()
            .enumerate()
            .partition(|(_, asset)| asset.extension() == "gem");
        let mut has_gem = false;
        for (i, asset) in gem.into_iter().chain(alternate) {
            if has_gem && asset.extension() != "gem" {
                continue;
            }
            let mut variant = base.clone();
            if assets.len() > 1 {
                variant.id = format!("{}-{}", variant.id, i + 1);
                variant.title = format!("{} ({})", variant.title, asset.name);
            }
            match convert(&root, variant.clone(), asset) {
                Ok(converted) => {
                    has_gem |= asset.extension() == "gem";
                    entries.push(converted);
                }
                Err(e) => {
                    variant.source_asset_url.clone_from(&asset.url);
                    variant.status = if asset.path.is_some() {
                        Status::ImportFailed
                    } else {
                        base.status.clone()
                    };
                    variant.note = format!("{}: {e}", asset.name);
                    entries.push(variant);
                }
            }
        }
    }
    entries.sort_by_cached_key(|item| (item.author_last.to_lowercase(), item.title.to_lowercase()));
    let bytes = serde_json::to_vec_pretty(&entries).map_err(|e| e.to_string())?;
    persistence::atomic_write(&root.join("catalog.json"), &bytes, false)
        .map_err(|e| e.to_string())?;
    let mut counts = std::collections::BTreeMap::new();
    for item in &entries {
        *counts.entry(item.status.label()).or_insert(0) += 1;
    }
    println!("{} catalog entries, {counts:?}", entries.len());
    Ok(())
}

fn main() -> Result<(), String> {
    let mut args = std::env::args_os().skip(1);
    let folder = args
        .next()
        .ok_or("Usage: gemcraft-library <inventory directory>")?;
    let root = Path::new(&folder);
    match args.next() {
        None => build(root),
        Some(option) if option == "--proof" => {
            let id = args.next().ok_or("Provide an entry ID after --proof.")?;
            let id = id.to_str().ok_or("Invalid entry ID.")?;
            let catalog = gemcraft::design_library::Catalog::load(root)?;
            let doc = persistence::load(&catalog.design_path(id)?)?;
            let artifact = gemcraft::printing::encode(
                &doc,
                gemcraft::printing::Options {
                    layout: gemcraft::printing::Layout::Modern,
                    ior: f64::from(doc.material().ior),
                    angle_decimals: 2,
                    abbreviated_annotations: true,
                },
            )?;
            fs::create_dir_all(root.join("review")).map_err(|e| e.to_string())?;
            gemcraft::printing::write(
                &root.join("review").join(format!("{id}-gemcraft.pdf")),
                &artifact,
                true,
            )?;
            Ok(())
        }
        Some(_) => Err("Usage: gemcraft-library <inventory directory> [--proof <entry ID>]".into()),
    }
}
