use gemcraft::{
    geometry::{Solid, Vec3},
    light_path::{RaySeed, critical_angle, trace},
    optics::OpticalSettings,
};

fn seed(x: f64) -> RaySeed {
    RaySeed {
        origin: Vec3::new(x, 0.0, 4.0),
        direction: Vec3::new(0.0, 0.0, -1.0),
    }
}
#[test]
fn parallel_slab_matches_independent_infinite_energy_series_and_real_faces() {
    let cube = Solid::cube();
    let settings = OpticalSettings::default();
    let path = trace(&cube, seed(0.0), &settings).unwrap();
    let r = ((f64::from(settings.ior) - 1.0) / (f64::from(settings.ior) + 1.0)).powi(2);
    let front: f64 = path
        .interactions
        .iter()
        .filter(|i| i.escape_direction.is_some_and(|d| d.z > 0.0))
        .map(|i| i.escape_weight[0])
        .sum();
    let back: f64 = path
        .interactions
        .iter()
        .filter(|i| i.escape_direction.is_some_and(|d| d.z < 0.0))
        .map(|i| i.escape_weight[0])
        .sum();
    assert!((front - 2.0 * r / (1.0 + r)).abs() < 1e-12);
    assert!((back - (1.0 - r) / (1.0 + r)).abs() < 1e-12);
    for i in &path.interactions {
        assert!(
            (i.position - cube.faces[i.face].vertices[0])
                .dot(i.normal)
                .abs()
                < 1e-12
        );
    }
    assert!(path.absorbed[0] < 1e-12 && path.residual[0] < 1e-30);
}
#[test]
fn colored_absorption_preserves_channel_energy_budget_and_limit_is_explicit() {
    let settings = OpticalSettings {
        stone_color_srgb: [32, 128, 255],
        max_bounces: 8,
        ..Default::default()
    };
    let p = trace(&Solid::cube(), seed(0.0), &settings).unwrap();
    assert!(p.escaped[0] < p.escaped[1] && p.escaped[1] < p.escaped[2]);
    assert!(p.absorbed[0] > p.absorbed[1] && p.absorbed[2] < 1e-12);
    for c in 0..3 {
        assert!((p.escaped[c] + p.absorbed[c] + p.residual[c] - 1.0).abs() < 1e-12);
    }
    assert!(p.limit_reached && p.interactions.len() == 8);
}
#[test]
fn snell_internal_total_reflection_and_critical_angle_are_consistent() {
    let s = OpticalSettings {
        ior: 2.42,
        ..Default::default()
    };
    assert!((critical_angle(1.5) - 41.8103148958).abs() < 1e-9);
    let mut found = false;
    for x in [-0.9, -0.4, 0.0, 0.4, 0.9] {
        let p = trace(
            &Solid::cube(),
            RaySeed {
                origin: Vec3::new(x, 0.0, 4.0),
                direction: Vec3::new(if x > 0.0 { -0.2 } else { 0.2 }, 0.0, -1.0),
            },
            &s,
        )
        .unwrap();
        for i in p.interactions.iter().filter(|i| i.inside) {
            if i.tir {
                found = true;
                assert!(i.incidence_degrees >= critical_angle(f64::from(s.ior)));
                assert!(i.escape_direction.is_none());
                assert_eq!(i.escape_weight, [0.0; 3]);
            } else if let Some(d) = i.escape_direction {
                assert!(
                    (i.incidence_degrees.to_radians().sin() * f64::from(s.ior)
                        - d.dot(i.normal).clamp(-1.0, 1.0).acos().sin())
                    .abs()
                        < 1e-10
                );
            }
        }
    }
    assert!(found);
}
#[test]
fn missed_inside_nonfinite_and_invalid_settings_are_rejected() {
    let c = Solid::cube();
    let s = OpticalSettings::default();
    assert!(trace(&c, seed(2.0), &s).unwrap_err().contains("misses"));
    assert!(
        trace(
            &c,
            RaySeed {
                origin: Vec3::default(),
                ..seed(0.0)
            },
            &s
        )
        .is_err()
    );
    assert!(
        trace(
            &c,
            RaySeed {
                direction: Vec3::new(f64::NAN, 0.0, 0.0),
                ..seed(0.0)
            },
            &s
        )
        .is_err()
    );
    assert!(trace(&c, seed(0.0), &OpticalSettings { ior: 0.9, ..s }).is_err());
}
