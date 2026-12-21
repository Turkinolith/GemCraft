//! Display-only cut locations, derived from the same planes as the cutting engine.
use crate::geometry::{CutSpec, EPS, Solid, Vec3};
use serde::Serialize;

#[derive(Clone, Copy, Debug, Serialize)]
pub struct CutGuide {
    pub index: Option<u32>,
    pub normal: Vec3,
    pub target: Vec3,
    pub on_pending_facet: bool,
}

/// Finite display patch of the selected lap plane. Only the active tooth is
/// shown: symmetry partners are separate placements of the same physical lap.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct CuttingPlane {
    pub normal: Vec3,
    pub offset: f64,
    pub center: Vec3,
    pub corners: [Vec3; 4],
    pub index: Option<u32>,
}

pub fn cutting_plane(spec: CutSpec, extent: f64) -> Result<CuttingPlane, String> {
    if !spec.offset.is_finite() || !extent.is_finite() || extent <= 0.0 {
        return Err("Invalid cutting-plane depth or display extent.".into());
    }
    let mut orientation = spec;
    orientation.offset = 0.0;
    orientation.symmetry = 1;
    let normal = orientation.planes(0)?[0].normal;
    let phi = if spec.angle == 0.0 {
        0.0
    } else {
        std::f64::consts::TAU * (spec.index % spec.gear) as f64 / spec.gear as f64
    };
    let u = Vec3::new(phi.cos(), -phi.sin(), 0.0) * (extent * 1.65);
    let v = normal.cross(u).normalized() * (extent * 1.45);
    let center = normal * spec.offset;
    Ok(CuttingPlane {
        normal,
        offset: spec.offset,
        center,
        corners: [
            center - u - v,
            center + u - v,
            center + u + v,
            center - u + v,
        ],
        index: if spec.angle == 0.0 {
            None
        } else {
            Some(spec.index % spec.gear)
        },
    })
}

