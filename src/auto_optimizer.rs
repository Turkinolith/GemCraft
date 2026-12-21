//! Bounded suggestions using the Manual Optimizer's exact geometry constraints.
//! Scores describe a specified test rig, never a universal gemstone grade.
use crate::{
    dispersion,
    geometry::Vec3,
    optical_gpu::OpticalCamera,
    optimizer::{self, GridConfig, Ratios},
    parametric::Document,
    tilt::{self, DiagnosticMode, TiltAxis, TiltConfig},
    tilt_gpu::{AnalysisSample, AnalysisScene, Analyzer},
};
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Objective {
    FaceUp,
    Overall,
    Sparkle,
    Fire,
    Yield,
}
impl Objective {
    pub const ALL: [Self; 5] = [
        Self::FaceUp,
        Self::Overall,
        Self::Sparkle,
        Self::Fire,
        Self::Yield,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::FaceUp => "Straight-on light return",
            Self::Overall => "Overall light return",
            Self::Sparkle => "Sparkle (motion contrast)",
            Self::Fire => "Fire (spectral separation)",
            Self::Yield => "Stone yield",
        }
    }
    pub fn description(self) -> &'static str {
        match self {
            Self::FaceUp => {
                "Top-down uniform-light return under a unit-white observer-facing hemisphere."
            }
            Self::Overall => {
                "Mean uniform-light return over a 30° viewing cone: 16 equal-solid-angle samples across eight azimuths."
            }
            Self::Sparkle => {
                "Mean change in linear brightness over ±4° X/Y rocking, under four fixed white spot lights. A motion-contrast proxy, not a scintillation grade."
            }
            Self::Fire => {
                "Mean per-pixel separation of violet, green and red light return over five viewing poses under four fixed white lights. A dispersion proxy."
            }
            Self::Yield => {
                "Maximize volume within the original rough, with face-up uniform-light return at least as high as the current design."
            }
        }
    }
}
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Metrics {
    pub face_up: f64,
    pub overall: Option<f64>,
    pub sparkle: Option<f64>,
    pub fire: Option<f64>,
    pub retained: f64,
    pub unresolved: f64,
}
impl Metrics {
    pub fn score(self, objective: Objective) -> f64 {
        match objective {
            Objective::FaceUp => self.face_up,
            Objective::Overall => self.overall.unwrap_or(f64::NAN),
            Objective::Sparkle => self.sparkle.unwrap_or(f64::NAN),
            Objective::Fire => self.fire.unwrap_or(f64::NAN),
            Objective::Yield => self.retained,
        }
    }
    fn valid(self, objective: Objective) -> bool {
        [
            self.face_up,
            self.retained,
            self.unresolved,
            self.score(objective),
        ]
        .iter()
        .all(|x| x.is_finite() && (0.0..=1.000001).contains(x))
            && self.unresolved <= 0.005
    }
}
pub struct Proposal {
    pub objective: Objective,
    pub baseline: Metrics,
    pub metrics: Metrics,
    pub ratios: Ratios,
    pub document: Option<Document>,
    pub evaluated: usize,
    pub rejected: usize,
    pub first_rejection: Option<String>,
}
const IDENTITY: Ratios = Ratios {
    pavilion: 1.,
    crown: 1.,
};

pub fn eligible(objective: Objective, base: Metrics, next: Metrics) -> bool {
    next.valid(objective) && (objective != Objective::Yield || next.face_up >= base.face_up)
}

