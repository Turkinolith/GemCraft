//! Structured GemCraft operations used by the MCP server and desktop connection.
use crate::{
    geometry::CutSpec,
    parametric::{Document, MM_PER_UNIT, Meet},
    size_yield::Measurements,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "operation", rename_all = "snake_case")]
pub enum DesignOperation {
    Inspect,
    MeetTargets {
        stage: Option<u64>,
    },
    PreviewCut {
        spec: CutSpec,
        #[serde(default)]
        meets: Vec<Meet>,
    },
    CommitCut {
        spec: CutSpec,
        #[serde(default)]
        meets: Vec<Meet>,
    },
    Undo,
    Redo,
    /// The whole design as compact .gemcraft JSON, for tools that work on a copy.
    Snapshot,
    /// Replace the design with an edited copy as one undo step.
    Install {
        gemcraft: String,
    },
}

impl DesignOperation {
    pub fn changes_design(&self) -> bool {
        matches!(
            self,
            Self::CommitCut { .. } | Self::Undo | Self::Redo | Self::Install { .. }
        )
    }

    pub fn run(self, doc: &mut Document) -> Result<Value, String> {
        match self {
            Self::Inspect => Ok(inspect(doc)),
            Self::MeetTargets { stage } => {
                let stage = stage
                    .or_else(|| doc.stage_ids().last().copied())
                    .unwrap_or(0);
                if doc.stage_solid(stage).is_none() {
                    return Err("Unknown or invalid construction stage.".into());
                }
                Ok(json!({
                    "stage":stage,
                    "units":"model units, 5 mm each",
                    "vertices":doc.vertex_refs(stage),
                    "edges":doc.edge_refs(stage),
                }))
            }
            Self::PreviewCut { spec, meets } => {
                let result = doc.preview_meets(spec, &meets, false)?;
                let faces: Vec<_> = result.solid.faces.iter().map(|face| json!({
                    "vertices":face.vertices,"normal":face.normal,"tier":face.tier,"frosted":face.frosted,
                })).collect();
                Ok(
                    json!({"revision":doc.revision,"spec":result.spec,"planes":result.planes,"faces":faces,
                    "removed_mm3":result.removed_volume * MM_PER_UNIT.powi(3)}),
                )
            }
            Self::CommitCut { spec, meets } => {
                doc.commit_meets(spec, meets, false)?;
                Ok(inspect(doc))
            }
            Self::Undo => {
                if !doc.undo() {
                    return Err("No operation to undo.".into());
                }
                Ok(inspect(doc))
            }
            Self::Redo => {
                if !doc.redo() {
                    return Err("No operation to redo.".into());
                }
                Ok(inspect(doc))
            }
            Self::Snapshot => Ok(json!({"gemcraft":snapshot(doc)?})),
            Self::Install { gemcraft } => {
                install(doc, crate::persistence::decode(gemcraft.as_bytes())?)?;
                Ok(inspect(doc))
            }
        }
    }
}

/// Compact .gemcraft text for the design.
pub fn snapshot(doc: &Document) -> Result<String, String> {
    let bytes = crate::persistence::encode(doc)?;
    serde_json::from_slice::<Value>(&bytes)
        .map(|v| v.to_string())
        .map_err(|e| e.to_string())
}

/// Replace `doc` with `draft`, material included, as one undo step.
pub fn install(doc: &mut Document, draft: Document) -> Result<(), String> {
    let draft = Document::from_authoring(draft.authoring())?;
    let material = draft.material();
    material.validate()?;
    doc.apply_candidate(draft);
    doc.set_material(material, false)
}

pub fn inspect(doc: &Document) -> Value {
    let m = Measurements::from_document(doc).ok();
    let warnings: Vec<_> = doc
        .tiers
        .iter()
        .filter_map(|tier| {
            tier.error
                .as_ref()
                .map(|error| json!({"id":tier.id,"error":error}))
        })
        .collect();
    json!({"title":doc.title,"revision":doc.revision,"gear":doc.gear,"rough_mm":doc.rough_mm,"material":doc.material(),
        "tiers":doc.tiers,"invalid_tiers":warnings,"face_count":doc.solid.faces.len(),"vertex_count":doc.solid.vertices().len(),
        "measurements":m.map(|m| json!({"length_mm":m.length,"width_mm":m.width,"height_mm":m.height,"volume_mm3":m.volume})),
        "can_undo":doc.can_undo(),"can_redo":doc.can_redo()})
}