pub fn cut_guides(
    solid: &Solid,
    spec: CutSpec,
    pending_tier: usize,
) -> Result<Vec<CutGuide>, String> {
    if !spec.offset.is_finite() {
        return Err("Invalid depth".into());
    }
    let mut orientation = spec;
    orientation.offset = 0.0;
    let vertices = solid.vertices();
    let indices = orientation.indices()?;
    Ok(orientation
        .planes(pending_tier)?
        .iter()
        .enumerate()
        .map(|(i, plane)| {
            let facet = solid
                .faces
                .iter()
                .find(|face| face.tier == Some(pending_tier) && face.normal.near(plane.normal));
            let points = if let Some(face) = facet {
                face.vertices.clone()
            } else {
                let support = vertices
                    .iter()
                    .map(|v| v.dot(plane.normal))
                    .fold(f64::NEG_INFINITY, f64::max);
                vertices
                    .iter()
                    .copied()
                    .filter(|v| support - v.dot(plane.normal) < EPS * 8.0)
                    .collect()
            };
            let target = points.iter().copied().fold(Vec3::default(), |a, b| a + b)
                / points.len().max(1) as f64;
            CutGuide {
                index: indices.get(i).copied(),
                normal: plane.normal,
                target,
                on_pending_facet: facet.is_some(),
            }
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{geometry::Side, parametric::Document};
    #[test]
    fn lap_patch_lies_on_the_actual_pending_plane_for_both_sides() {
        let d = Document::default();
        for side in [Side::Crown, Side::Pavilion] {
            let spec = CutSpec {
                side,
                index: 12,
                angle: 43.0,
                offset: 0.8,
                ..Default::default()
            };
            let lap = cutting_plane(spec, 1.0).unwrap();
            let preview = d.preview(spec).unwrap();
            let facet = preview
                .solid
                .faces
                .iter()
                .find(|f| f.tier == Some(0) && f.normal.near(lap.normal))
                .unwrap();
            for v in lap
                .corners
                .into_iter()
                .chain(facet.vertices.iter().copied())
            {
                assert!((lap.normal.dot(v) - spec.offset).abs() < 1e-12);
            }
            assert_eq!(lap.index, Some(12));
        }
        assert!(d.tiers.is_empty());
    }
    #[test]
    fn lap_depth_is_not_clamped_to_contact_or_the_old_dimensionless_limit() {
        let a = CutSpec {
            angle: 90.0,
            index: 24,
            offset: 20.0,
            ..Default::default()
        };
        let first = cutting_plane(a, 100.0).unwrap();
        let second = cutting_plane(CutSpec { offset: 25.0, ..a }, 100.0).unwrap();
        assert!(first.center.near(Vec3::new(20.0, 0.0, 0.0)));
        for (a, b) in first.corners.into_iter().zip(second.corners) {
            assert!((b - a).near(Vec3::new(5.0, 0.0, 0.0)));
        }
        assert_eq!(first.normal, second.normal);
    }
    #[test]
    fn one_lap_uses_only_the_selected_tooth_and_table_has_no_azimuth() {
        let spec = CutSpec {
            index: 24,
            angle: 90.0,
            symmetry: 4,
            ..Default::default()
        };
        let lap = cutting_plane(spec, 1.0).unwrap();
        assert!(lap.normal.near(Vec3::new(1.0, 0.0, 0.0)));
        let table = cutting_plane(
            CutSpec {
                angle: 0.0,
                side: Side::Crown,
                ..spec
            },
            1.0,
        )
        .unwrap();
        let other = cutting_plane(
            CutSpec {
                angle: 0.0,
                side: Side::Crown,
                index: 13,
                ..spec
            },
            1.0,
        )
        .unwrap();
        assert!(table.index.is_none());
        assert_eq!(table.corners, other.corners);
        assert!(table.normal.near(Vec3::new(0.0, 0.0, 1.0)));
    }
    #[test]
    fn invalid_lap_parameters_never_produce_nonfinite_geometry() {
        assert!(
            cutting_plane(
                CutSpec {
                    offset: f64::NAN,
                    ..Default::default()
                },
                1.0
            )
            .is_err()
        );
        assert!(cutting_plane(CutSpec::default(), 0.0).is_err());
        assert!(
            cutting_plane(
                CutSpec {
                    gear: 0,
                    ..Default::default()
                },
                1.0
            )
            .is_err()
        );
        assert!(
            cutting_plane(
                CutSpec {
                    angle: f64::INFINITY,
                    ..Default::default()
                },
                1.0
            )
            .is_err()
        );
    }
    #[test]
    fn parked_cardinal_guides_point_to_the_first_surface_on_each_side() {
        let spec = CutSpec {
            angle: 90.0,
            ..Default::default()
        };
        let solid = Solid::cube();
        let guides = cut_guides(&solid, spec, 0).unwrap();
        for (guide, expected) in guides.iter().zip([
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.0, -1.0, 0.0),
            Vec3::new(-1.0, 0.0, 0.0),
        ]) {
            assert!(guide.target.near(expected));
            assert!(!guide.on_pending_facet);
        }
        assert_eq!(solid, Solid::cube());
    }
    #[test]
    fn guides_land_on_actual_preview_facets_without_mutating_document() {
        let doc = Document::default();
        for side in [Side::Crown, Side::Pavilion] {
            let spec = CutSpec {
                side,
                offset: 1.0,
                ..Default::default()
            };
            let preview = doc.preview(spec).unwrap();
            let guides = cut_guides(&preview.solid, spec, 0).unwrap();
            for guide in guides {
                assert!(guide.on_pending_facet);
                assert!((guide.normal.dot(guide.target) - spec.offset).abs() < 1e-12);
                assert_eq!(
                    guide.target.z.signum(),
                    if side == Side::Crown { 1.0 } else { -1.0 }
                );
            }
        }
        assert!(doc.tiers.is_empty());
        assert_eq!(doc.solid, Solid::cube());
    }
    #[test]
    fn table_guide_has_no_misleading_index() {
        let guides = cut_guides(
            &Solid::cube(),
            CutSpec {
                angle: 0.0,
                side: Side::Crown,
                ..Default::default()
            },
            0,
        )
        .unwrap();
        assert_eq!(guides.len(), 1);
        assert!(guides[0].index.is_none());
        assert!(guides[0].target.near(Vec3::new(0.0, 0.0, 1.0)));
    }
    #[test]
    fn gear_remapping_guides_snap_to_the_new_physical_tooth() {
        let mut spec = CutSpec {
            index: 12,
            symmetry: 4,
            ..Default::default()
        };
        let a = cut_guides(&Solid::cube(), spec, 0).unwrap();
        spec.remap_gear(77).unwrap();
        let b = cut_guides(&Solid::cube(), spec, 0).unwrap();
        assert_eq!(a.len(), 4);
        assert_eq!(b.len(), 1);
        assert_eq!(spec.symmetry, 1);
        assert_eq!(b[0].index, Some(10));
        let azimuth = b[0].normal.x.atan2(b[0].normal.y).to_degrees();
        assert!((azimuth - 360.0 * 10.0 / 77.0).abs() < 1e-10);
    }
}