/// At most 50 evaluations, including source and five full-resolution finalists.
/// The source is always the fallback, even when outside the requested search range.
pub fn search(
    source: &Document,
    mut grid: GridConfig,
    objective: Objective,
    mut evaluate: impl FnMut(&Document, u32) -> Result<Metrics, String>,
    cancelled: impl Fn() -> bool,
    mut progress: impl FnMut(usize, &str),
) -> Result<Proposal, String> {
    grid.validate()?;
    optimizer::girdle_band(source)?;
    let check = || {
        if cancelled() {
            Err("Search cancelled. No design changes were applied.".to_owned())
        } else {
            Ok(())
        }
    };
    check()?;
    let base = evaluate(source, 64)?;
    if !base.valid(objective) {
        return Err("Baseline analysis is unresolved or invalid. Increase tracing accuracy before optimizing.".into());
    }
    let mut attempts = 1;
    let mut rejected = 0;
    let mut first_rejection = None;
    let mut seen = vec![IDENTITY];
    let mut ranked = vec![(IDENTITY, base)];
    grid.divisions = 5;
    let bounds = grid;
    for pass in 0..3 {
        let n = (grid.divisions * grid.divisions) as usize;
        for i in 0..n {
            check()?;
            let ratios = grid.ratios(i);
            if seen.iter().any(|r| {
                (r.pavilion - ratios.pavilion).abs() < 1e-9 && (r.crown - ratios.crown).abs() < 1e-9
            }) {
                continue;
            }
            seen.push(ratios);
            attempts += 1;
            progress(attempts, "Searching at 64 × 64");
            let result = optimizer::candidate(source, ratios).and_then(|doc| evaluate(&doc, 64));
            match result {
                Ok(m) if eligible(objective, base, m) => ranked.push((ratios, m)),
                other => {
                    rejected += 1;
                    if first_rejection.is_none() {
                        first_rejection = Some(match other {
                            Err(e) => e,
                            _ => {
                                "Candidate fails the light-return floor or tracing accuracy check."
                                    .into()
                            }
                        });
                    }
                }
            }
        }
        ranked.sort_by(|a, b| b.1.score(objective).total_cmp(&a.1.score(objective)));
        // Refine around the best in-range candidate; the identity fallback may be outside.
        let center = ranked
            .iter()
            .find(|(r, _)| {
                r.pavilion >= bounds.pavilion[0]
                    && r.pavilion <= bounds.pavilion[1]
                    && r.crown >= bounds.crown[0]
                    && r.crown <= bounds.crown[1]
            })
            .map(|v| v.0)
            .unwrap_or(bounds.ratios(12));
        let half_p = (grid.pavilion[1] - grid.pavilion[0]) / 4.;
        let half_c = (grid.crown[1] - grid.crown[0]) / 4.;
        grid = GridConfig {
            pavilion: [
                (center.pavilion - half_p).max(bounds.pavilion[0]),
                (center.pavilion + half_p).min(bounds.pavilion[1]),
            ],
            crown: [
                (center.crown - half_c).max(bounds.crown[0]),
                (center.crown + half_c).min(bounds.crown[1]),
            ],
            divisions: 3,
        };
        if pass == 2 {
            break;
        }
    }
    check()?;
    progress(attempts, "Verifying source and finalists at 128 × 128");
    let baseline = evaluate(source, 128)?;
    attempts += 1;
    if !baseline.valid(objective) {
        return Err("Full-resolution source evaluation did not pass the accuracy check.".into());
    }
    let mut best = baseline;
    let mut best_ratios = IDENTITY;
    let mut document = None;
    for (ratios, _) in ranked.into_iter().filter(|(r, _)| *r != IDENTITY).take(5) {
        check()?;
        attempts += 1;
        progress(attempts, "Verifying finalists at 128 × 128");
        let doc = optimizer::candidate(source, ratios)?;
        let m = evaluate(&doc, 128)?;
        if !eligible(objective, baseline, m) {
            rejected += 1;
            first_rejection.get_or_insert_with(|| {
                "Finalist failed the full-resolution return floor or tracing accuracy check.".into()
            });
            continue;
        }
        if m.score(objective) > best.score(objective) + 1e-6 {
            best = m;
            best_ratios = ratios;
            document = Some(doc);
        }
    }
    check()?;
    Ok(Proposal {
        objective,
        baseline,
        metrics: best,
        ratios: best_ratios,
        document,
        evaluated: attempts,
        rejected,
        first_rejection,
    })
}

