//! M2 authoring model. Geometry is normalized at five millimeters per model unit.
//! References identify authored planes, never transient mesh vertex indices.
use crate::geometry::{CutSpec, EPS, Plane, Solid, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub const MM_PER_UNIT: f64 = 5.0;
pub const MAX_TIERS: usize = 256;
const MAX_FACETS: usize = 2048;
const MAX_UNDO_STEPS: usize = 64;
const MEET_TOLERANCE: f64 = 1e-7;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum FaceRef {
    Rough(u8),
    Facet(u64),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VertexRef {
    pub faces: [FaceRef; 3],
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum EdgePosition {
    Fraction(f64),
    Millimeters(f64),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum MeetTarget {
    Vertex(VertexRef),
    Edge {
        a: VertexRef,
        b: VertexRef,
        position: EdgePosition,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Meet {
    pub stage: u64,
    pub target: MeetTarget,
}

impl Meet {
    fn refs(&self) -> Vec<FaceRef> {
        match &self.target {
            MeetTarget::Vertex(v) => v.faces.to_vec(),
            MeetTarget::Edge { a, b, .. } => a.faces.into_iter().chain(b.faces).collect(),
        }
    }
    fn replace_refs(&mut self, replacements: &BTreeMap<FaceRef, FaceRef>) {
        let replace = |v: &mut VertexRef| {
            for r in &mut v.faces {
                if let Some(new) = replacements.get(r) {
                    *r = *new;
                }
            }
        };
        match &mut self.target {
            MeetTarget::Vertex(v) => replace(v),
            MeetTarget::Edge { a, b, .. } => {
                replace(a);
                replace(b);
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Facet {
    pub id: u64,
    pub tooth: u32,
    #[serde(default, skip_serializing_if = "is_false")]
    pub frosted: bool,
    /// Imported directions are geometric records, never fractional authoring indices.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<SourcePlane>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SourcePlane {
    pub normal: Vec3,
    pub depth_mm: f64,
    pub index_angle: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ImportRecord {
    pub format: String,
    pub filename: String,
    pub original_hex: String,
    pub millimeters_per_source_unit: f64,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tier {
    pub id: u64,
    pub name: String,
    #[serde(default)]
    pub instructions: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub hidden: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub preform: bool,
    #[serde(with = "cut_mm")]
    pub spec: CutSpec,
    pub facets: Vec<Facet>,
    pub meets: Vec<Meet>,
    pub override_depth: bool,
    #[serde(skip)]
    pub planes: Vec<Plane>,
    #[serde(skip)]
    pub error: Option<String>,
}
fn is_false(value: &bool) -> bool {
    !value
}
impl Tier {
    pub fn has_source_geometry(&self) -> bool {
        self.facets.iter().any(|f| f.source.is_some())
    }
}

mod cut_mm {
    use super::*;
    #[derive(Serialize, Deserialize)]
    struct Parameters {
        side: crate::geometry::Side,
        angle: f64,
        depth_mm: f64,
        index: u32,
        gear: u32,
        symmetry: u32,
    }
    pub fn serialize<S: serde::Serializer>(s: &CutSpec, serializer: S) -> Result<S::Ok, S::Error> {
        Parameters {
            side: s.side,
            angle: s.angle,
            depth_mm: s.offset * MM_PER_UNIT,
            index: s.index,
            gear: s.gear,
            symmetry: s.symmetry,
        }
        .serialize(serializer)
    }
    pub fn deserialize<'de, D: serde::Deserializer<'de>>(d: D) -> Result<CutSpec, D::Error> {
        let p = Parameters::deserialize(d)?;
        Ok(CutSpec {
            side: p.side,
            angle: p.angle,
            offset: p.depth_mm / MM_PER_UNIT,
            index: p.index,
            gear: p.gear,
            symmetry: p.symmetry,
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Metadata {
    pub author: String,
    pub date: String,
    pub shape: String,
    pub comments: String,
    pub headers: [String; 3],
    pub footers: [String; 4],
    #[serde(default)]
    pub ri_range: Option<[f64; 2]>,
    #[serde(default)]
    pub size_range_mm: Option<[f64; 2]>,
    #[serde(default)]
    pub material: crate::material::GemMaterial,
}

pub fn identity_frame() -> [Vec3; 3] {
    [
        Vec3::new(1., 0., 0.),
        Vec3::new(0., 1., 0.),
        Vec3::new(0., 0., 1.),
    ]
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Authoring {
    pub title: String,
    #[serde(default)]
    pub metadata: Metadata,
    pub rough_mm: [f64; 3],
    #[serde(default = "identity_frame")]
    pub rough_frame: [Vec3; 3],
    #[serde(default)]
    pub reverse_instructions: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub imported: Option<ImportRecord>,
    pub gear: u32,
    pub next_id: u64,
    pub tiers: Vec<Tier>,
    pub instruction_order: Vec<u64>,
}

#[derive(Clone, Debug)]
struct Stage {
    solid: Solid,
    planes: BTreeMap<FaceRef, Plane>,
}

#[derive(Clone, Debug)]
pub struct Preview {
    pub solid: Solid,
    pub display_override: Option<Solid>,
    pub removed_volume: f64,
    pub planes: Vec<Plane>,
    pub spec: CutSpec,
}
impl Preview {
    pub fn display_solid(&self) -> &Solid {
        self.display_override.as_ref().unwrap_or(&self.solid)
    }
}

#[derive(Clone, Debug)]
pub struct Document {
    pub tiers: Vec<Tier>,
    pub solid: Solid,
    display_override: Option<Solid>,
    pub gear: u32,
    pub rough_mm: [f64; 3],
    pub rough_frame: [Vec3; 3],
    pub title: String,
    pub metadata: Metadata,
    pub reverse_instructions: bool,
    pub imported: Option<ImportRecord>,
    pub instruction_order: Vec<u64>,
    pub revision: u64,
    next_id: u64,
    stages: BTreeMap<u64, Stage>,
    undo: VecDeque<Authoring>,
    redo: Vec<Authoring>,
}

impl Default for Document {
    fn default() -> Self {
        let mut s = Self {
            tiers: vec![],
            solid: Solid::cube(),
            display_override: None,
            gear: 96,
            rough_mm: [10.0; 3],
            rough_frame: identity_frame(),
            title: "Untitled".into(),
            metadata: Metadata::default(),
            reverse_instructions: false,
            imported: None,
            instruction_order: vec![],
            revision: 0,
            next_id: 1,
            stages: BTreeMap::new(),
            undo: VecDeque::new(),
            redo: vec![],
        };
        s.regenerate();
        s
    }
}

impl Document {
    pub fn set_frosting(
        &mut self,
        tier_id: u64,
        facet_id: Option<u64>,
        frosted: bool,
    ) -> Result<(), String> {
        let index = self
            .tiers
            .iter()
            .position(|tier| tier.id == tier_id)
            .ok_or("Tier not found.")?;
        let matches = |facet: &Facet| facet_id.is_none_or(|id| facet.id == id);
        if !self.tiers[index].facets.iter().any(matches) {
            return Err("Facet not found.".into());
        }
        if self.tiers[index]
            .facets
            .iter()
            .any(|f| matches(f) && f.frosted != frosted)
        {
            self.checkpoint();
            for facet in self.tiers[index].facets.iter_mut().filter(|f| matches(f)) {
                facet.frosted = frosted;
            }
            self.regenerate();
        }
        Ok(())
    }

    /// Set several facets' finishes as one undo step. Each change is
    /// (tier id, facet id, frosted). Returns how many facets changed.
    pub fn set_finishes(&mut self, changes: &[(u64, u64, bool)]) -> Result<usize, String> {
        let mut targets = Vec::with_capacity(changes.len());
        for &(tier_id, facet_id, frosted) in changes {
            let t = self
                .tiers
                .iter()
                .position(|tier| tier.id == tier_id)
                .ok_or("Tier not found.")?;
            let f = self.tiers[t]
                .facets
                .iter()
                .position(|facet| facet.id == facet_id)
                .ok_or("Facet not found.")?;
            if self.tiers[t].facets[f].frosted != frosted {
                targets.push((t, f, frosted));
            }
        }
        if !targets.is_empty() {
            self.checkpoint();
            for &(t, f, frosted) in &targets {
                self.tiers[t].facets[f].frosted = frosted;
            }
            self.regenerate();
        }
        Ok(targets.len())
    }

    pub fn facet_for_face(&self, face: &crate::geometry::Face) -> Option<(&Tier, &Facet)> {
        let tier = self.tiers.get(face.tier?)?;
        let vertex = *face.vertices.first()?;
        let distance_tolerance = self.view_extent() * 1e-7;
        tier.planes
            .iter()
            .zip(&tier.facets)
            .find(|(plane, _)| {
                (plane.normal - face.normal).length() < 1e-8
                    && (plane.normal.dot(vertex) - plane.offset).abs() < distance_tolerance
            })
            .map(|(_, facet)| (tier, facet))
    }

    pub fn display_solid(&self) -> &Solid {
        self.display_override.as_ref().unwrap_or(&self.solid)
    }

    pub fn has_hidden_tiers(&self) -> bool {
        self.tiers.iter().any(|tier| tier.hidden)
    }

    pub fn set_tier_hidden(&mut self, id: u64, hidden: bool) -> Result<(), String> {
        let index = self
            .tiers
            .iter()
            .position(|tier| tier.id == id)
            .ok_or("Tier not found.")?;
        if self.tiers[index].hidden != hidden {
            let display = self
                .project_visible_tiers(|tier| if tier.id == id { hidden } else { tier.hidden })?;
            self.checkpoint();
            self.tiers[index].hidden = hidden;
            self.display_override = display;
        }
        Ok(())
    }

    pub fn set_tier_preform(&mut self, id: u64, preform: bool) -> Result<(), String> {
        let index = self
            .tiers
            .iter()
            .position(|tier| tier.id == id)
            .ok_or("Tier not found.")?;
        if self.tiers[index].preform != preform {
            self.checkpoint();
            self.tiers[index].preform = preform;
        }
        Ok(())
    }

    pub fn material(&self) -> crate::material::GemMaterial {
        self.metadata.material.clone()
    }
    /// Coalesce a continuous property edit without rebuilding the cut geometry.
    pub fn set_material(
        &mut self,
        material: crate::material::GemMaterial,
        checkpoint: bool,
    ) -> Result<(), String> {
        material.validate()?;
        if material == self.material() {
            return Ok(());
        }
        if checkpoint {
            self.checkpoint();
        } else {
            self.redo.clear();
            self.revision += 1;
        }
        self.metadata.material = material;
        Ok(())
    }
    pub fn authoring(&self) -> Authoring {
        Authoring {
            title: self.title.clone(),
            metadata: self.metadata.clone(),
            rough_mm: self.rough_mm,
            rough_frame: self.rough_frame,
            reverse_instructions: self.reverse_instructions,
            imported: self.imported.clone(),
            gear: self.gear,
            next_id: self.next_id,
            tiers: self.tiers.clone(),
            instruction_order: self.instruction_order.clone(),
        }
    }
    pub fn from_authoring(a: Authoring) -> Result<Self, String> {
        validate_authoring(&a)?;
        let mut s = Self::default();
        s.install(a);
        Ok(s)
    }
    fn install(&mut self, a: Authoring) {
        self.title = a.title;
        self.metadata = a.metadata;
        self.rough_mm = a.rough_mm;
        self.rough_frame = a.rough_frame;
        self.reverse_instructions = a.reverse_instructions;
        self.imported = a.imported;
        self.gear = a.gear;
        self.next_id = a.next_id;
        self.tiers = a.tiers;
        self.instruction_order = a.instruction_order;
        self.regenerate();
    }
    fn checkpoint(&mut self) {
        if self.undo.len() == MAX_UNDO_STEPS {
            self.undo.pop_front();
        }
        self.undo.push_back(self.authoring());
        self.redo.clear();
        self.revision += 1;
    }
    fn allocate(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }
    pub fn is_valid(&self) -> bool {
        self.tiers.iter().all(|t| t.error.is_none())
    }
    pub fn invalid_count(&self) -> usize {
        self.tiers.iter().filter(|t| t.error.is_some()).count()
    }
    pub fn has_source_geometry(&self) -> bool {
        self.tiers.iter().any(Tier::has_source_geometry)
    }
    pub fn depth_limit(&self) -> f64 {
        rough_solid(self.rough_mm, self.rough_frame)
            .vertices()
            .iter()
            .map(|v| v.length())
            .fold(0.0, f64::max)
            + 0.05
    }
    pub fn view_extent(&self) -> f64 {
        rough_solid(self.rough_mm, self.rough_frame)
            .vertices()
            .iter()
            .map(|v| v.x.abs().max(v.y.abs()).max(v.z.abs()))
            .fold(0.0, f64::max)
    }
    pub fn rough_volume(&self) -> f64 {
        self.rough_mm.iter().product::<f64>() / MM_PER_UNIT.powi(3)
            * self.rough_frame[0]
                .dot(self.rough_frame[1].cross(self.rough_frame[2]))
                .abs()
    }
    /// Initial physical rough, including authored size and orientation.
    pub fn initial_rough(&self) -> Solid {
        rough_solid(self.rough_mm, self.rough_frame)
    }
    pub fn validate_spec(&self, s: CutSpec) -> Result<(), String> {
        crate::gears::validate(s.gear)?;
        let mut check = s;
        check.offset = 0.0;
        check.validate()?;
        if !s.offset.is_finite() || s.offset.abs() > self.depth_limit() * 2.0 {
            return Err("Depth is outside the rough's supported range.".into());
        }
        Ok(())
    }
    fn make_tier(
        &mut self,
        spec: CutSpec,
        meets: Vec<Meet>,
        override_depth: bool,
    ) -> Result<Tier, String> {
        self.validate_spec(spec)?;
        if self.tiers.len() >= MAX_TIERS || meets.len() > 2 {
            return Err("Supports 256 tiers and two meets per tier.".into());
        }
        let mut orientation = spec;
        orientation.offset = 0.0;
        let teeth = if spec.angle == 0.0 {
            vec![spec.index % spec.gear]
        } else {
            orientation.indices()?
        };
        let existing: usize = self.tiers.iter().map(|tier| tier.facets.len()).sum();
        check_facet_count(existing + teeth.len())?;
        let id = self.allocate();
        let facets = teeth
            .into_iter()
            .map(|tooth| Facet {
                id: self.allocate(),
                tooth,
                frosted: false,
                source: None,
            })
            .collect();
        Ok(Tier {
            id,
            name: format!("{} {}", spec.side.name(), self.tiers.len() + 1),
            instructions: String::new(),
            hidden: false,
            preform: false,
            spec,
            facets,
            meets,
            override_depth,
            planes: vec![],
            error: None,
        })
    }
    pub fn preview(&self, spec: CutSpec) -> Result<Preview, String> {
        self.preview_meets(spec, &[], false)
    }
    pub fn preview_meets(
        &self,
        spec: CutSpec,
        meets: &[Meet],
        override_depth: bool,
    ) -> Result<Preview, String> {
        if !self.is_valid() {
            return Err("Repair or delete invalid tiers before adding a cut.".into());
        }
        let mut draft = self.working_copy();
        let tier = draft.make_tier(spec, meets.to_vec(), override_depth)?;
        draft.tiers.push(tier);
        draft.regenerate();
        let tier = draft.tiers.last().unwrap();
        if let Some(e) = &tier.error {
            return Err(e.clone());
        }
        Ok(Preview {
            removed_volume: self.solid.volume() - draft.solid.volume(),
            solid: draft.solid.clone(),
            display_override: draft.display_override,
            planes: tier.planes.clone(),
            spec: tier.spec,
        })
    }
    pub fn commit(&mut self, spec: CutSpec) -> Result<(), String> {
        self.commit_meets(spec, vec![], false)
    }
    pub fn commit_meets(
        &mut self,
        spec: CutSpec,
        meets: Vec<Meet>,
        override_depth: bool,
    ) -> Result<(), String> {
        self.preview_meets(spec, &meets, override_depth)?;
        self.checkpoint();
        let tier = self.make_tier(spec, meets, override_depth)?;
        self.instruction_order.push(tier.id);
        self.tiers.push(tier);
        self.regenerate();
        Ok(())
    }
    pub fn working_copy(&self) -> Self {
        let mut s = Self::default();
        s.install(self.authoring());
        s
    }
    pub fn edit_candidate(
        &self,
        id: u64,
        spec: CutSpec,
        teeth: &[u32],
        meets: Vec<Meet>,
        override_depth: bool,
    ) -> Result<Self, String> {
        self.edit_candidate_impl(id, spec, teeth, meets, override_depth, false)
    }
    pub fn edit_rotated_candidate(
        &self,
        id: u64,
        spec: CutSpec,
        teeth: &[u32],
        meets: Vec<Meet>,
        override_depth: bool,
    ) -> Result<Self, String> {
        self.edit_candidate_impl(id, spec, teeth, meets, override_depth, true)
    }
    fn edit_candidate_impl(
        &self,
        id: u64,
        spec: CutSpec,
        teeth: &[u32],
        meets: Vec<Meet>,
        override_depth: bool,
        rotate_ids: bool,
    ) -> Result<Self, String> {
        let mut check = spec;
        check.symmetry = 1;
        self.validate_spec(check)?;
        if teeth.is_empty()
            || teeth.len() > 360
            || meets.len() > 2
            || teeth.iter().any(|t| *t >= spec.gear)
        {
            return Err("Enter 1–360 distinct integer indices within the tier's gear.".into());
        }
        if teeth.iter().collect::<BTreeSet<_>>().len() != teeth.len() {
            return Err("Duplicate tooth in tier.".into());
        }
        let mut draft = self.working_copy();
        let i = draft
            .tiers
            .iter()
            .position(|t| t.id == id)
            .ok_or("Tier not found")?;
        let previous = draft.tiers[i].facets.clone();
        let existing: usize = self.tiers.iter().map(|tier| tier.facets.len()).sum();
        check_facet_count(existing - previous.len() + teeth.len())?;
        if draft.tiers[i].has_source_geometry() {
            return Err("Review imported directions and explicitly create editable integer-index tiers before editing this source tier.".into());
        }
        // A uniform rotation moves the same facets. Editing or reordering an
        // explicit tooth set instead preserves identities by their old tooth;
        // removed facets must not lend their IDs to unrelated replacements.
        let shift = (teeth[0] + spec.gear - previous[0].tooth % spec.gear) % spec.gear;
        let rotation = rotate_ids
            && spec.gear == draft.tiers[i].spec.gear
            && previous.len() == teeth.len()
            && previous
                .iter()
                .zip(teeth)
                .all(|(old, new)| (old.tooth + shift) % spec.gear == *new);
        let facets = teeth
            .iter()
            .enumerate()
            .map(|(n, tooth)| {
                let retained = if rotation {
                    previous.get(n)
                } else {
                    previous.iter().find(|f| f.tooth == *tooth)
                };
                Facet {
                    id: retained.map(|f| f.id).unwrap_or_else(|| draft.allocate()),
                    tooth: *tooth,
                    frosted: retained.is_some_and(|f| f.frosted),
                    source: None,
                }
            })
            .collect();
        let tier = &mut draft.tiers[i];
        tier.spec = spec;
        tier.spec.index = teeth[0];
        tier.facets = facets;
        tier.meets = meets;
        tier.override_depth = override_depth;
        draft.regenerate();
        Ok(draft)
    }
    pub fn apply_candidate(&mut self, mut draft: Self) {
        // Geometry previews must not overwrite a material edited after previewing.
        draft.metadata.material = self.metadata.material.clone();
        self.checkpoint();
        self.install(draft.authoring());
    }
    pub fn set_rough(&mut self, rough_mm: [f64; 3]) -> Result<(), String> {
        let mut a = self.authoring();
        a.rough_mm = rough_mm;
        validate_authoring(&a)?;
        self.checkpoint();
        self.install(a);
        Ok(())
    }
    pub fn change_gear(&mut self, gear: u32) -> Result<(), String> {
        crate::gears::validate(gear)?;
        if gear != self.gear {
            self.checkpoint();
            self.gear = gear;
        }
        Ok(())
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    pub fn undo(&mut self) -> bool {
        if let Some(a) = self.undo.pop_back() {
            self.redo.push(self.authoring());
            self.install(a);
            self.revision += 1;
            true
        } else {
            false
        }
    }
    pub fn redo(&mut self) -> bool {
        if let Some(a) = self.redo.pop() {
            self.undo.push_back(self.authoring());
            self.install(a);
            self.revision += 1;
            true
        } else {
            false
        }
    }
    pub fn new_block(&mut self) {
        *self = Self::default();
    }
    pub fn planes(&self) -> Vec<Plane> {
        self.tiers
            .iter()
            .flat_map(|t| t.planes.iter().copied())
            .collect()
    }
    pub fn stage_ids(&self) -> Vec<u64> {
        std::iter::once(0)
            .chain(self.tiers.iter().map(|t| t.id))
            .collect()
    }
    pub fn stage_solid(&self, id: u64) -> Option<&Solid> {
        self.stages.get(&id).map(|s| &s.solid)
    }
    pub fn stage_name(&self, id: u64) -> String {
        self.tiers
            .iter()
            .find(|t| t.id == id)
            .map(|t| format!("After {}", t.name))
            .unwrap_or_else(|| "Rough block".into())
    }
    pub fn resolve_meet(&self, meet: &Meet) -> Result<Vec3, String> {
        resolve_target(
            self.stages
                .get(&meet.stage)
                .ok_or("Referenced construction stage is missing or invalid")?,
            &meet.target,
        )
    }

    pub fn vertex_refs(&self, stage: u64) -> Vec<(Vec3, VertexRef)> {
        let Some(s) = self.stages.get(&stage) else {
            return vec![];
        };
        s.solid
            .vertices()
            .into_iter()
            .filter_map(|p| {
                let refs: Vec<_> = s
                    .planes
                    .iter()
                    .filter(|(_, plane)| {
                        (plane.normal.dot(p) - plane.offset).abs() < MEET_TOLERANCE
                    })
                    .map(|(r, _)| *r)
                    .collect();
                for i in 0..refs.len() {
                    for j in i + 1..refs.len() {
                        for k in j + 1..refs.len() {
                            let v = VertexRef {
                                faces: [refs[i], refs[j], refs[k]],
                            };
                            if resolve_vertex(s, &v).is_ok() {
                                return Some((p, v));
                            }
                        }
                    }
                }
                None
            })
            .collect()
    }
    pub fn edge_refs(&self, stage: u64) -> Vec<(Vec3, Vec3, VertexRef, VertexRef)> {
        let Some(s) = self.stages.get(&stage) else {
            return vec![];
        };
        let vertices = self.vertex_refs(stage);
        let mut result = vec![];
        for f in &s.solid.faces {
            for i in 0..f.vertices.len() {
                let mut a = f.vertices[i];
                let mut b = f.vertices[(i + 1) % f.vertices.len()];
                if (a.x, a.y, a.z) > (b.x, b.y, b.z) {
                    std::mem::swap(&mut a, &mut b);
                }
                if result
                    .iter()
                    .any(|(x, y, _, _): &(Vec3, Vec3, VertexRef, VertexRef)| x.near(a) && y.near(b))
                {
                    continue;
                }
                let va = vertices.iter().find(|(p, _)| p.near(a));
                let vb = vertices.iter().find(|(p, _)| p.near(b));
                if let (Some((_, va)), Some((_, vb))) = (va, vb) {
                    result.push((a, b, va.clone(), vb.clone()));
                }
            }
        }
        result
    }

    pub fn split_facet(&mut self, tier_id: u64, facet_id: u64) -> Result<u64, String> {
        if self.tiers.len() >= MAX_TIERS {
            return Err("Tier limit reached.".into());
        }
        let i = self
            .tiers
            .iter()
            .position(|t| t.id == tier_id)
            .ok_or("Tier not found")?;
        if self.tiers[i].facets.len() < 2 {
            return Err("This facet is already independent.".into());
        }
        let f = self.tiers[i]
            .facets
            .iter()
            .position(|f| f.id == facet_id)
            .ok_or("Facet not found")?;
        let original = self.tiers[i].clone();
        if original.has_source_geometry() {
            return Err("Resolve the source directions through Import / gear review before separating this tier.".into());
        }
        let old_tooth = original.facets[0].tooth;
        let selected_tooth = original.facets[f].tooth;
        let remaining_tooth = original
            .facets
            .iter()
            .find(|facet| facet.id != facet_id)
            .unwrap()
            .tooth;
        let rotate = |meets: &[Meet], tooth: u32| -> Result<Vec<Meet>, String> {
            let phi = std::f64::consts::TAU * (tooth as f64 - old_tooth as f64)
                / original.spec.gear as f64;
            let mut result = meets.to_vec();
            for meet in &mut result {
                let stage = self
                    .stages
                    .get(&meet.stage)
                    .ok_or("Repair invalid meetpoints before making a facet independent.")?;
                let mut replacements = BTreeMap::new();
                for reference in meet.refs() {
                    let plane = stage
                        .planes
                        .get(&reference)
                        .ok_or("Meet target is missing.")?;
                    let n = Vec3::new(
                        plane.normal.x * phi.cos() + plane.normal.y * phi.sin(),
                        -plane.normal.x * phi.sin() + plane.normal.y * phi.cos(),
                        plane.normal.z,
                    );
                    let matches: Vec<_> = stage
                        .planes
                        .iter()
                        .filter(|(_, p)| {
                            p.normal.near(n) && (p.offset - plane.offset).abs() < MEET_TOLERANCE
                        })
                        .collect();
                    if matches.len() != 1 {
                        return Err("This facet's rotated meet target is ambiguous or absent. Retarget/delete that link before splitting.".into());
                    }
                    replacements.insert(reference, *matches[0].0);
                }
                meet.replace_refs(&replacements);
            }
            Ok(result)
        };
        let independent_meets = rotate(&original.meets, selected_tooth)?;
        let remaining_meets = rotate(&original.meets, remaining_tooth)?;
        self.checkpoint();
        let facet = self.tiers[i].facets.remove(f);
        self.tiers[i].spec.index = remaining_tooth;
        self.tiers[i].spec.symmetry = self.tiers[i].facets.len() as u32;
        self.tiers[i].meets = remaining_meets;
        let mut independent = self.tiers[i].clone();
        independent.meets = independent_meets;
        independent.id = self.allocate();
        independent.name = format!("{} · independent", independent.name);
        independent.spec.index = facet.tooth;
        independent.spec.symmetry = 1;
        independent.facets = vec![facet];
        let new_id = independent.id;
        let face_ref = FaceRef::Facet(facet_id);
        self.tiers.insert(i + 1, independent);
        for tier in &mut self.tiers {
            for meet in &mut tier.meets {
                if meet.stage == tier_id && meet.refs().contains(&face_ref) {
                    meet.stage = new_id;
                }
            }
        }
        let at = self
            .instruction_order
            .iter()
            .position(|id| *id == tier_id)
            .map(|i| i + 1)
            .unwrap_or(self.instruction_order.len());
        self.instruction_order.insert(at, new_id);
        self.regenerate();
        Ok(new_id)
    }
    pub fn delete_tier(&mut self, id: u64) -> Result<usize, String> {
        let i = self
            .tiers
            .iter()
            .position(|t| t.id == id)
            .ok_or("Tier not found")?;
        self.checkpoint();
        let deleted = self.tiers.remove(i);
        self.instruction_order.retain(|x| *x != id);
        let previous = i.checked_sub(1).and_then(|p| self.tiers.get(p)).cloned();
        let mut replacements = BTreeMap::new();
        if let Some(prev) = &previous {
            for f in &deleted.facets {
                let matches: Vec<_> = prev
                    .facets
                    .iter()
                    .filter(|p| {
                        p.source.is_none()
                            && f.source.is_none()
                            && p.tooth as u64 * deleted.spec.gear as u64
                                == f.tooth as u64 * prev.spec.gear as u64
                    })
                    .collect();
                if matches.len() == 1 {
                    replacements.insert(FaceRef::Facet(f.id), FaceRef::Facet(matches[0].id));
                }
            }
        }
        let originals: Vec<_> = self.tiers.iter().map(|t| t.meets.clone()).collect();
        for tier in &mut self.tiers {
            for meet in &mut tier.meets {
                if meet.stage == id {
                    meet.stage = previous.as_ref().map(|p| p.id).unwrap_or(0);
                }
                meet.replace_refs(&replacements);
            }
        }
        self.regenerate();
        for (tier, original) in self.tiers.iter_mut().zip(&originals) {
            if tier.error.is_some() {
                tier.meets = original.clone();
            }
        }
        self.regenerate();
        Ok(self
            .tiers
            .iter()
            .zip(originals)
            .map(|(tier, before)| {
                tier.meets
                    .iter()
                    .zip(before)
                    .filter(|(after, before)| **after != *before)
                    .count()
            })
            .sum())
    }

    pub fn regenerate(&mut self) {
        self.stages.clear();
        let mut solid = rough_solid(self.rough_mm, self.rough_frame);
        let mut registry = rough_planes(self.rough_mm, self.rough_frame);
        self.stages.insert(
            0,
            Stage {
                solid: solid.clone(),
                planes: registry.clone(),
            },
        );
        for i in 0..self.tiers.len() {
            self.tiers[i].planes.clear();
            self.tiers[i].error = None;
            let result = (|| -> Result<(Solid, Vec<Plane>, f64), String> {
                let tier = &self.tiers[i];
                let mut orientation = tier.spec;
                orientation.offset = 0.0;
                orientation.symmetry = 1;
                orientation.validate()?;
                if tier.facets.is_empty() {
                    return Err("Tier has no facets.".into());
                }
                let normal = facet_plane(tier, &tier.facets[0], i)?.normal;
                if tier.has_source_geometry() && !tier.meets.is_empty() {
                    return Err("Source tiers cannot carry authored meet relationships until explicitly converted.".into());
                }
                let mut offsets = vec![];
                for meet in &tier.meets {
                    if meet.stage != 0 && !self.tiers[..i].iter().any(|t| t.id == meet.stage) {
                        return Err(
                            "Meetpoint requires a missing or later construction stage (cycle)."
                                .into(),
                        );
                    }
                    let stage = self
                        .stages
                        .get(&meet.stage)
                        .ok_or("Parent stage is invalid; repair its tier first.")?;
                    // A meet may not refer to a feature created after its captured stage.
                    let target = resolve_target(stage, &meet.target)?;
                    offsets.push(normal.dot(target));
                }
                let mut offset = tier.spec.offset;
                if let Some(first) = offsets.first() {
                    if offsets.iter().any(|o| (o - first).abs() > MEET_TOLERANCE) {
                        return Err("The chosen angle cannot reach both meets at one depth. Adjust the angle/targets or delete a relationship.".into());
                    }
                    if tier.override_depth && (offset - first).abs() > MEET_TOLERANCE {
                        return Err("Manual depth does not satisfy the stored meet. Repair or delete the relationship.".into());
                    }
                    if !tier.override_depth {
                        offset = *first;
                    }
                }
                if !offset.is_finite() || offset.abs() > 1e5 {
                    return Err("Invalid plane depth.".into());
                }
                let mut result = solid.clone();
                let mut planes = vec![];
                for facet in &tier.facets {
                    let mut p = facet_plane(tier, facet, i)?;
                    if facet.source.is_none() {
                        p.offset = offset;
                    }
                    result = result.clipped_with_finish(p, facet.frosted)?;
                    planes.push(p);
                }
                if solid.volume() - result.volume() <= EPS {
                    return Err("Tier removes no material at this stage. Change its depth/angle or delete it.".into());
                }
                result.validate_closed()?;
                Ok((result, planes, offset))
            })();
            match result {
                Ok((result, planes, offset)) => {
                    solid = result;
                    self.tiers[i].spec.offset = offset;
                    self.tiers[i].planes = planes.clone();
                    for (f, p) in self.tiers[i].facets.iter().zip(planes) {
                        registry.insert(FaceRef::Facet(f.id), p);
                    }
                    self.stages.insert(
                        self.tiers[i].id,
                        Stage {
                            solid: solid.clone(),
                            planes: registry.clone(),
                        },
                    );
                }
                Err(e) => self.tiers[i].error = Some(e),
            }
        }
        self.solid = solid;
        self.display_override = self
            .project_visible_tiers(|tier| tier.hidden)
            .unwrap_or_default();
    }

    fn project_visible_tiers(
        &self,
        hidden: impl Fn(&Tier) -> bool,
    ) -> Result<Option<Solid>, String> {
        if !self.tiers.iter().any(&hidden) {
            return Ok(None);
        }
        let mut solid = self.initial_rough();
        for (plane, facet) in self
            .tiers
            .iter()
            .filter(|tier| !hidden(tier))
            .flat_map(|tier| tier.planes.iter().zip(&tier.facets))
        {
            // Already solved planes define the display. Removing a constraint
            // cannot empty the solid or alter the recorded meetpoint solution.
            solid = solid
                .clipped_with_finish(*plane, facet.frosted)
                .map_err(|e| format!("Could not preview tier visibility: {e}"))?;
        }
        solid
            .validate_closed()
            .map_err(|e| format!("Could not preview tier visibility: {e}"))?;
        Ok(Some(solid))
    }

    /// Keep preforms, final faces, invalid tiers and tiers used by stored meets.
    /// The complete construction and persisted instruction order remain available.
    pub fn instruction_tiers(&self) -> impl Iterator<Item = (usize, &Tier)> {
        let mut included = BTreeSet::new();
        for face in &self.solid.faces {
            if let Some(index) = face.tier {
                included.insert(self.tiers[index].id);
            }
        }
        let mut parents = BTreeSet::new();
        let mut referenced_facets = BTreeSet::new();
        for meet in self.tiers.iter().flat_map(|tier| &tier.meets) {
            parents.insert(meet.stage);
            for reference in meet.refs() {
                if let FaceRef::Facet(id) = reference {
                    referenced_facets.insert(id);
                }
            }
        }
        let indices: BTreeMap<_, _> = self
            .tiers
            .iter()
            .enumerate()
            .filter_map(|(index, tier)| {
                (tier.preform
                    || tier.error.is_some()
                    || included.contains(&tier.id)
                    || parents.contains(&tier.id)
                    || tier
                        .facets
                        .iter()
                        .any(|facet| referenced_facets.contains(&facet.id)))
                .then_some((tier.id, (index, tier)))
            })
            .collect();
        self.instruction_order
            .iter()
            .filter_map(move |id| indices.get(id).copied())
    }

    /// Reordering instructions never changes construction geometry or captured stages.
    pub fn reorder_instructions(&mut self, order: Vec<u64>) -> Result<(), String> {
        let mut a = self.authoring();
        a.instruction_order = order;
        let candidate = Self::from_authoring(a)?;
        self.apply_candidate(candidate);
        Ok(())
    }
    pub fn reorder_construction(&mut self, order: Vec<u64>) -> Result<(), String> {
        let mut a = self.authoring();
        let ids: BTreeSet<_> = a.tiers.iter().map(|t| t.id).collect();
        if order.len() != ids.len() || order.iter().copied().collect::<BTreeSet<_>>() != ids {
            return Err("Construction order must contain every tier exactly once.".into());
        }
        a.tiers
            .sort_by_key(|t| order.iter().position(|id| *id == t.id).unwrap());
        let candidate = Self::from_authoring(a)?;
        self.apply_candidate(candidate);
        Ok(())
    }

    pub fn instruction_tooth(&self, tooth: u32, gear: u32) -> u32 {
        if self.reverse_instructions {
            (gear - tooth % gear) % gear
        } else {
            tooth % gear
        }
    }

    /// Check the actual sequence, including features removed by intervening cuts.
    pub fn instruction_warnings(&self) -> Vec<String> {
        let mut stage = Stage {
            solid: rough_solid(self.rough_mm, self.rough_frame),
            planes: rough_planes(self.rough_mm, self.rough_frame),
        };
        let mut completed = BTreeSet::from([0]);
        let mut warnings = vec![];
        for (step, (_, tier)) in self.instruction_tiers().enumerate() {
            let prefix = format!("Step {} ({}):", step + 1, tier.name);
            if let Some(error) = &tier.error {
                warnings.push(format!("{prefix} invalid construction tier: {error}"));
                continue;
            }
            for meet in &tier.meets {
                if !completed.contains(&meet.stage) {
                    warnings.push(format!(
                        "{prefix} required construction stage {} has not been cut.",
                        meet.stage
                    ));
                } else if let Err(e) = resolve_target(&stage, &meet.target) {
                    warnings.push(format!(
                        "{prefix} meet is unavailable in this cutting sequence: {e}"
                    ));
                }
            }
            let before = stage.solid.volume();
            let mut next = stage.solid.clone();
            let result = tier.planes.iter().try_for_each(|p| {
                next = next.clipped(*p)?;
                Ok::<_, String>(())
            });
            if let Err(e) = result {
                warnings.push(format!("{prefix} cannot cut: {e}"));
                continue;
            }
            if before - next.volume() <= EPS {
                warnings.push(format!(
                    "{prefix} removes no material in this cutting sequence."
                ));
            }
            stage.solid = next;
            for (f, p) in tier.facets.iter().zip(&tier.planes) {
                stage.planes.insert(FaceRef::Facet(f.id), *p);
            }
            completed.insert(tier.id);
        }
        warnings
    }
}

fn facet_plane(tier: &Tier, facet: &Facet, ordinal: usize) -> Result<Plane, String> {
    if let Some(source) = facet.source {
        return Ok(Plane {
            normal: source.normal,
            offset: source.depth_mm / MM_PER_UNIT,
            tier: ordinal,
        });
    }
    let mut spec = tier.spec;
    spec.index = facet.tooth;
    spec.symmetry = 1;
    spec.offset = 0.0;
    let mut p = spec.planes(ordinal)?[0];
    p.offset = tier.spec.offset;
    Ok(p)
}
fn rough_planes(mm: [f64; 3], frame: [Vec3; 3]) -> BTreeMap<FaceRef, Plane> {
    let normals = [
        Vec3::new(1., 0., 0.),
        Vec3::new(-1., 0., 0.),
        Vec3::new(0., 1., 0.),
        Vec3::new(0., -1., 0.),
        Vec3::new(0., 0., 1.),
        Vec3::new(0., 0., -1.),
    ];
    normals
        .into_iter()
        .enumerate()
        .map(|(i, normal)| {
            let raw = frame_normal(frame, normal);
            (
                FaceRef::Rough(i as u8),
                Plane {
                    normal: raw.normalized(),
                    offset: mm[i / 2] / (2.0 * MM_PER_UNIT * raw.length()),
                    tier: usize::MAX,
                },
            )
        })
        .collect()
}
pub fn frame_point(frame: [Vec3; 3], p: Vec3) -> Vec3 {
    frame[0] * p.x + frame[1] * p.y + frame[2] * p.z
}
pub fn frame_normal(frame: [Vec3; 3], n: Vec3) -> Vec3 {
    let [a, b, c] = frame;
    (b.cross(c) * n.x + c.cross(a) * n.y + a.cross(b) * n.z) / a.dot(b.cross(c))
}
fn rough_solid(mm: [f64; 3], frame: [Vec3; 3]) -> Solid {
    let mut s = Solid::cube();
    for f in &mut s.faces {
        f.normal = frame_normal(frame, f.normal).normalized();
        for p in &mut f.vertices {
            p.x *= mm[0] / 10.0;
            p.y *= mm[1] / 10.0;
            p.z *= mm[2] / 10.0;
            *p = frame_point(frame, *p);
        }
        if frame[0].dot(frame[1].cross(frame[2])) < 0.0 {
            f.vertices.reverse();
        }
    }
    s
}
fn resolve_vertex(stage: &Stage, v: &VertexRef) -> Result<Vec3, String> {
    let [a, b, c] = v.faces.map(|r| {
        stage
            .planes
            .get(&r)
            .copied()
            .ok_or("Referenced facet is missing; repair or delete this meet.")
    });
    let (a, b, c) = (a?, b?, c?);
    let determinant = a.normal.dot(b.normal.cross(c.normal));
    if determinant.abs() < 1e-10 {
        return Err("Referenced planes no longer define a unique vertex.".into());
    }
    let p = (b.normal.cross(c.normal) * a.offset
        + c.normal.cross(a.normal) * b.offset
        + a.normal.cross(b.normal) * c.offset)
        / determinant;
    if !p.finite()
        || !stage
            .solid
            .vertices()
            .iter()
            .any(|v| (*v - p).length() < MEET_TOLERANCE)
    {
        return Err("Referenced vertex disappeared. Repair or delete this meet.".into());
    }
    Ok(p)
}
fn resolve_target(stage: &Stage, target: &MeetTarget) -> Result<Vec3, String> {
    match target {
        MeetTarget::Vertex(v) => resolve_vertex(stage, v),
        MeetTarget::Edge { a, b, position } => {
            let (a, b) = (resolve_vertex(stage, a)?, resolve_vertex(stage, b)?);
            let length = (b - a).length();
            if length < MEET_TOLERANCE {
                return Err("Referenced edge is degenerate.".into());
            }
            let is_edge = stage.solid.faces.iter().any(|f| {
                (0..f.vertices.len()).any(|i| {
                    let x = f.vertices[i];
                    let y = f.vertices[(i + 1) % f.vertices.len()];
                    (x.near(a) && y.near(b)) || (x.near(b) && y.near(a))
                })
            });
            if !is_edge {
                return Err("Referenced edge disappeared. Repair or delete this meet.".into());
            }
            let fraction = match *position {
                EdgePosition::Fraction(f) => f,
                EdgePosition::Millimeters(mm) => mm / (length * MM_PER_UNIT),
            };
            if !fraction.is_finite() || !(0.0..=1.0).contains(&fraction) {
                return Err("Meet position is outside the selected edge.".into());
            }
            Ok(a + (b - a) * fraction)
        }
    }
}
fn check_facet_count(count: usize) -> Result<(), String> {
    if count > MAX_FACETS {
        return Err(format!(
            "A design supports at most {MAX_FACETS} authored facets."
        ));
    }
    Ok(())
}

pub fn validate_authoring(a: &Authoring) -> Result<(), String> {
    if a.title.len() > 512
        || a.tiers.len() > MAX_TIERS
        || !(3..=3600).contains(&a.gear)
        || a.rough_mm
            .iter()
            .any(|v| !v.is_finite() || !(0.1..=1000.0).contains(v))
    {
        return Err("Invalid design header or rough dimensions (0.1–1000 mm).".into());
    }
    check_facet_count(a.tiers.iter().map(|tier| tier.facets.len()).sum())?;
    if a.rough_frame
        .iter()
        .any(|v| !v.finite() || (v.length() - 1.0).abs() > 1e-8)
        || a.rough_frame[0]
            .dot(a.rough_frame[1].cross(a.rough_frame[2]))
            .abs()
            < 1e-6
    {
        return Err("Invalid or degenerate rough coordinate frame.".into());
    }
    let m = &a.metadata;
    m.material.validate()?;
    if [&m.author, &m.date, &m.shape].iter().any(|s| s.len() > 512)
        || m.comments.len() > 65536
        || m.headers.iter().chain(&m.footers).any(|s| s.len() > 512)
    {
        return Err("Design information exceeds the supported text limits.".into());
    }
    for (range, min, max) in [(m.ri_range, 1.0, 10.0), (m.size_range_mm, 0.1, 1000.0)] {
        if let Some([a, b]) = range
            && (!a.is_finite() || !b.is_finite() || a < min || b > max || a > b)
        {
            return Err("Invalid suitability range in design information.".into());
        }
    }
    if let Some(imported) = &a.imported
        && (imported.format.len() > 32
            || imported.filename.len() > 1024
            || imported.original_hex.len() > 4 * 1024 * 1024
            || !imported.original_hex.len().is_multiple_of(2)
            || !imported.original_hex.bytes().all(|b| b.is_ascii_hexdigit())
            || !imported.millimeters_per_source_unit.is_finite()
            || imported.millimeters_per_source_unit <= 0.0
            || imported.notes.len() > 128
            || imported.notes.iter().any(|s| s.len() > 8192))
    {
        return Err("Invalid imported-source provenance record.".into());
    }
    let mut ids = BTreeSet::new();
    let mut max_id = 0;
    for tier in &a.tiers {
        if tier.id == 0
            || !ids.insert(tier.id)
            || tier.name.len() > 512
            || tier.instructions.len() > 8192
            || tier.facets.is_empty()
            || tier.facets.len() > 360
            || tier.meets.len() > 2
        {
            return Err("Invalid/duplicate tier identity or tier size.".into());
        }
        max_id = max_id.max(tier.id);
        let mut s = tier.spec;
        s.offset = 0.0;
        s.symmetry = 1;
        s.validate()?;
        if !tier.spec.offset.is_finite()
            || tier.spec.offset.abs() > 1e5
            || tier.spec.symmetry == 0
            || tier.spec.symmetry > 360
        {
            return Err("Invalid saved depth.".into());
        }
        let mut teeth = BTreeSet::new();
        if tier.has_source_geometry()
            && (a.imported.is_none()
                || tier.facets.iter().any(|f| f.source.is_none())
                || !tier.meets.is_empty())
        {
            return Err("Imported source tiers require provenance, only source facets, and no inferred relationships.".into());
        }
        for f in &tier.facets {
            if f.id == 0
                || !ids.insert(f.id)
                || f.tooth >= tier.spec.gear
                || (f.source.is_none() && !teeth.insert(f.tooth))
            {
                return Err("Invalid/duplicate facet identity or tooth.".into());
            }
            if let Some(p) = f.source
                && (!p.normal.finite()
                    || (p.normal.length() - 1.0).abs() > 1e-8
                    || !p.depth_mm.is_finite()
                    || p.depth_mm.abs() > 500_000.0
                    || p.index_angle.is_some_and(|v| !v.is_finite()))
            {
                return Err("Invalid imported source cutting plane.".into());
            }
            max_id = max_id.max(f.id);
        }
        for meet in &tier.meets {
            if let MeetTarget::Edge { position, .. } = &meet.target {
                let value = match position {
                    EdgePosition::Fraction(v) | EdgePosition::Millimeters(v) => *v,
                };
                if !value.is_finite() {
                    return Err("Nonfinite meet position.".into());
                }
            }
            max_id = max_id.max(meet.stage);
            for r in meet.refs() {
                if let FaceRef::Facet(id) = r {
                    max_id = max_id.max(id);
                } else if let FaceRef::Rough(n) = r
                    && n > 5
                {
                    return Err("Invalid rough face reference.".into());
                }
            }
        }
    }
    let order: BTreeSet<_> = a.instruction_order.iter().copied().collect();
    let tiers: BTreeSet<_> = a.tiers.iter().map(|t| t.id).collect();
    if order != tiers
        || order.len() != a.instruction_order.len()
        || a.next_id <= max_id
        || a.next_id > u64::MAX - 1_000_000
    {
        return Err("Invalid instruction order or identity counter.".into());
    }
    Ok(())
}
