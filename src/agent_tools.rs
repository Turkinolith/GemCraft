//! Design workflow tools for the MCP server: tier and property edits, analysis,
//! optimizers, transforms and outputs. Each works on a copy of the design and
//! returns a report plus, for edits, the changed design for the caller to
//! install as one undo step.
use crate::{
    auto_optimizer::{self, Objective},
    cutting_assistant::Playback,
    exports,
    geometry::{Side, Vec3},
    light_path,
    material::GemMaterial,
    operations,
    optics::{MATERIALS, OpticalSettings},
    optimizer::{self, GridConfig, Ratios},
    optimizer_readiness,
    parametric::{Document, MM_PER_UNIT, Meet},
    printing, proportions,
    size_yield::{Calculator, Measurements},
    symmetry,
    tilt::{DiagnosticMode, TiltAxis, TiltConfig},
    tilt_gpu::{AnalysisScene, Analyzer, block_on},
};
use eframe::wgpu;
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, AtomicUsize};

/// What a tool produced: a report, a changed design to install, and output bytes.
#[derive(Default)]
pub struct Outcome {
    pub report: Value,
    pub design: Option<Document>,
    pub file: Option<Vec<u8>>,
}
impl Outcome {
    fn report(report: Value) -> Self {
        Self {
            report,
            ..Default::default()
        }
    }
}

/// Tools that always change the design.
pub const EDITS: &[&str] = &[
    "design_edit_tier",
    "design_delete_tier",
    "design_reorder_tiers",
    "design_set_finish",
    "design_set_properties",
    "design_set_material",
];
/// Tools that propose a change and apply it only when asked.
pub const PROPOSALS: &[&str] = &[
    "design_transform",
    "design_manual_optimizer",
    "design_optimize",
    "design_symmetry_check",
    "design_optimizer_readiness",
];
/// Tools that only read the design.
pub const ANALYSES: &[&str] = &[
    "design_measure",
    "design_instructions",
    "design_light_path",
    "design_tilt_analysis",
];
/// Tools that write a file into the MCP workspace, with its required extension.
pub const OUTPUTS: &[(&str, &[&str])] = &[
    ("design_export", &["gem", "asc", "obj", "stl", "dxf"]),
    ("design_print_pdf", &["pdf"]),
    ("design_render", &["png"]),
];

pub fn handles(name: &str) -> bool {
    EDITS.contains(&name)
        || PROPOSALS.contains(&name)
        || ANALYSES.contains(&name)
        || OUTPUTS.iter().any(|(n, _)| *n == name)
}

/// Whether this call will change the design if it succeeds.
pub fn changes_design(name: &str, args: &Value) -> bool {
    EDITS.contains(&name)
        || (PROPOSALS.contains(&name)
            && (args.get("apply").and_then(Value::as_bool) == Some(true)
                || args.get("apply_proposal").is_some_and(|v| !v.is_null())
                || args.get("apply_edit").is_some_and(|v| !v.is_null())))
}

fn args<T: serde::de::DeserializeOwned>(value: &Value) -> Result<T, String> {
    serde_json::from_value(value.clone()).map_err(|e| format!("Invalid tool arguments: {e}"))
}

/// Lazily created graphics device for optical analysis, optimization and rendering.
#[derive(Default)]
pub struct Gpu(Option<(wgpu::Device, wgpu::Queue)>);
impl Gpu {
    fn get(&mut self) -> Result<(wgpu::Device, wgpu::Queue), String> {
        if self.0.is_none() {
            let instance = wgpu::Instance::default();
            let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                force_fallback_adapter: false,
                compatible_surface: None,
                apply_limit_buckets: false,
            }))
            .map_err(|_| {
                "A compatible graphics processor is required for this tool.".to_string()
            })?;
            let descriptor = crate::gpu_select::device_descriptor(&adapter, "GemCraft MCP");
            let pair = block_on(adapter.request_device(&descriptor))
                .map_err(|e| format!("Could not open the graphics processor: {e}"))?;
            self.0 = Some(pair);
        }
        Ok(self.0.clone().expect("device"))
    }
}

