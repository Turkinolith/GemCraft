use gemcraft::{
    cutting_assistant::{Action, Playback},
    geometry::{CutSpec, Side},
    parametric::{Document, Meet, MeetTarget},
    persistence,
    printing::{self, Options},
};

#[test]
fn frosting_preserves_geometry_and_facet_identity_across_edit_save_and_history() {
    let mut doc = gemcraft::optimizer::demo().working_copy();
    let original = doc.solid.clone();
    let tier = doc.tiers[2].clone();
    let facet = tier.facets[0].id;
    doc.set_frosting(tier.id, Some(facet), false).unwrap();
    assert!(!doc.can_undo());

    doc.set_frosting(tier.id, Some(facet), true).unwrap();
    let mut shape = doc.solid.clone();
    for face in &mut shape.faces {
        face.frosted = false;
    }
    assert_eq!(shape, original);
    let visible: Vec<_> = doc.solid.faces.iter().filter(|face| face.frosted).collect();
    assert_eq!(visible.len(), 1);
    assert_eq!(doc.facet_for_face(visible[0]).unwrap().1.id, facet);

    let teeth: Vec<_> = tier.facets.iter().map(|f| (f.tooth + 1) % 96).collect();
    let rotated = doc
        .edit_rotated_candidate(tier.id, tier.spec, &teeth, vec![], false)
        .unwrap();
    assert_eq!(rotated.tiers[2].facets[0].id, facet);
    assert!(rotated.tiers[2].facets[0].frosted);

    let bytes = persistence::encode(&doc).unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&bytes).unwrap()["version"],
        6
    );
    let reopened = persistence::decode(&bytes).unwrap();
    assert_eq!(reopened.solid, doc.solid);
    let playback = Playback::new(&reopened).unwrap();
    assert!(playback.rows[2].placements[0].index.ends_with("Frosted"));
    let printed = printing::encode(
        &reopened,
        Options {
            layout: printing::Layout::Modern,
            ior: 1.766,
            angle_decimals: 2,
            abbreviated_annotations: true,
        },
    )
    .unwrap();
    assert!(String::from_utf8_lossy(&printed.bytes).contains("46726F73743A"));
    let export =
        gemcraft::exports::encode(&reopened, gemcraft::exports::Format::Obj, 1.766).unwrap();
    assert!(
        export
            .report
            .losses
            .iter()
            .any(|note| note.contains("frosting"))
    );

    assert!(doc.undo());
    assert_eq!(doc.solid, original);
    assert!(doc.redo());
    assert_eq!(doc.solid, reopened.solid);
    doc.set_tier_hidden(tier.id, true).unwrap();
    assert!(doc.display_solid().faces.iter().all(|face| !face.frosted));
    doc.set_tier_hidden(tier.id, false).unwrap();
    assert_eq!(doc.display_solid(), &reopened.solid);

    let preview = doc
        .preview(CutSpec {
            side: Side::Crown,
            angle: 0.,
            offset: 0.35,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(preview.solid.faces.iter().filter(|f| f.frosted).count(), 1);
}

#[test]
fn hide_replays_preview_planes_without_changing_physical_geometry_or_links() {
    let mut doc = persistence::load(std::path::Path::new(
        "assets/examples/Meetpoint Demo.gemcraft",
    ))
    .unwrap();
    let committed = doc.solid.clone();
    let before = persistence::encode(&doc).unwrap();
    let id = doc.tiers[0].id;
    let meet = doc
        .tiers
        .iter()
        .flat_map(|tier| &tier.meets)
        .next()
        .unwrap()
        .clone();
    let target = doc.resolve_meet(&meet).unwrap();
    let instructions = doc.instruction_warnings();
    doc.set_tier_hidden(id, true).unwrap();
    assert_eq!(doc.solid, committed);
    assert_eq!(doc.resolve_meet(&meet).unwrap(), target);
    assert_eq!(doc.instruction_warnings(), instructions);
    assert!(doc.display_solid().volume() > committed.volume());
    assert!(doc.display_solid().faces.iter().all(|f| f.tier != Some(0)));
    doc.display_solid().validate_closed().unwrap();
    let cut = CutSpec {
        angle: 0.,
        side: Side::Crown,
        offset: 0.2,
        ..Default::default()
    };
    let preview = doc.preview(cut).unwrap();
    assert!(preview.display_solid().volume() > preview.solid.volume());
    assert!(
        preview
            .display_solid()
            .faces
            .iter()
            .any(|f| f.tier == Some(doc.tiers.len()))
    );
    let bytes = persistence::encode(&doc).unwrap();
    let value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(value["version"], 5);
    let reopened = persistence::decode(&bytes).unwrap();
    assert!(reopened.tiers[0].hidden);
    assert_eq!(reopened.display_solid(), doc.display_solid());
    assert_eq!(reopened.solid, committed);
    assert!(doc.undo());
    assert_eq!(persistence::encode(&doc).unwrap(), before);
    assert_eq!(doc.display_solid(), &committed);
    assert!(doc.redo());
    assert_eq!(doc.display_solid(), reopened.display_solid());
}

#[test]
fn preform_controls_covered_tier_instructions_pdf_and_playback() {
    let mut doc = Document::default();
    for offset in [0.8, 0.5] {
        doc.commit(CutSpec {
            side: Side::Crown,
            angle: 0.,
            offset,
            ..Default::default()
        })
        .unwrap();
    }
    let original = doc.solid.clone();
    let id = doc.tiers[0].id;
    assert_eq!(doc.instruction_tiers().count(), 1);
    assert_eq!(Playback::new(&doc).unwrap().rows.len(), 1);
    let options = Options {
        layout: printing::Layout::Modern,
        ior: 1.766,
        angle_decimals: 2,
        abbreviated_annotations: false,
    };
    assert_eq!(printing::encode(&doc, options).unwrap().report.tiers, 1);
    doc.set_tier_preform(id, true).unwrap();
    let reopened = persistence::decode(&persistence::encode(&doc).unwrap()).unwrap();
    assert_eq!(reopened.solid, original);
    assert_eq!(reopened.instruction_tiers().count(), 2);
    let printed = printing::encode(&reopened, options).unwrap();
    assert_eq!(printed.report.tiers, 2);
    // PDF text strings use hexadecimal encodings.
    assert!(String::from_utf8_lossy(&printed.bytes).contains("507265666F726D"));
    let mut playback = Playback::new(&reopened).unwrap();
    assert_eq!(playback.rows[0].id, id);
    playback.act(Action::End).unwrap();
    assert!((playback.snapshot().unwrap().solid.volume() - original.volume()).abs() < 1e-10);
    assert!(doc.undo());
    assert_eq!(doc.instruction_tiers().count(), 1);
    assert_eq!(doc.tiers.len(), 2);
}

#[test]
fn covered_parent_stays_in_instructions_for_an_explicit_dependency() {
    let mut doc = Document::default();
    doc.commit(CutSpec {
        side: Side::Crown,
        angle: 0.,
        offset: 0.8,
        ..Default::default()
    })
    .unwrap();
    let parent = doc.tiers[0].id;
    let vertex = doc
        .vertex_refs(parent)
        .into_iter()
        .find(|(p, _)| p.z > 0.79 && p.y > 0.9)
        .unwrap()
        .1;
    doc.commit_meets(
        CutSpec {
            side: Side::Pavilion,
            symmetry: 1,
            ..Default::default()
        },
        vec![Meet {
            stage: parent,
            target: MeetTarget::Vertex(vertex),
        }],
        false,
    )
    .unwrap();
    doc.commit(CutSpec {
        side: Side::Crown,
        angle: 0.,
        offset: 0.5,
        ..Default::default()
    })
    .unwrap();
    assert!(doc.solid.faces.iter().all(|face| face.tier != Some(0)));
    assert!(doc.instruction_tiers().any(|(_, tier)| tier.id == parent));
    assert!(doc.instruction_warnings().is_empty());
}