/// Stable orthographic basis; azimuth describes the viewing direction, not image roll.
pub fn cone_camera(tilt_degrees: f64, azimuth_degrees: f64, extent: f64) -> OpticalCamera {
    let a = tilt_degrees.to_radians();
    let z = azimuth_degrees.to_radians();
    let eye = Vec3::new(a.sin() * z.cos(), a.sin() * z.sin(), a.cos());
    let right = Vec3::new(
        1. - eye.x * eye.x / (1. + eye.z),
        -eye.x * eye.y / (1. + eye.z),
        -eye.x,
    );
    OpticalCamera {
        right,
        up: eye.cross(right),
        eye,
        extent,
        zoom: 1.,
    }
}
/// Adjacent-frame brightness differences only where both frames contain gem pixels.
/// Excluding silhouette/background changes prevents a changing outline from scoring.
pub fn motion_contrast(frames: &[AnalysisSample]) -> Result<f64, String> {
    let mut total = 0.;
    let mut count = 0usize;
    for pair in frames.windows(2) {
        if pair[0].radiance.len() != pair[1].radiance.len() {
            return Err("Motion samples have different sizes.".into());
        }
        for i in 0..pair[0].radiance.len() {
            if pair[0].mask[i] && pair[1].mask[i] {
                total += f64::from((pair[0].radiance[i] - pair[1].radiance[i]).abs());
                count += 1;
            }
        }
    }
    if count == 0 {
        return Err("No common projected gem area in the motion samples.".into());
    }
    Ok(total / count as f64)
}
pub fn measure(
    analyzer: &Analyzer,
    doc: &Document,
    material: [f32; 2],
    objective: Objective,
    resolution: u32,
    cancelled: &impl Fn() -> bool,
) -> Result<Metrics, String> {
    let check = || {
        if cancelled() {
            Err("Search cancelled. No changes applied.".to_owned())
        } else {
            Ok(())
        }
    };
    check()?;
    let [ior, dispersion_bg] = material;
    let mut scene = AnalysisScene {
        doc: doc.working_copy(),
        ior,
        max_bounces: 256,
        config: TiltConfig {
            resolution,
            ..Default::default()
        },
        mode: DiagnosticMode::Iso,
    };
    let face = analyzer.frame(&scene, TiltAxis::X, 0)?;
    let mut m = Metrics {
        face_up: face.whole.values[0],
        overall: None,
        sparkle: None,
        fire: None,
        retained: doc.solid.volume() / doc.rough_volume(),
        unresolved: face.whole.unresolved,
    };
    if objective == Objective::Overall {
        let mut sum = 0.;
        for ring in 0..2 {
            for j in 0..8 {
                check()?;
                let cosine = 1. - (1. - 30f64.to_radians().cos()) * (ring as f64 + 0.5) / 2.;
                let camera = cone_camera(
                    cosine.acos().to_degrees(),
                    j as f64 * 45.,
                    doc.view_extent(),
                );
                let s = analyzer.sample(&scene, camera, false, TiltAxis::X, 0)?;
                sum += s.frame.whole.values[0];
                m.unresolved = m.unresolved.max(s.frame.whole.unresolved);
            }
        }
        m.overall = Some(sum / 16.);
    }
    if objective == Objective::Sparkle {
        let mut score = 0.;
        for axis in [TiltAxis::X, TiltAxis::Y] {
            let mut frames = vec![];
            for angle in [-4, -2, 0, 2, 4] {
                check()?;
                let s = analyzer.sample(
                    &scene,
                    tilt::camera(axis, angle, doc.view_extent()),
                    true,
                    axis,
                    angle,
                )?;
                m.unresolved = m.unresolved.max(s.frame.whole.unresolved);
                frames.push(s);
            }
            score += motion_contrast(&frames)?;
        }
        m.sparkle = Some(score / 2.);
    }
    if objective == Objective::Fire {
        let indices = fire_indices(ior, dispersion_bg)?;
        let mut sum = 0.0;
        if dispersion_bg > 0.0 {
            for (axis, angle) in [
                (TiltAxis::X, 0),
                (TiltAxis::X, -6),
                (TiltAxis::X, 6),
                (TiltAxis::Y, -6),
                (TiltAxis::Y, 6),
            ] {
                let camera = tilt::camera(axis, angle, doc.view_extent());
                let mut channels = Vec::with_capacity(indices.len());
                for index in indices {
                    check()?;
                    scene.ior = index;
                    let sample = analyzer.sample(&scene, camera, true, axis, angle)?;
                    m.unresolved = m.unresolved.max(sample.frame.whole.unresolved);
                    channels.push(sample);
                }
                let pixels = channels[0].mask.iter().filter(|&&covered| covered).count();
                let difference: f64 = channels[0]
                    .mask
                    .iter()
                    .copied()
                    .enumerate()
                    .filter(|(_, covered)| *covered)
                    .map(|(pixel, _)| {
                        let [a, b, c] = [
                            channels[0].radiance[pixel],
                            channels[1].radiance[pixel],
                            channels[2].radiance[pixel],
                        ];
                        f64::from(a.max(b).max(c) - a.min(b).min(c))
                    })
                    .sum();
                sum += difference / pixels as f64;
            }
        }
        m.fire = Some(sum / 5.0);
    }
    Ok(m)
}