pub fn run(doc: &Document, name: &str, value: &Value, gpu: &mut Gpu) -> Result<Outcome, String> {
    match name {
        "design_measure" => measure(doc).map(Outcome::report),
        "design_instructions" => instructions(doc).map(Outcome::report),
        "design_edit_tier" => edit_tier(doc, args(value)?),
        "design_delete_tier" => {
            let id = tier_id(value)?;
            let mut draft = doc.working_copy();
            let regenerated = draft.delete_tier(id)?;
            Ok(Outcome {
                report: json!({"deleted_tier":id,"regenerated_tiers":regenerated}),
                design: Some(draft),
                file: None,
            })
        }
        "design_reorder_tiers" => {
            #[derive(Deserialize)]
            struct Reorder {
                order: Vec<u64>,
                #[serde(default)]
                sequence: Sequence,
            }
            #[derive(Default, Deserialize)]
            #[serde(rename_all = "snake_case")]
            enum Sequence {
                #[default]
                Instructions,
                Construction,
            }
            let r: Reorder = args(value)?;
            let mut draft = doc.working_copy();
            match r.sequence {
                Sequence::Instructions => draft.reorder_instructions(r.order)?,
                Sequence::Construction => draft.reorder_construction(r.order)?,
            }
            Ok(Outcome {
                report: json!({"reordered":true}),
                design: Some(draft),
                file: None,
            })
        }
        "design_set_finish" => {
            #[derive(Deserialize)]
            struct Finish {
                tier_id: u64,
                facet_id: Option<u64>,
                frosted: bool,
            }
            #[derive(Deserialize)]
            struct Finishes {
                changes: Vec<Finish>,
            }
            let f: Finishes = args(value)?;
            let mut changes = vec![];
            for c in f.changes {
                let tier = doc
                    .tiers
                    .iter()
                    .find(|t| t.id == c.tier_id)
                    .ok_or("Tier not found")?;
                for facet in &tier.facets {
                    if c.facet_id.is_none_or(|id| id == facet.id) {
                        changes.push((tier.id, facet.id, c.frosted));
                    }
                }
            }
            let mut draft = doc.working_copy();
            let changed = draft.set_finishes(&changes)?;
            Ok(Outcome {
                report: json!({"changed_facets":changed}),
                design: Some(draft),
                file: None,
            })
        }
        "design_set_properties" => set_properties(doc, args(value)?),
        "design_set_material" => set_material(doc, args(value)?),
        "design_light_path" => light_path(doc, args(value)?).map(Outcome::report),
        "design_tilt_analysis" => tilt(doc, args(value)?, gpu),
        "design_transform" => transform(doc, args(value)?),
        "design_manual_optimizer" => manual(doc, args(value)?),
        "design_optimize" => optimize(doc, args(value)?, gpu),
        "design_symmetry_check" => symmetry_check(doc, args(value)?),
        "design_optimizer_readiness" => readiness(doc, args(value)?),
        "design_export" => export(doc, args(value)?),
        "design_print_pdf" => print(doc, args(value)?),
        "design_render" => render(doc, args(value)?, gpu),
        _ => Err("Unknown GemCraft tool.".into()),
    }
}

fn tier_id(value: &Value) -> Result<u64, String> {
    value
        .get("tier_id")
        .and_then(Value::as_u64)
        .ok_or_else(|| "Provide tier_id from design_inspect.".into())
}

fn proportions(doc: &Document) -> Value {
    let Ok(m) = Measurements::from_document(doc) else {
        return Value::Null;
    };
    let r = m.ratios();
    json!({"length_width":r.length_width,"pavilion_width":r.pavilion_width,"crown_width":r.crown_width,
        "pavilion_crown":r.pavilion_crown,"table_width":r.table_width,"table_length":r.table_length,
        "height_width":r.height_width,"volume_width_cubed":r.volume_width_cubed})
}

/// Size/Yield measurements, ratios and estimated weight in the design's material.
pub fn measure(doc: &Document) -> Result<Value, String> {
    let m = Measurements::from_document(doc)?;
    let material = doc.material();
    let mut calculator = Calculator::new(m.clone());
    if let Some(sg) = material.specific_gravity {
        calculator.set_sg(sg)?;
    }
    let values = calculator.values();
    Ok(json!({
        "length_mm":m.length,"width_mm":m.width,"height_mm":m.height,"volume_mm3":m.volume,
        "components_mm":m.components,"component_note":m.component_note,
        "table_width_mm":m.table_width,"table_length_mm":m.table_length,
        "rough_retained":m.rough_retained,"ratios":proportions(doc),
        "material":material.name,"specific_gravity":values.sg,"weight_ct":values.weight_ct,
        "instruction_warnings":doc.instruction_warnings(),
    }))
}

/// The cutting sequence with each placement's Cutting Assistant callout.
pub fn instructions(doc: &Document) -> Result<Value, String> {
    let playback = Playback::new(doc)?;
    let rows: Vec<_> = playback
        .rows
        .iter()
        .map(|row| {
            let placements: Vec<_> = row
                .placements
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    let n = row.start + i;
                    let (heading, meets) = playback.callout(n).unwrap_or_default();
                    json!({"facet":n+1,"index":p.index,"angle_degrees":p.angle,"frosted":p.frosted,
                        "callout":heading,"meetpoints":meets})
                })
                .collect();
            json!({"tier_id":row.id,"code":row.code,"name":row.name,"side":row.side,
                "cutting_notes":row.instructions,"placements":placements})
        })
        .collect();
    Ok(json!({"total_placements":playback.total,"warnings":playback.warnings,"tiers":rows}))
}

