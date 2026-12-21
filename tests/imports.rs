use gemcraft::{
    geometry::{Solid, Vec3},
    imports::{self, gear_status, suggested_gears},
    interchange,
    operations::{self, Transform},
    parametric::Document,
    persistence,
};
use std::path::Path;
fn load(name: &str) -> Document {
    imports::load(Path::new(name)).unwrap().document
}
#[test]
fn positive_source_tier_frosting_maps_to_finish_without_moving_the_planes() {
    let polished = include_str!("fixtures/interchange/manual_square.gcs");
    let frosted = polished.replacen("frosting=\"0\"", "frosting=\"0.4\"", 1);
    let load = |source: &str| {
        imports::from_bytes("gcs", "sample.gcs", source.as_bytes())
            .unwrap()
            .document
    };
    let polished = load(polished);
    let frosted = load(&frosted);
    assert_eq!(frosted.solid.vertices(), polished.solid.vertices());
    assert_eq!(frosted.solid.volume(), polished.solid.volume());
    assert!(frosted.tiers[0].facets.iter().all(|facet| facet.frosted));
    assert!(frosted.tiers[1].facets.iter().all(|facet| !facet.frosted));
    assert!(
        frosted
            .imported
            .as_ref()
            .unwrap()
            .original_hex
            .contains("66726f7374696e673d22302e3422")
    );
}
fn source_cube(degrees: f64, gear: u32) -> Vec<u8> {
    let (s, c) = degrees.to_radians().sin_cos();
    let rotate = |v: Vec3| Vec3::new(c * v.x - s * v.y, s * v.x + c * v.y, v.z);
    let mut text = format!("<GemCutStudio version=\"1000\"><index gear=\"{gear}\"/>");
    for (i, face) in Solid::cube().faces.iter().enumerate() {
        let n = rotate(face.normal);
        text += &format!(
            "<tier name=\"F{i}\" angle=\"45\" depth=\"99\"><facet nx=\"{}\" ny=\"{}\" nz=\"{}\" index_angle=\"0\">",
            n.x, n.y, n.z
        );
        for p in &face.vertices {
            let p = rotate(*p);
            text += &format!("<vertex x=\"{}\" y=\"{}\" z=\"{}\"/>", p.x, p.y, p.z);
        }
        text += "</facet></tier>";
    }
    text += "</GemCutStudio>";
    text.into_bytes()
}
#[test]
fn gcs_import_preserves_normals_vertices_metadata_and_original_bytes_without_guessed_links() {
    let bytes = std::fs::read("tests/fixtures/interchange/manual_square.gcs").unwrap();
    let source = interchange::parse("gcs", &bytes).unwrap();
    let c = imports::from_bytes("gcs", "manual_example.gcs", &bytes).unwrap();
    let d = c.document;
    assert!(d.is_valid());
    assert!(d.has_source_geometry());
    assert_eq!(d.tiers.len(), 4);
    assert!(d.tiers.iter().all(|t| t.meets.is_empty()));
    let record = d.imported.as_ref().unwrap();
    assert_eq!(
        record.original_hex,
        bytes.iter().map(|b| format!("{b:02x}")).collect::<String>()
    );
    assert_eq!(d.title, "Manual Square");
    assert_eq!(d.metadata.author, "GemCraft");
    assert_eq!(d.metadata.headers[1], "GemCraft test fixture");
    assert_eq!(d.metadata.size_range_mm, Some([5., 15.]));
    assert!((c.source_width - 2.).abs() < 1e-12);
    assert!((record.millimeters_per_source_unit - 5.).abs() < 1e-12);
    let actual = d.solid.vertices();
    for p in source
        .tiers
        .iter()
        .flat_map(|t| &t.facets)
        .flat_map(|f| &f.vertices)
    {
        assert!(actual.iter().any(|q| (*q - *p).length() < 1e-7));
    }
    assert!((d.tiers[0].spec.offset - source.tiers[0].facets[0].offset).abs() < 1e-12);
    assert!(gear_status(&d, 96).unwrap().compatible());
    let reopened = persistence::decode(&persistence::encode(&d).unwrap()).unwrap();
    assert_eq!(d.authoring(), reopened.authoring());
    assert!(!reopened.can_undo());
}
#[test]
fn gcs_hidden_tier_is_preserved_as_a_view_setting() {
    let source = std::fs::read_to_string("tests/fixtures/interchange/manual_square.gcs").unwrap();
    let original = imports::from_bytes("gcs", "example.gcs", source.as_bytes())
        .unwrap()
        .document;
    let hidden = source.replacen("visible=\"true\"", "visible=\"false\"", 1);
    let imported = imports::from_bytes("gcs", "hidden.gcs", hidden.as_bytes())
        .unwrap()
        .document;
    assert!(imported.tiers[0].hidden);
    assert!(imported.tiers.iter().skip(1).all(|tier| !tier.hidden));
    assert_eq!(original.solid, imported.solid);
    assert!(imported.display_solid().volume() > imported.solid.volume());
    assert!(
        imported
            .display_solid()
            .faces
            .iter()
            .all(|face| face.tier != Some(0))
    );
}