pub fn fire_indices(ior: f32, bg: f32) -> Result<[f32; 3], String> {
    dispersion::validate(ior, bg, 12)?;
    let indices = [dispersion::G_NM, 546.1, dispersion::B_NM]
        .map(|nm| dispersion::index(f64::from(ior), f64::from(bg), nm) as f32);
    if indices.iter().all(|n| (1.0..=3.0).contains(n)) {
        Ok(indices)
    } else {
        Err(
            "Fire scoring requires the three sampled refractive indices to be between 1 and 3."
                .into(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn metrics(face: f64, yield_: f64) -> Metrics {
        Metrics {
            face_up: face,
            overall: Some(face),
            sparkle: Some(face),
            fire: Some(face),
            retained: yield_,
            unresolved: 0.,
        }
    }
    #[test]
    fn yield_floor_is_strict_and_bad_scores_are_not_candidates() {
        let b = metrics(0.8, 0.2);
        assert!(!eligible(Objective::Yield, b, metrics(0.799999, 0.4)));
        assert!(eligible(Objective::Yield, b, metrics(0.8, 0.4)));
        assert!(!eligible(Objective::FaceUp, b, metrics(f64::NAN, 0.4)));
        assert!(!eligible(
            Objective::FaceUp,
            b,
            Metrics {
                unresolved: 0.006,
                ..b
            }
        ));
    }
    #[test]
    fn bounded_search_validates_finalists_and_never_edits_source() {
        let doc = optimizer::demo();
        let key = optimizer::source_key(&doc);
        let base = doc.solid.volume();
        let mut calls = 0;
        let r = search(
            &doc,
            GridConfig::default(),
            Objective::Yield,
            |d, _| {
                calls += 1;
                Ok(metrics(0.8, d.solid.volume() / doc.rough_volume()))
            },
            || false,
            |_, _| {},
        )
        .unwrap();
        assert!(r.document.as_ref().unwrap().solid.volume() > base);
        assert!(calls <= 50);
        assert_eq!(calls, r.evaluated);
        assert_eq!(optimizer::source_key(&doc), key);
        // Low resolution suggests an improvement; verification refuses a return loss.
        let r = search(
            &doc,
            GridConfig::default(),
            Objective::Yield,
            |d, res| {
                Ok(metrics(
                    if res == 128 && d.solid.volume() > base + 1e-8 {
                        0.799
                    } else {
                        0.8
                    },
                    d.solid.volume() / doc.rough_volume(),
                ))
            },
            || false,
            |_, _| {},
        )
        .unwrap();
        assert!(r.document.is_none());
        assert_eq!(r.ratios, IDENTITY);
    }
    #[test]
    fn cancellation_and_unsupported_geometry_stop_before_evaluation() {
        let d = optimizer::demo();
        assert!(
            search(
                &d,
                GridConfig::default(),
                Objective::FaceUp,
                |_, _| panic!(),
                || true,
                |_, _| {}
            )
            .err()
            .unwrap()
            .contains("cancelled")
        );
        assert!(
            search(
                &Document::default(),
                GridConfig::default(),
                Objective::FaceUp,
                |_, _| panic!(),
                || false,
                |_, _| {}
            )
            .is_err()
        );
        let stopped = std::cell::Cell::new(false);
        assert!(
            search(
                &d,
                GridConfig::default(),
                Objective::FaceUp,
                |_, _| {
                    stopped.set(true);
                    Ok(metrics(0.5, 0.2))
                },
                || stopped.get(),
                |_, _| {}
            )
            .is_err()
        );
    }
    #[test]
    fn motion_score_is_linear_and_excludes_background_and_silhouette() {
        fn frame(v: Vec<f32>, mask: Vec<bool>) -> AnalysisSample {
            AnalysisSample {
                frame: crate::tilt::TiltFrame {
                    axis: TiltAxis::X,
                    angle: 0,
                    whole: Default::default(),
                    table: None,
                    size: 2,
                    image: vec![],
                },
                radiance: v,
                mask,
            }
        }
        let frames = [
            frame(vec![0.2, 0.8, 0.0, 0.0], vec![true, true, true, false]),
            frame(vec![0.8, 0.2, 1.0, 1.0], vec![true, true, false, true]),
        ];
        assert!((motion_contrast(&frames).unwrap() - 0.6).abs() < 1e-6);
        let still = [
            frame(vec![0.2; 4], vec![true; 4]),
            frame(vec![0.2; 4], vec![true; 4]),
        ];
        assert_eq!(motion_contrast(&still).unwrap(), 0.);
    }
    #[test]
    fn cone_samples_are_orthonormal_and_not_just_xy_slices() {
        let c = cone_camera(30., 45., 1.);
        assert!((c.eye.length() - 1.).abs() < 1e-12);
        assert!(c.eye.dot(c.right).abs() < 1e-12);
        assert!((c.up.length() - 1.).abs() < 1e-12);
        assert!(c.eye.x > 0. && c.eye.y > 0.);
    }
}