#[derive(Deserialize)]
struct TierEdit {
    tier_id: u64,
    angle_degrees: Option<f64>,
    depth_mm: Option<f64>,
    teeth: Option<Vec<u32>>,
    meets: Option<Vec<Meet>>,
    override_depth: Option<bool>,
    name: Option<String>,
    cutting_notes: Option<String>,
    hidden: Option<bool>,
    preform: Option<bool>,
}

fn edit_tier(doc: &Document, e: TierEdit) -> Result<Outcome, String> {
    let tier = doc
        .tiers
        .iter()
        .find(|t| t.id == e.tier_id)
        .ok_or("Tier not found")?
        .clone();
    let geometry = e.angle_degrees.is_some()
        || e.depth_mm.is_some()
        || e.teeth.is_some()
        || e.meets.is_some()
        || e.override_depth.is_some();
    let mut draft = if geometry {
        let mut spec = tier.spec;
        if let Some(angle) = e.angle_degrees {
            spec.angle = angle;
        }
        if let Some(depth) = e.depth_mm {
            spec.offset = depth / MM_PER_UNIT;
        }
        let teeth = e
            .teeth
            .unwrap_or_else(|| tier.facets.iter().map(|f| f.tooth).collect());
        let teeth: Vec<u32> = teeth.iter().map(|t| t % spec.gear.max(1)).collect();
        spec.index = *teeth.first().ok_or("Provide at least one tooth.")?;
        spec.symmetry = teeth.len() as u32;
        let meets = e.meets.unwrap_or_else(|| tier.meets.clone());
        doc.edit_candidate(
            tier.id,
            spec,
            &teeth,
            meets,
            e.override_depth.unwrap_or(tier.override_depth),
        )?
    } else {
        doc.working_copy()
    };
    if let Some(hidden) = e.hidden {
        draft.set_tier_hidden(tier.id, hidden)?;
    }
    if let Some(preform) = e.preform {
        draft.set_tier_preform(tier.id, preform)?;
    }
    if e.name.is_some() || e.cutting_notes.is_some() {
        let mut a = draft.authoring();
        let t = a
            .tiers
            .iter_mut()
            .find(|t| t.id == tier.id)
            .ok_or("Tier not found")?;
        if let Some(name) = e.name {
            if name.trim().is_empty() || name.chars().count() > 128 {
                return Err("Enter a tier name of 1–128 characters.".into());
            }
            t.name = name;
        }
        if let Some(notes) = e.cutting_notes {
            t.instructions = notes;
        }
        draft = Document::from_authoring(a)?;
    }
    let invalid = draft.invalid_count();
    Ok(Outcome {
        report: json!({"edited_tier":tier.id,"invalid_tiers":invalid}),
        design: Some(draft),
        file: None,
    })
}

#[derive(Deserialize)]
struct Properties {
    title: Option<String>,
    author: Option<String>,
    date: Option<String>,
    shape: Option<String>,
    comments: Option<String>,
    headers: Option<[String; 3]>,
    footers: Option<[String; 4]>,
    #[serde(default, deserialize_with = "present")]
    ri_range: Option<Option<[f64; 2]>>,
    #[serde(default, deserialize_with = "present")]
    size_range_mm: Option<Option<[f64; 2]>>,
    gear: Option<u32>,
    rough_mm: Option<[f64; 3]>,
    reverse_instructions: Option<bool>,
}

/// A field given as null clears the value; an omitted field keeps it.
fn present<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<Option<Option<T>>, D::Error> {
    Option::<T>::deserialize(d).map(Some)
}

fn set_properties(doc: &Document, p: Properties) -> Result<Outcome, String> {
    let mut a = doc.authoring();
    if let Some(title) = p.title {
        if title.trim().is_empty() || title.chars().count() > 128 {
            return Err("Enter a title of 1–128 characters.".into());
        }
        a.title = title;
    }
    let m = &mut a.metadata;
    for (field, value) in [
        (&mut m.author, p.author),
        (&mut m.date, p.date),
        (&mut m.shape, p.shape),
        (&mut m.comments, p.comments),
    ] {
        if let Some(value) = value {
            *field = value;
        }
    }
    if let Some(headers) = p.headers {
        m.headers = headers;
    }
    if let Some(footers) = p.footers {
        m.footers = footers;
    }
    for (field, value) in [
        (&mut m.ri_range, p.ri_range),
        (&mut m.size_range_mm, p.size_range_mm),
    ] {
        if let Some(range) = value {
            if range
                .is_some_and(|[lo, hi]| !(lo.is_finite() && hi.is_finite() && lo > 0. && lo <= hi))
            {
                return Err("Ranges need two positive values, low first.".into());
            }
            *field = range;
        }
    }
    if let Some(gear) = p.gear {
        crate::gears::validate(gear)?;
        a.gear = gear;
    }
    if let Some(rough) = p.rough_mm {
        a.rough_mm = rough;
    }
    if let Some(reverse) = p.reverse_instructions {
        a.reverse_instructions = reverse;
    }
    let draft = Document::from_authoring(a)?;
    Ok(Outcome {
        report: json!({"updated":true}),
        design: Some(draft),
        file: None,
    })
}