#[test]
fn real_asc_and_binary_gem_pairs_reconstruct_matching_solids() {
    for name in ["SRB", "CubeIllusionTri"] {
        let a = load(&format!("tests/fixtures/interchange/{name}.asc"));
        let b = load(&format!("tests/fixtures/interchange/{name}.gem"));
        assert!(
            a.is_valid(),
            "ASC {name}: {:?}",
            a.tiers
                .iter()
                .filter_map(|t| t.error.as_ref())
                .collect::<Vec<_>>()
        );
        assert!(
            b.is_valid(),
            "GEM {name}: {:?}",
            b.tiers
                .iter()
                .filter_map(|t| t.error.as_ref())
                .collect::<Vec<_>>()
        );
        a.solid.validate_closed().unwrap();
        b.solid.validate_closed().unwrap();
        assert!((a.solid.volume() - b.solid.volume()).abs() < 1e-5);
        let points = b.solid.vertices();
        for p in a.solid.vertices() {
            assert!(
                points.iter().any(|q| (*q - p).length() < 1e-5),
                "missing {name} point {p:?}"
            );
        }
    }
}
#[test]
fn off_tooth_import_stays_unchanged_and_suggestions_check_every_source_direction() {
    let bytes = source_cube(4.5, 96);
    let mut d = imports::from_bytes("gcs", "off-gear.gcs", &bytes)
        .unwrap()
        .document;
    let original = persistence::encode(&d).unwrap();
    assert_eq!(gear_status(&d, 96).unwrap().off_tooth, 4);
    assert!(gear_status(&d, 80).unwrap().compatible());
    let gears = suggested_gears(&d);
    assert!(gears.contains(&80));
    for gear in gears {
        assert!(gear_status(&d, gear).unwrap().compatible());
    }
    assert!(imports::convert(&d, 96, false).is_err());
    assert_eq!(persistence::encode(&d).unwrap(), original);
    let c = imports::convert(&d, 80, false).unwrap();
    assert!(c.document.is_valid());
    assert!(!c.document.has_source_geometry());
    assert_eq!(c.document.gear, 80);
    assert!((c.document.solid.volume() - d.solid.volume()).abs() < 1e-10);
    for p in d.solid.vertices() {
        assert!(
            c.document
                .solid
                .vertices()
                .iter()
                .any(|q| (*q - p).length() < 1e-8)
        );
    }
    assert!(c.document.tiers.iter().all(|t| t.meets.is_empty()));
    d.apply_candidate(c.document);
    d.undo();
    assert_eq!(persistence::encode(&d).unwrap(), original);
}
#[test]
fn no_compatible_gear_keeps_original_until_explicit_nearest_tooth_conversion() {
    let d = imports::from_bytes("gcs", "unresolved.gcs", &source_cube(2_f64.sqrt(), 96))
        .unwrap()
        .document;
    let before = persistence::encode(&d).unwrap();
    assert!(suggested_gears(&d).is_empty());
    assert!(imports::convert(&d, 96, false).is_err());
    let c = imports::convert(&d, 96, true).unwrap();
    assert!(c.max_error_degrees > 1.);
    assert!(c.changes.iter().all(|s| s.contains("tooth")));
    assert!(!c.document.has_source_geometry());
    assert_eq!(before, persistence::encode(&d).unwrap());
    assert!(c.document.imported.is_some());
}
#[test]
fn unsupported_source_gear_is_retained_in_provenance_and_falls_back_only_for_authoring() {
    let bytes = source_cube(0., 10000);
    let d = imports::from_bytes("gcs", "large-gear.gcs", &bytes)
        .unwrap()
        .document;
    assert_eq!(d.gear, 96);
    assert!(d.has_source_geometry());
    assert!(
        d.imported
            .as_ref()
            .unwrap()
            .notes
            .iter()
            .any(|s| s.contains("10000"))
    );
}
#[test]
fn source_geometry_blocks_integer_edits_but_uniform_scaling_preserves_it() {
    let mut d = load("tests/fixtures/interchange/manual_square.gcs");
    let t = &d.tiers[0];
    let id = t.id;
    let spec = t.spec;
    let fid = t.facets[0].id;
    let teeth = t.facets.iter().map(|f| f.tooth).collect::<Vec<_>>();
    assert!(d.edit_candidate(id, spec, &teeth, vec![], false).is_err());
    assert!(d.split_facet(id, fid).is_err());
    assert!(operations::transform(&d, Transform::RotateTeeth(1)).is_err());
    let c = operations::transform(&d, Transform::Uniform(2.))
        .unwrap()
        .document;
    assert!(c.has_source_geometry());
    assert!(c.is_valid());
    assert!((c.solid.volume() - d.solid.volume() * 8.).abs() < 1e-9);
    assert_eq!(
        c.tiers[0].facets[0].source.unwrap().normal,
        d.tiers[0].facets[0].source.unwrap().normal
    );
}
#[test]
fn malformed_unbounded_sources_and_bad_conversions_never_replace_a_document() {
    assert!(imports::from_bytes("gcs", "empty.gcs", b"<GemCutStudio/>").is_err());
    assert!(
        imports::from_bytes("asc", "open.asc", b"GemCad 5.0\ng 96 0\nI 1.54\n0 1.0 0\n").is_err()
    );
    let d = load("tests/fixtures/interchange/manual_square.gcs");
    assert!(gear_status(&d, 0).is_err());
    assert!(imports::convert(&d, 3601, true).is_err());
    assert!(imports::from_bytes("gcs", "huge.gcs", &vec![0; 2 * 1024 * 1024 + 1]).is_err());
}
#[test]
fn explicit_meets_added_after_import_survive_exact_conversion_and_keep_their_own_gear() {
    use gemcraft::{
        geometry::CutSpec,
        parametric::{EdgePosition, Meet, MeetTarget},
    };
    let mut d = imports::from_bytes("gcs", "off-gear.gcs", &source_cube(4.5, 96))
        .unwrap()
        .document;
    let stage = d.tiers.last().unwrap().id;
    let (_, _, a, b) = d
        .edge_refs(stage)
        .into_iter()
        .find(|(a, b, _, _)| {
            (a.z - b.z).abs() > 0.1 && (a.x - b.x).abs() < 1e-8 && (a.y - b.y).abs() < 1e-8
        })
        .unwrap();
    let meet = Meet {
        stage,
        target: MeetTarget::Edge {
            a,
            b,
            position: EdgePosition::Fraction(0.5),
        },
    };
    d.commit_meets(
        CutSpec {
            angle: 43.,
            ..Default::default()
        },
        vec![meet.clone()],
        false,
    )
    .unwrap();
    let child = d.tiers.last().unwrap().id;
    let c = imports::convert(&d, 80, false).unwrap().document;
    assert!(c.is_valid());
    let t = c.tiers.iter().find(|t| t.id == child).unwrap();
    assert_eq!(t.spec.gear, 96);
    assert_eq!(t.meets, vec![meet.clone()]);
    assert!(c.resolve_meet(&meet).is_ok());
}
#[test]
fn compatible_suggestions_use_only_available_standard_gears_capped_at_360() {
    let d = imports::from_bytes("gcs", "cube.gcs", &source_cube(0., 96))
        .unwrap()
        .document;
    assert_eq!(
        suggested_gears(&d),
        vec![32, 64, 72, 80, 84, 88, 96, 120, 360]
    );
    for bad in [4, 60, 128, 144, 160, 192, 240, 384, 1344, 3600] {
        assert!(gear_status(&d, bad).is_err());
        assert!(imports::convert(&d, bad, false).is_err());
    }
    let unusual = imports::from_bytes("gcs", "unavailable-gear.gcs", &source_cube(4.5, 192))
        .unwrap()
        .document;
    assert!(unusual.has_source_geometry());
    assert_eq!(unusual.gear, 96);
    assert_eq!(suggested_gears(&unusual), vec![80]);
    assert!(
        unusual
            .imported
            .as_ref()
            .unwrap()
            .notes
            .iter()
            .any(|s| s.contains("192"))
    );
}
#[test]
fn new_authoring_and_defaults_reject_nonstandard_or_over_360_gears_without_mutation() {
    use gemcraft::{geometry::CutSpec, workspace_data::Preferences};
    let mut d = Document::default();
    let before = persistence::encode(&d).unwrap();
    for bad in [3, 60, 128, 192, 240, 361, 3600] {
        assert!(d.change_gear(bad).is_err());
        assert!(
            d.commit(CutSpec {
                gear: bad,
                symmetry: 1,
                offset: 0.8,
                ..Default::default()
            })
            .is_err()
        );
        assert!(
            Preferences {
                default_gear: bad,
                ..Default::default()
            }
            .validate()
            .is_err()
        );
    }
    assert_eq!(persistence::encode(&d).unwrap(), before);
    for &gear in gemcraft::gears::STANDARD_GEARS {
        let mut d = Document::default();
        d.change_gear(gear).unwrap();
        d.commit(CutSpec {
            gear,
            symmetry: 1,
            offset: 0.8,
            ..Default::default()
        })
        .unwrap();
        assert!(d.is_valid());
        assert!(
            Preferences {
                default_gear: gear,
                ..Default::default()
            }
            .validate()
            .is_ok()
        );
    }
}