#[derive(Deserialize)]
struct MaterialRequest {
    preset: Option<String>,
    name: Option<String>,
    refractive_index: Option<f32>,
    dispersion: Option<f32>,
    color_srgb: Option<[u8; 3]>,
    specific_gravity: Option<f64>,
}

pub fn preset_names() -> Vec<&'static str> {
    MATERIALS.iter().map(|m| m.name).collect()
}

fn set_material(doc: &Document, r: MaterialRequest) -> Result<Outcome, String> {
    let current = doc.material();
    let mut material = match &r.preset {
        Some(name) => {
            let i = MATERIALS
                .iter()
                .position(|m| m.name.eq_ignore_ascii_case(name.trim()))
                .ok_or_else(|| {
                    format!(
                        "Unknown material preset. Choose one of: {}.",
                        preset_names().join(", ")
                    )
                })?;
            GemMaterial::preset(i, current.color).ok_or("Unknown material preset.")?
        }
        None => current,
    };
    if let Some(name) = r.name {
        material.name = name;
    }
    if let Some(ior) = r.refractive_index {
        material.ior = ior;
    }
    if let Some(d) = r.dispersion {
        material.dispersion_bg = d;
    }
    if let Some(color) = r.color_srgb {
        material.color = color;
    }
    if let Some(sg) = r.specific_gravity {
        material.specific_gravity = Some(sg);
        material.custom_sg = true;
    }
    let mut draft = doc.working_copy();
    draft.set_material(material.clone(), true)?;
    Ok(Outcome {
        report: json!({"material":material}),
        design: Some(draft),
        file: None,
    })
}

fn settings(doc: &Document) -> OpticalSettings {
    let mut s = OpticalSettings::default();
    doc.material().apply_optics(&mut s);
    s
}

#[derive(Deserialize)]
struct Ray {
    origin_mm: Option<[f64; 3]>,
    direction: Option<[f64; 3]>,
}

fn light_path(doc: &Document, r: Ray) -> Result<Value, String> {
    let top = doc
        .solid
        .vertices()
        .iter()
        .map(|v| v.z)
        .fold(f64::NEG_INFINITY, f64::max);
    let [x, y, z] = r.origin_mm.unwrap_or([0.6, 0.4, (top + 0.5) * MM_PER_UNIT]);
    let [dx, dy, dz] = r.direction.unwrap_or([0., 0., -1.]);
    let seed = light_path::RaySeed {
        origin: Vec3::new(x, y, z) * (1. / MM_PER_UNIT),
        direction: Vec3::new(dx, dy, dz).normalized(),
    };
    let path = light_path::trace(&doc.solid, seed, &settings(doc))?;
    let tier = |face: usize| {
        doc.solid
            .faces
            .get(face)
            .and_then(|f| f.tier)
            .and_then(|i| doc.tiers.get(i))
            .map(|t| t.name.clone())
    };
    let steps: Vec<_> = path
        .interactions
        .iter()
        .map(|i| {
            json!({"tier":tier(i.face),"position_mm":i.position*MM_PER_UNIT,"inside":i.inside,
                "incidence_degrees":i.incidence_degrees,"reflectance":i.reflectance,
                "total_internal_reflection":i.tir,"escape_direction":i.escape_direction,"escape_rgb":i.escape_weight})
        })
        .collect();
    Ok(
        json!({"critical_angle_degrees":light_path::critical_angle(settings(doc).ior as f64),
        "interactions":steps,"escaped_rgb":path.escaped,"absorbed_rgb":path.absorbed,
        "residual_rgb":path.residual,"bounce_limit_reached":path.limit_reached}),
    )
}

#[derive(Deserialize)]
#[serde(default)]
struct Tilt {
    range_degrees: u32,
    step_degrees: u32,
    resolution: u32,
    head_shadow_degrees: f32,
}
impl Default for Tilt {
    fn default() -> Self {
        let c = TiltConfig::default();
        Self {
            range_degrees: c.range,
            step_degrees: c.step,
            resolution: c.resolution,
            head_shadow_degrees: c.head_shadow,
        }
    }
}

fn tilt(doc: &Document, t: Tilt, gpu: &mut Gpu) -> Result<Outcome, String> {
    let config = TiltConfig {
        range: t.range_degrees,
        step: t.step_degrees,
        resolution: t.resolution,
        head_shadow: t.head_shadow_degrees,
    };
    let s = settings(doc);
    let scene = AnalysisScene {
        doc: doc.working_copy(),
        ior: s.ior,
        max_bounces: s.max_bounces,
        config,
        mode: DiagnosticMode::Iso,
    };
    scene.validate()?;
    let (device, queue) = gpu.get()?;
    let analyzer = Analyzer::new(device, queue)?;
    let mut frames = vec![];
    for axis in [TiltAxis::X, TiltAxis::Y] {
        for angle in config.angles() {
            frames.push(analyzer.frame(&scene, axis, angle)?);
        }
    }
    let values = |p: &crate::tilt::Performance| json!({"iso_return":p.values[0],"cos_return":p.values[1],"window":p.values[2],"head_shadow":p.values[3]});
    let report: Vec<_> = frames
        .iter()
        .map(|f| json!({"axis":format!("{:?}",f.axis),"angle_degrees":f.angle,"whole":values(&f.whole),"table":f.table.as_ref().map(values)}))
        .collect();
    let mean =
        |k: usize| frames.iter().map(|f| f.whole.values[k]).sum::<f64>() / frames.len() as f64;
    Ok(Outcome::report(json!({
        "refractive_index":s.ior,"frames":report,
        "mean":{"iso_return":mean(0),"cos_return":mean(1),"window":mean(2),"head_shadow":mean(3)},
        "csv":String::from_utf8(crate::graph_output::csv(&frames)?).ok(),
    })))
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum TransformKind {
    Uniform {
        factor: f64,
    },
    Axes {
        factors: [f64; 3],
        #[serde(default)]
        nearest_teeth: bool,
    },
    RotateTeeth {
        teeth: i32,
    },
    FlipCrownPavilion,
    RotateSides {
        pavilion_teeth: i32,
        crown_teeth: i32,
        #[serde(default)]
        lock_outline: bool,
    },
    GirdlePercent {
        percent: f64,
    },
    TangentRatios {
        pavilion: f64,
        crown: f64,
    },
}
#[derive(Deserialize)]
struct TransformRequest {
    transform: TransformKind,
    #[serde(default)]
    apply: bool,
}

fn candidate_summary(doc: &Document) -> Value {
    json!({"face_count":doc.solid.faces.len(),"invalid_tiers":doc.invalid_count(),"proportions":proportions(doc),
        "measurements":measure(doc).ok()})
}

fn transform(doc: &Document, r: TransformRequest) -> Result<Outcome, String> {
    use operations::Transform;
    let c = match r.transform {
        TransformKind::Uniform { factor } => operations::transform(doc, Transform::Uniform(factor)),
        TransformKind::Axes {
            factors,
            nearest_teeth,
        } => operations::transform(
            doc,
            if nearest_teeth {
                Transform::AxesNearest(factors)
            } else {
                Transform::Axes(factors)
            },
        ),
        TransformKind::RotateTeeth { teeth } => {
            operations::transform(doc, Transform::RotateTeeth(teeth))
        }
        TransformKind::FlipCrownPavilion => {
            operations::transform(doc, Transform::FlipCrownPavilion)
        }
        TransformKind::RotateSides {
            pavilion_teeth,
            crown_teeth,
            lock_outline,
        } => operations::rotate_sides(doc, pavilion_teeth, crown_teeth, lock_outline),
        TransformKind::GirdlePercent { percent } => proportions::resize_girdle(doc, percent),
        TransformKind::TangentRatios { pavilion, crown } => {
            proportions::tangent_ratios(doc, Ratios { pavilion, crown })
        }
    }?;
    Ok(Outcome {
        report: json!({"changes":c.changes,"split_tiers":c.split_tiers,"candidate":candidate_summary(&c.document),"applied":r.apply}),
        design: r.apply.then_some(c.document),
        file: None,
    })
}

#[derive(Deserialize)]
struct Manual {
    pavilion_percent: f64,
    crown_percent: f64,
    #[serde(default)]
    apply: bool,
}

fn manual(doc: &Document, m: Manual) -> Result<Outcome, String> {
    let c = optimizer::candidate(
        doc,
        Ratios {
            pavilion: m.pavilion_percent / 100.,
            crown: m.crown_percent / 100.,
        },
    )?;
    Ok(Outcome {
        report: json!({"pavilion_percent":m.pavilion_percent,"crown_percent":m.crown_percent,
            "candidate":candidate_summary(&c),"applied":m.apply}),
        design: m.apply.then_some(c),
        file: None,
    })
}

#[derive(Deserialize)]
struct Optimize {
    objective: String,
    pavilion_percent: Option<[f64; 2]>,
    crown_percent: Option<[f64; 2]>,
    divisions: Option<u32>,
    #[serde(default)]
    apply: bool,
}

pub fn objective_names() -> Vec<String> {
    Objective::ALL.iter().map(|o| format!("{o:?}")).collect()
}

fn optimize(doc: &Document, o: Optimize, gpu: &mut Gpu) -> Result<Outcome, String> {
    let objective = *Objective::ALL
        .iter()
        .find(|x| format!("{x:?}").eq_ignore_ascii_case(o.objective.trim()))
        .ok_or_else(|| format!("Choose an objective: {}.", objective_names().join(", ")))?;
    let mut grid = GridConfig::default();
    if let Some([a, b]) = o.pavilion_percent {
        grid.pavilion = [a / 100., b / 100.];
    }
    if let Some([a, b]) = o.crown_percent {
        grid.crown = [a / 100., b / 100.];
    }
    if let Some(d) = o.divisions {
        grid.divisions = d;
    }
    grid.validate()?;
    optimizer::girdle_band(doc)?;
    let s = settings(doc);
    if objective == Objective::Fire {
        if s.dispersion_bg <= 0. {
            return Err("This material has no dispersion, so there is no fire to optimize.".into());
        }
        auto_optimizer::fire_indices(s.ior, s.dispersion_bg)?;
    }
    let (device, queue) = gpu.get()?;
    let analyzer = Analyzer::new(device, queue)?;
    let material = [s.ior, s.dispersion_bg];
    let never = || false;
    let p = auto_optimizer::search(
        doc,
        grid,
        objective,
        |d, res| auto_optimizer::measure(&analyzer, d, material, objective, res, &never),
        never,
        |_, _| {},
    )?;
    let improved = p.document.is_some();
    Ok(Outcome {
        report: json!({"objective":objective.name(),"description":objective.description(),
            "baseline":p.baseline,"best":p.metrics,
            "pavilion_percent":p.ratios.pavilion*100.,"crown_percent":p.ratios.crown*100.,
            "improved":improved,"evaluated":p.evaluated,"rejected":p.rejected,"first_rejection":p.first_rejection,
            "candidate":p.document.as_ref().map(candidate_summary),"applied":o.apply && improved}),
        design: if o.apply { p.document } else { None },
        file: None,
    })
}

#[derive(Deserialize)]
struct SymmetryCheck {
    girdle_tier_id: Option<u64>,
    side: Option<Side>,
    order: Option<u32>,
    tolerance_mm: Option<f64>,
    apply_proposal: Option<usize>,
}

fn symmetry_check(doc: &Document, c: SymmetryCheck) -> Result<Outcome, String> {
    let report = symmetry::solve(
        symmetry::Input {
            base: doc.working_copy(),
            pending: None,
            girdle_id: c.girdle_tier_id,
            side: c.side.unwrap_or(Side::Pavilion),
            order: c.order.unwrap_or(8),
            tolerance_mm: c.tolerance_mm.unwrap_or(0.001),
        },
        &AtomicBool::new(false),
        &AtomicUsize::new(0),
    )?;
    let proposals: Vec<_> = report
        .proposals
        .iter()
        .enumerate()
        .map(|(i, p)| {
            json!({"proposal":i,"deviation_mm":p.measure.deviation_mm,"shift_teeth":p.shift,
                "depth_change_mm":p.depth_change_mm,"changes":p.changes.iter().map(|c| json!({
                    "tier_id":c.tier_id,"tier":c.name,"old_teeth":c.old_teeth,"new_teeth":c.new_teeth,
                    "old_depth_mm":c.old_depth_mm,"new_depth_mm":c.new_depth_mm,"angle_degrees":c.angle})).collect::<Vec<_>>()})
        })
        .collect();
    let design = match c.apply_proposal {
        Some(i) => Some(
            report
                .proposals
                .get(i)
                .ok_or("No proposal with that number.")?
                .repaired
                .working_copy(),
        ),
        None => None,
    };
    Ok(Outcome {
        report: json!({"girdle":report.girdle_name,"deviation_mm":report.original.deviation_mm,
            "samples":report.original.sample_count,"trials":report.trials,"search_limited":report.limited,
            "proposals":proposals,"applied_proposal":c.apply_proposal}),
        design,
        file: None,
    })
}

#[derive(Deserialize)]
struct Readiness {
    apply_edit: Option<usize>,
}

fn readiness(doc: &Document, r: Readiness) -> Result<Outcome, String> {
    let Some(d) = optimizer_readiness::diagnose(doc) else {
        return Ok(Outcome::report(json!({"ready":true})));
    };
    let mut report = json!({"ready":false,"reason":d.reason,"details":d.details,"tiers":d.tiers,"can_search":d.can_search});
    if !d.can_search {
        return Ok(Outcome::report(report));
    }
    let found = optimizer_readiness::search(doc, &AtomicBool::new(false), |_| {})?;
    report["trials"] = json!(found.trials);
    report["edits"] = json!(found.edits.iter().enumerate().map(|(i, e)| json!({"edit":i,"tier_id":e.tier_id,"tier":e.name,
        "old_teeth":e.old_teeth,"new_teeth":e.teeth,"shift_teeth":e.shift,"old_depth_mm":e.old_depth_mm,
        "new_depth_mm":e.spec.offset*MM_PER_UNIT})).collect::<Vec<_>>());
    let design = match r.apply_edit {
        Some(i) => Some(optimizer_readiness::compatible(
            doc,
            found.edits.get(i).ok_or("No edit with that number.")?,
        )?),
        None => None,
    };
    report["applied_edit"] = json!(r.apply_edit);
    Ok(Outcome {
        report,
        design,
        file: None,
    })
}

#[derive(Deserialize)]
struct Output {
    path: String,
    #[serde(default)]
    layout: Option<String>,
    #[serde(default)]
    abbreviated_annotations: bool,
    #[serde(default)]
    size_chart: bool,
    #[serde(default)]
    lighting: Option<String>,
    #[serde(default)]
    size: Option<u32>,
    #[serde(default)]
    samples: Option<u32>,
}

fn extension(path: &str) -> String {
    std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}

fn export(doc: &Document, o: Output) -> Result<Outcome, String> {
    let ext = extension(&o.path);
    let format = exports::Format::ALL
        .into_iter()
        .find(|f| f.extension() == ext)
        .ok_or("Use a .gem, .asc, .obj, .stl or .dxf filename.")?;
    let artifact = exports::encode(doc, format, doc.material().ior as f64)?;
    Ok(Outcome {
        report: json!({"format":format.name(),"report":artifact.report}),
        design: None,
        file: Some(artifact.bytes),
    })
}

fn print(doc: &Document, o: Output) -> Result<Outcome, String> {
    let artifact = if o.size_chart {
        printing::size_chart(doc)?
    } else {
        let layout = match o.layout.as_deref().map(str::to_ascii_lowercase).as_deref() {
            None | Some("modern") => printing::Layout::Modern,
            Some("classic") => printing::Layout::Classic,
            _ => return Err("Choose the modern or classic layout.".into()),
        };
        printing::encode(
            doc,
            printing::Options {
                layout,
                ior: doc.material().ior as f64,
                angle_decimals: 2,
                abbreviated_annotations: o.abbreviated_annotations,
            },
        )?
    };
    Ok(Outcome {
        report: json!({"report":artifact.report}),
        design: None,
        file: Some(artifact.bytes),
    })
}

fn render(doc: &Document, o: Output, gpu: &mut Gpu) -> Result<Outcome, String> {
    use crate::design_preview as dp;
    let mut s = settings(doc);
    match o
        .lighting
        .as_deref()
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        None | Some("bench") => {
            s.environment = Some(dp::bench_light());
            s.light_azimuth = dp::BENCH_LAMP_AZIMUTH_DEGREES;
            s.light_elevation = dp::BENCH_LAMP_ELEVATION_DEGREES;
            s.light_intensity = 2.0;
            s.background_color_srgb = [214, 209, 200];
        }
        Some("fire") => {
            s.environment = Some(crate::dispersion::fire_light());
            s.light_azimuth = 0.0;
            s.light_elevation = crate::dispersion::FIRE_LAMP_ELEVATION_DEGREES;
            s.light_intensity = crate::dispersion::FIRE_INTENSITY;
            s.background_color_srgb = [30, 30, 34];
        }
        Some("studio") => s.environment = None,
        _ => return Err("Choose bench, fire or studio lighting.".into()),
    }
    s.light_color = [1.0; 3];
    let size = o.size.unwrap_or(800);
    if !(64..=2048).contains(&size) {
        return Err("Use an image size of 64–2048 pixels.".into());
    }
    let (device, queue) = gpu.get()?;
    let tracer = crate::optical_gpu::Tracer::new(device, queue);
    let frame = dp::optical_face_up(
        &tracer,
        doc,
        &s,
        dp::Appearance::default(),
        false,
        size,
        o.samples.unwrap_or(64),
        &AtomicBool::new(false),
    )?;
    Ok(Outcome {
        report: json!({"size":size,"lighting":o.lighting.unwrap_or_else(|| "bench".into())}),
        design: None,
        file: Some(frame.png()?),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example() -> Document {
        crate::persistence::decode(include_bytes!(
            "../assets/examples/Round Brilliant Highlite.gemcraft"
        ))
        .unwrap()
    }

    #[test]
    fn workflow_tools_edit_analyze_and_write_without_a_gpu() {
        let mut gpu = Gpu::default();
        let doc = example();
        let id = |name: &str| doc.tiers.iter().find(|t| t.name == name).unwrap().id;
        let run =
            |d: &Document, name: &str, v: Value, gpu: &mut Gpu| run(d, name, &v, gpu).unwrap();
        let m = run(&doc, "design_measure", json!({}), &mut gpu).report;
        assert!((m["ratios"]["pavilion_width"].as_f64().unwrap() - 0.46).abs() < 0.001);
        let ins = run(&doc, "design_instructions", json!({}), &mut gpu).report;
        assert_eq!(ins["total_placements"], 105);
        let edited = run(
            &doc,
            "design_edit_tier",
            json!({"tier_id":id("C1"),"angle_degrees":46.0,"name":"C1 mains"}),
            &mut gpu,
        )
        .design
        .unwrap();
        let c1 = edited.tiers.iter().find(|t| t.id == id("C1")).unwrap();
        assert_eq!((c1.spec.angle, c1.name.as_str()), (46.0, "C1 mains"));
        assert_eq!(edited.invalid_count(), 0);
        let cz = run(
            &doc,
            "design_set_material",
            json!({"preset":"cubic zirconia"}),
            &mut gpu,
        )
        .design
        .unwrap();
        assert!(cz.material().ior > 2.1);
        let props = run(
            &doc,
            "design_set_properties",
            json!({"title":"Copy","ri_range":null,"gear":64}),
            &mut gpu,
        )
        .design
        .unwrap();
        assert_eq!(
            (props.title.as_str(), props.gear, props.metadata.ri_range),
            ("Copy", 64, None)
        );
        let frosted = run(
            &doc,
            "design_set_finish",
            json!({"changes":[{"tier_id":id("G1"),"frosted":true}]}),
            &mut gpu,
        );
        assert_eq!(frosted.report["changed_facets"], 16);
        assert!(
            run(
                &doc,
                "design_delete_tier",
                json!({"tier_id":id("C4")}),
                &mut gpu
            )
            .design
            .unwrap()
            .tiers
            .len()
                == 9
        );
        let ray = run(&doc, "design_light_path", json!({}), &mut gpu).report;
        assert!(!ray["interactions"].as_array().unwrap().is_empty());
        assert!(
            run(&doc, "design_symmetry_check", json!({}), &mut gpu).report["deviation_mm"]
                .as_f64()
                .unwrap()
                < 1e-6
        );
        assert_eq!(
            run(&doc, "design_optimizer_readiness", json!({}), &mut gpu).report["ready"],
            true
        );
        let manual = run(
            &doc,
            "design_manual_optimizer",
            json!({"pavilion_percent":95,"crown_percent":105}),
            &mut gpu,
        );
        assert!(manual.design.is_none());
        let applied = run(
            &doc,
            "design_manual_optimizer",
            json!({"pavilion_percent":95,"crown_percent":105,"apply":true}),
            &mut gpu,
        );
        assert!(applied.design.is_some());
        let scaled = run(
            &doc,
            "design_transform",
            json!({"transform":{"kind":"uniform","factor":2.0},"apply":true}),
            &mut gpu,
        );
        assert!(scaled.design.is_some());
        for path in ["a.gem", "a.asc", "a.obj", "a.stl", "a.dxf"] {
            assert!(
                !run(&doc, "design_export", json!({"path":path}), &mut gpu)
                    .file
                    .unwrap()
                    .is_empty()
            );
        }
        assert!(
            run(&doc, "design_print_pdf", json!({"path":"a.pdf"}), &mut gpu)
                .file
                .unwrap()
                .starts_with(b"%PDF")
        );
        assert!(super::run(&doc, "design_export", &json!({"path":"a.txt"}), &mut gpu).is_err());
        assert!(
            super::run(
                &doc,
                "design_set_material",
                &json!({"preset":"unobtainium"}),
                &mut gpu
            )
            .is_err()
        );
        assert!(changes_design("design_transform", &json!({"apply":true})));
        assert!(!changes_design("design_transform", &json!({})));
        assert!(changes_design(
            "design_symmetry_check",
            &json!({"apply_proposal":0})
        ));
    }
}
