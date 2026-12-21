//! Read-only playback of fixed authored planes in saved instruction order.
use crate::{
    geometry::{Plane, Solid},
    parametric::Document,
    persistence,
};
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Position {
    Begin,
    Facet { tier: usize, facet: usize },
    Tier { tier: usize },
    End,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Begin,
    PreviousTier,
    PreviousFacet,
    NextFacet,
    NextTier,
    End,
    SelectTier(usize),
}
#[derive(Clone, Debug)]
pub struct Placement {
    pub plane: Plane,
    pub index: String,
    /// Short index for callouts: "index 87", "azimuth 12.50°" or "any index".
    pub index_short: String,
    pub angle: f64,
    pub frosted: bool,
    /// Meetpoints this facet is cut to: points of the stone, before this
    /// cut, that lie on its plane. Each lists the facet numbers there.
    pub meets: Vec<MeetPoint>,
}
/// A point the facet reaches: the center of the stone, or where earlier
/// facets (by 0-based placement number) already meet.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub enum MeetPoint {
    Center,
    Facets(Vec<usize>),
}
/// A vertex closer to a plane than this (model units, 5 mm each) counts as a
/// meetpoint: 5 nm, far below what any machine can cut, yet above the
/// rounding left by imported depths.
const MEET_TOLERANCE: f64 = 1e-6;
#[derive(Clone, Debug)]
pub struct Row {
    pub id: u64,
    pub name: String,
    pub side: crate::geometry::Side,
    pub instructions: String,
    /// Short tier label used in callouts, such as P1, G2 or C3.
    pub code: String,
    pub placements: Vec<Placement>,
    pub start: usize,
}
impl Row {
    /// "G1 · girdle driver" as named, or code and name when the name has no
    /// code, such as "P2 · Pavilion mains".
    pub fn title(&self) -> String {
        if self.name.to_ascii_uppercase().starts_with(&self.code) {
            self.name.clone()
        } else {
            format!("{} · {}", self.code, self.name)
        }
    }
}
pub struct Playback {
    pub rows: Vec<Row>,
    pub warnings: Vec<String>,
    pub position: Position,
    checkpoints: Vec<Solid>,
    pub total: usize,
    pub source: Vec<u8>,
}
pub struct Snapshot {
    pub solid: Solid,
    /// For each face of `solid`, its 1-based facet number, if it is a cut facet.
    pub numbers: Vec<Option<usize>>,
    pub highlight: Option<usize>,
    pub count: usize,
    pub no_material: bool,
}
impl Playback {
    pub fn new(doc: &Document) -> Result<Self, String> {
        if !doc.is_valid() {
            return Err(
                "Repair invalid construction tiers before running Cutting Assistant.".into(),
            );
        }
        let total: usize = doc
            .instruction_tiers()
            .map(|(_, tier)| tier.facets.len())
            .sum();
        if total > 4096 {
            return Err(
                "Cutting Assistant supports up to 4096 authored placements in this build.".into(),
            );
        }
        let mut solid = doc.initial_rough();
        let mut checkpoints = vec![solid.clone()];
        let mut rows = vec![];
        let mut ordinal = 0;
        // Codes named in tiers are reserved, so generated ones never repeat them.
        let mut used: std::collections::HashSet<String> = doc
            .tiers
            .iter()
            .filter_map(|t| tier_code(&t.name))
            .collect();
        for (_, tier) in doc.instruction_tiers() {
            if tier.planes.is_empty() || tier.facets.len() != tier.planes.len() {
                return Err("Tier has no valid authored planes.".into());
            }
            let start = ordinal;
            let mut placements = vec![];
            for (facet, plane) in tier.facets.iter().zip(&tier.planes) {
                let mut plane = *plane;
                plane.tier = ordinal;
                let mut index: String = if plane.normal.x.hypot(plane.normal.y) < 1e-10 {
                    "Any index (table/culet)".into()
                } else if facet.source.is_some() {
                    format!(
                        "Source azimuth {:.2}°",
                        plane
                            .normal
                            .x
                            .atan2(plane.normal.y)
                            .to_degrees()
                            .rem_euclid(360.)
                    )
                } else {
                    let tooth = doc.instruction_tooth(facet.tooth, tier.spec.gear);
                    format!(
                        "{} / {}",
                        if tooth == 0 { tier.spec.gear } else { tooth },
                        tier.spec.gear
                    )
                };
                let angle = plane
                    .normal
                    .x
                    .hypot(plane.normal.y)
                    .atan2(plane.normal.z.abs())
                    .to_degrees();
                let index_short = if plane.normal.x.hypot(plane.normal.y) < 1e-10 {
                    "any index".to_string()
                } else if let Some(rest) = index.strip_prefix("Source azimuth ") {
                    format!("azimuth {rest}")
                } else {
                    format!("index {}", index.split(" / ").next().unwrap_or(""))
                };
                if facet.frosted {
                    index.push_str(" · Frosted");
                }
                let meets = meetpoints(&solid, &plane);
                solid = solid.clipped_with_finish(plane, facet.frosted)?;
                placements.push(Placement {
                    plane,
                    index,
                    index_short,
                    angle,
                    frosted: facet.frosted,
                    meets,
                });
                ordinal += 1;
            }
            solid.validate_closed()?;
            checkpoints.push(solid.clone());
            let code = tier_code(&tier.name).unwrap_or_else(|| {
                let letter = if tier.spec.angle >= 89.99 {
                    'G'
                } else if tier.spec.angle <= 0.01 {
                    'T'
                } else {
                    match tier.spec.side {
                        crate::geometry::Side::Pavilion => 'P',
                        crate::geometry::Side::Crown => 'C',
                    }
                };
                let mut candidates = (1..).map(|n| match (letter, n) {
                    ('T', 1) => "T".to_owned(),
                    _ => format!("{letter}{n}"),
                });
                let code = candidates
                    .find(|c| !used.contains(c))
                    .expect("unbounded codes");
                used.insert(code.clone());
                code
            });
            rows.push(Row {
                id: tier.id,
                name: tier.name.clone(),
                code,
                side: tier.spec.side,
                instructions: if tier.preform {
                    format!("Preform. {}", tier.instructions)
                } else {
                    tier.instructions.clone()
                },
                placements,
                start,
            });
        }
        Ok(Self {
            rows,
            warnings: doc.instruction_warnings(),
            position: Position::Begin,
            checkpoints,
            total,
            source: persistence::encode(doc)?,
        })
    }
    pub fn active_tier(&self) -> Option<usize> {
        match self.position {
            Position::Facet { tier, .. } | Position::Tier { tier } => Some(tier),
            _ => None,
        }
    }
    pub fn count(&self) -> usize {
        match self.position {
            Position::Begin => 0,
            Position::End => self.total,
            Position::Facet { tier, facet } => self.rows[tier].start + facet + 1,
            Position::Tier { tier } => self.rows[tier].start + self.rows[tier].placements.len(),
        }
    }
    pub fn can_back(&self) -> bool {
        self.total > 0 && self.position != Position::Begin
    }
    pub fn can_forward(&self) -> bool {
        self.total > 0 && self.position != Position::End
    }
    pub fn act(&mut self, action: Action) -> Result<(), String> {
        let prior = |tier: usize| {
            if tier == 0 {
                Position::Begin
            } else {
                Position::Facet {
                    tier: tier - 1,
                    facet: self.rows[tier - 1].placements.len() - 1,
                }
            }
        };
        let next = |tier: usize| {
            if tier + 1 == self.rows.len() {
                Position::End
            } else {
                Position::Facet {
                    tier: tier + 1,
                    facet: 0,
                }
            }
        };
        if self.rows.is_empty() {
            self.position = Position::Begin;
            return Ok(());
        }
        self.position = match action {
            Action::Begin => Position::Begin,
            Action::End => Position::End,
            Action::SelectTier(tier) => {
                if tier >= self.rows.len() {
                    return Err("Selected tier is no longer available.".into());
                }
                Position::Tier { tier }
            }
            Action::NextFacet => match self.position {
                Position::Begin => Position::Facet { tier: 0, facet: 0 },
                Position::End => Position::End,
                Position::Tier { tier } => next(tier),
                Position::Facet { tier, facet } => {
                    if facet + 1 < self.rows[tier].placements.len() {
                        Position::Facet {
                            tier,
                            facet: facet + 1,
                        }
                    } else {
                        next(tier)
                    }
                }
            },
            Action::PreviousFacet => match self.position {
                Position::Begin => Position::Begin,
                Position::End => {
                    let tier = self.rows.len() - 1;
                    Position::Facet {
                        tier,
                        facet: self.rows[tier].placements.len() - 1,
                    }
                }
                Position::Facet { tier, facet } => {
                    if facet == 0 {
                        prior(tier)
                    } else {
                        Position::Facet {
                            tier,
                            facet: facet - 1,
                        }
                    }
                }
                Position::Tier { tier } => {
                    let n = self.rows[tier].placements.len();
                    if n == 1 {
                        prior(tier)
                    } else {
                        Position::Facet { tier, facet: n - 2 }
                    }
                }
            },
            Action::PreviousTier => match self.active_tier() {
                Some(0) => Position::Begin,
                Some(tier) => Position::Tier { tier: tier - 1 },
                None => {
                    if self.position == Position::End {
                        Position::Tier {
                            tier: self.rows.len() - 1,
                        }
                    } else {
                        Position::Begin
                    }
                }
            },
            Action::NextTier => match self.position {
                Position::Begin => Position::Tier { tier: 0 },
                Position::End => Position::End,
                Position::Facet { tier, facet } if facet + 1 < self.rows[tier].placements.len() => {
                    Position::Tier { tier }
                }
                Position::Facet { tier, .. } | Position::Tier { tier } => {
                    if tier + 1 == self.rows.len() {
                        Position::End
                    } else {
                        Position::Tier { tier: tier + 1 }
                    }
                }
            },
        };
        Ok(())
    }
    /// The rough before any placement.
    pub fn rough(&self) -> &Solid {
        &self.checkpoints[0]
    }
    /// The placement at 0-based number `n`, with its tier.
    pub fn placement(&self, n: usize) -> Option<(&Row, &Placement)> {
        let row = self
            .rows
            .iter()
            .find(|r| (r.start..r.start + r.placements.len()).contains(&n))?;
        Some((row, &row.placements[n - row.start]))
    }
    /// The cutter's callout for placement `n` (0-based): a heading such as
    /// "Facet 18 (G2, index 87)" and, when it is cut to meetpoints, a line
    /// such as "cut to meetpoint of 4 (P4, index 81) and 17". A facet from
    /// another tier gets its tier and index the first time it is named.
    pub fn callout(&self, n: usize) -> Option<(String, Option<String>)> {
        let (row, placement) = self.placement(n)?;
        let mut head = format!("Facet {} ({}, {})", n + 1, row.code, placement.index_short);
        if placement.frosted {
            head.push_str(" · frosted");
        }
        let join = |names: &[String]| match names.len() {
            0 => String::new(),
            1 => names[0].clone(),
            _ => format!(
                "{} and {}",
                names[..names.len() - 1].join(", "),
                names[names.len() - 1]
            ),
        };
        let mut named = std::collections::HashSet::new();
        // The center point first: it is what a cutter checks on mains.
        let mut meets: Vec<&MeetPoint> = placement.meets.iter().collect();
        meets.sort_by_key(|m| !matches!(m, MeetPoint::Center));
        let shown = meets.len().min(3);
        let mut points: Vec<String> = meets[..shown]
            .iter()
            .map(|m| match m {
                MeetPoint::Center => "the center point".to_string(),
                MeetPoint::Facets(facets) => {
                    let names: Vec<String> = facets
                        .iter()
                        .map(|&f| match self.placement(f) {
                            Some((other, p)) if other.id != row.id && named.insert(f) => {
                                format!("{} ({}, {})", f + 1, other.code, p.index_short)
                            }
                            _ => (f + 1).to_string(),
                        })
                        .collect();
                    if names.len() == 1 {
                        format!("a corner of {}", names[0])
                    } else {
                        format!("meetpoint of {}", join(&names))
                    }
                }
            })
            .collect();
        if meets.len() > shown {
            let more = meets.len() - shown;
            points.push(format!(
                "{more} more meetpoint{}",
                if more == 1 { "" } else { "s" }
            ));
        }
        Some((
            head,
            (!points.is_empty()).then(|| format!("cut to {}", points.join("; "))),
        ))
    }
    /// Show the stone after `count` placements (0 = Begin, total = End).
    pub fn go_to(&mut self, count: usize) {
        self.position = if count == 0 || self.rows.is_empty() {
            Position::Begin
        } else if count >= self.total {
            Position::End
        } else {
            let n = count - 1;
            let tier = self
                .rows
                .iter()
                .position(|r| (r.start..r.start + r.placements.len()).contains(&n))
                .unwrap();
            Position::Facet {
                tier,
                facet: n - self.rows[tier].start,
            }
        };
    }
    pub fn snapshot(&self) -> Result<Snapshot, String> {
        let (mut solid, highlight, no_material) = match self.position {
            Position::Begin => (self.checkpoints[0].clone(), None, false),
            Position::End => (self.checkpoints.last().unwrap().clone(), None, false),
            Position::Tier { tier } => {
                (self.checkpoints[tier + 1].clone(), Some(usize::MAX), false)
            }
            Position::Facet { tier, facet } => {
                let mut solid = self.checkpoints[tier].clone();
                let mut removed = 0.;
                for placement in &self.rows[tier].placements[..=facet] {
                    let before = solid.volume();
                    solid = solid.clipped_with_finish(placement.plane, placement.frosted)?;
                    removed = before - solid.volume();
                }
                (
                    solid,
                    Some(self.rows[tier].start + facet),
                    removed <= crate::geometry::EPS,
                )
            }
        };
        let numbers = solid
            .faces
            .iter()
            .map(|f| f.tier.filter(|t| *t < self.total).map(|t| t + 1))
            .collect();
        if let Position::Tier { tier } = self.position {
            let row = &self.rows[tier];
            for f in &mut solid.faces {
                if f.tier
                    .is_some_and(|id| (row.start..row.start + row.placements.len()).contains(&id))
                {
                    f.tier = Some(usize::MAX);
                }
            }
        }
        // No highlight at Begin/End. Tags here are display-only placement IDs.
        if highlight.is_none() {
            for f in &mut solid.faces {
                f.tier = None;
            }
        }
        Ok(Snapshot {
            solid,
            numbers,
            highlight,
            count: self.count(),
            no_material,
        })
    }
}

/// A leading tier code in a tier's name, such as "G1" in "G1 · girdle driver".
fn tier_code(name: &str) -> Option<String> {
    // "Pavilion 2", "Crown 3" and "Girdle 1" become P2, C3 and G1.
    let mut words = name.split_whitespace();
    if let (Some(word), Some(number)) = (words.next(), words.next()) {
        let letter = match word.to_ascii_lowercase().as_str() {
            "pavilion" => Some('P'),
            "crown" => Some('C'),
            "girdle" => Some('G'),
            _ => None,
        };
        if let Some(letter) = letter
            && (1..=3).contains(&number.len())
            && number.chars().all(|c| c.is_ascii_digit())
        {
            return Some(format!("{letter}{number}"));
        }
    }
    let token = name
        .split(|c: char| !c.is_ascii_alphanumeric())
        .next()
        .unwrap_or("");
    let letters = token.chars().take_while(char::is_ascii_alphabetic).count();
    let digits = &token[letters..];
    ((1..=3).contains(&letters)
        && (1..=3).contains(&digits.len())
        && digits.chars().all(|c| c.is_ascii_digit()))
    .then(|| token.to_ascii_uppercase())
}

/// The points of `solid` that `plane` reaches without cutting past: its
/// vertices on the plane. Each is named by the cut facets that meet there.
fn meetpoints(solid: &Solid, plane: &Plane) -> Vec<MeetPoint> {
    let mut points = vec![];
    for v in solid.vertices() {
        if (plane.normal.dot(v) - plane.offset).abs() > MEET_TOLERANCE {
            continue;
        }
        let point = if v.x.hypot(v.y) < MEET_TOLERANCE {
            MeetPoint::Center
        } else {
            let mut facets: Vec<usize> = solid
                .faces
                .iter()
                .filter(|f| {
                    f.vertices
                        .iter()
                        .any(|w| (*w - v).length() < MEET_TOLERANCE)
                })
                .filter_map(|f| f.tier)
                .collect();
            facets.sort_unstable();
            facets.dedup();
            if facets.is_empty() {
                continue;
            }
            MeetPoint::Facets(facets)
        };
        if !points.contains(&point) {
            points.push(point);
        }
    }
    points
}

/// Move a row before/after a target without changing construction order.
pub fn moved_order(order: &[u64], from: u64, to: u64, after: bool) -> Result<Vec<u64>, String> {
    if !order.contains(&from) || !order.contains(&to) {
        return Err("A dragged tier is no longer in the instruction order.".into());
    }
    if from == to {
        return Ok(order.to_vec());
    }
    let mut next = order.to_vec();
    next.retain(|id| *id != from);
    let at = next.iter().position(|id| *id == to).unwrap() + usize::from(after);
    next.insert(at, from);
    Ok(next)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        geometry::{CutSpec, Side},
        operations::{self, Transform},
        optimizer,
    };
    #[test]
    fn facet_playback_matches_authored_halfspaces_and_does_not_edit_document() {
        let doc = optimizer::demo().working_copy();
        let before = persistence::encode(&doc).unwrap();
        let mut p = Playback::new(&doc).unwrap();
        assert!((p.snapshot().unwrap().solid.volume() - doc.rough_volume()).abs() < 1e-9);
        let mut reference = doc.initial_rough();
        let all: Vec<_> = p
            .rows
            .iter()
            .flat_map(|r| r.placements.iter().map(|p| p.plane))
            .collect();
        for plane in all {
            p.act(Action::NextFacet).unwrap();
            reference = reference.clipped(plane).unwrap();
            let s = p.snapshot().unwrap();
            s.solid.validate_closed().unwrap();
            assert!((s.solid.volume() - reference.volume()).abs() < 1e-9);
            assert!(s.highlight.is_some());
        }
        p.act(Action::NextFacet).unwrap();
        assert_eq!(p.position, Position::End);
        assert!(!p.can_forward() && p.can_back());
        let final_scene = p.snapshot().unwrap();
        assert!(final_scene.highlight.is_none());
        assert!((final_scene.solid.volume() - doc.solid.volume()).abs() < 1e-9);
        let expected = doc.solid.vertices();
        let actual = final_scene.solid.vertices();
        assert!(
            actual
                .iter()
                .all(|v| expected.iter().any(|w| (*v - *w).length() < 1e-8))
        );
        assert!(
            expected
                .iter()
                .all(|v| actual.iter().any(|w| (*v - *w).length() < 1e-8))
        );
        p.act(Action::PreviousFacet).unwrap();
        assert_eq!(p.count(), p.total);
        while p.position != Position::Begin {
            let count = p.count();
            p.act(Action::PreviousFacet).unwrap();
            assert_eq!(p.count() + 1, count);
        }
        assert!(!p.can_back() && p.can_forward());
        assert_eq!(persistence::encode(&doc).unwrap(), before);
        assert!(!doc.can_undo());
    }
    #[test]
    fn tier_boundaries_empty_and_single_horizontal_placements_are_explicit() {
        let mut empty = Playback::new(&Document::default()).unwrap();
        assert!(!empty.can_back() && !empty.can_forward());
        empty.act(Action::End).unwrap();
        assert_eq!(empty.position, Position::Begin);
        let mut d = Document::default();
        d.commit(CutSpec {
            side: Side::Crown,
            angle: 0.,
            offset: 0.8,
            ..Default::default()
        })
        .unwrap();
        let mut p = Playback::new(&d).unwrap();
        assert_eq!(p.total, 1);
        p.act(Action::NextTier).unwrap();
        assert_eq!(p.position, Position::Tier { tier: 0 });
        p.act(Action::PreviousFacet).unwrap();
        assert_eq!(p.position, Position::Begin);
        let mut p = Playback::new(&optimizer::demo()).unwrap();
        p.act(Action::NextFacet).unwrap();
        p.act(Action::PreviousTier).unwrap();
        assert_eq!(p.position, Position::Begin);
        p.act(Action::NextFacet).unwrap();
        p.act(Action::NextTier).unwrap();
        assert_eq!(p.position, Position::Tier { tier: 0 });
        p.act(Action::NextTier).unwrap();
        assert_eq!(p.position, Position::Tier { tier: 1 });
        p.act(Action::PreviousFacet).unwrap();
        assert_eq!(p.position, Position::Facet { tier: 1, facet: 6 });
        assert!(p.act(Action::SelectTier(999)).is_err());
        p.act(Action::End).unwrap();
        p.act(Action::PreviousTier).unwrap();
        assert_eq!(p.position, Position::Tier { tier: 3 });
        let mut redundant = Document::default();
        redundant
            .commit(CutSpec {
                angle: 90.,
                offset: 1.,
                symmetry: 8,
                ..Default::default()
            })
            .unwrap();
        let mut p = Playback::new(&redundant).unwrap();
        p.act(Action::NextFacet).unwrap();
        assert!(p.snapshot().unwrap().no_material);
    }
    #[test]
    fn generated_tier_codes_never_repeat_named_ones() {
        let doc = crate::persistence::decode(include_bytes!(
            "../assets/examples/Round Brilliant Highlite.gemcraft"
        ))
        .unwrap();
        let p = Playback::new(&doc).unwrap();
        let codes: Vec<_> = p.rows.iter().map(|r| r.code.as_str()).collect();
        assert_eq!(
            codes,
            ["P1", "G1", "P2", "P3", "P4", "C1", "C2", "C3", "T", "C4"]
        );
        let mut a = doc.authoring();
        a.tiers[5].name = "Crown mains".into();
        let p = Playback::new(&Document::from_authoring(a).unwrap()).unwrap();
        assert_eq!(p.rows[5].code, "C1");
        let mut a = doc.authoring();
        a.tiers[8].name = "C2 table".into();
        a.tiers[6].name = "Crown stars".into();
        let p = Playback::new(&Document::from_authoring(a).unwrap()).unwrap();
        assert_eq!(
            (p.rows[6].code.as_str(), p.rows[8].code.as_str()),
            ("C5", "C2")
        );
    }
    #[test]
    fn callouts_number_facets_and_name_the_meetpoints_they_are_cut_to() {
        let doc = crate::persistence::decode(include_bytes!(
            "../assets/examples/Meetpoint Demo.gemcraft"
        ))
        .unwrap();
        let mut p = Playback::new(&doc).unwrap();
        assert_eq!(
            p.rows.iter().map(|r| r.code.as_str()).collect::<Vec<_>>(),
            ["G1", "P1", "C1"]
        );
        assert_eq!(
            p.callout(0).unwrap(),
            ("Facet 1 (G1, index 96)".into(), None)
        );
        assert_eq!(
            p.callout(5).unwrap(),
            (
                "Facet 6 (P1, index 24)".into(),
                Some("cut to meetpoint of 1 (G1, index 96), 2 (G1, index 24) and 5".into())
            )
        );
        // A facet from another tier gets its tier and index once.
        assert_eq!(
            p.callout(7).unwrap().1.unwrap(),
            "cut to meetpoint of 1 (G1, index 96), 4 (G1, index 72) and 5; \
             meetpoint of 3 (G1, index 48), 4 and 7"
        );
        assert!(p.callout(12).is_none());
        // The optimizer demo's pavilion mains meet at the center.
        let demo = Playback::new(&optimizer::demo().working_copy()).unwrap();
        assert_eq!(demo.callout(11).unwrap().0, "Facet 12 (P2, index 36)");
        assert!(
            demo.callout(11)
                .unwrap()
                .1
                .unwrap()
                .starts_with("cut to the center point; ")
        );
        // Every cut face of the finished stone carries its facet number.
        p.go_to(p.total);
        assert_eq!(p.position, Position::End);
        let end = p.snapshot().unwrap();
        assert_eq!(end.numbers.len(), end.solid.faces.len());
        let mut numbers: Vec<usize> = end.numbers.iter().flatten().copied().collect();
        numbers.sort_unstable();
        assert_eq!(numbers, (1..=12).collect::<Vec<_>>());
        p.go_to(6);
        assert_eq!(p.position, Position::Facet { tier: 1, facet: 1 });
        assert_eq!(p.snapshot().unwrap().highlight, Some(5));
        p.go_to(0);
        assert_eq!(p.position, Position::Begin);
        assert_eq!(tier_code("G1 · girdle driver").as_deref(), Some("G1"));
        assert_eq!(tier_code("p12 mains").as_deref(), Some("P12"));
        assert_eq!(tier_code("Pavilion 1").as_deref(), Some("P1"));
        assert_eq!(tier_code("crown 12 star").as_deref(), Some("C12"));
        assert_eq!(tier_code("Pavilion mains"), None);
        assert_eq!(tier_code("Crown3"), None);
    }
    #[test]
    fn reordered_instructions_preserve_geometry_and_report_unavailable_meet_order() {
        let mut doc = crate::persistence::decode(include_bytes!(
            "../assets/examples/Meetpoint Demo.gemcraft"
        ))
        .unwrap();
        let original = doc.instruction_order.clone();
        let construction: Vec<_> = doc.tiers.iter().map(|t| t.id).collect();
        let order = moved_order(&original, original[2], original[0], false).unwrap();
        doc.reorder_instructions(order.clone()).unwrap();
        let mut p = Playback::new(&doc).unwrap();
        assert_eq!(p.rows.iter().map(|r| r.id).collect::<Vec<_>>(), order);
        assert!(!p.warnings.is_empty());
        p.act(Action::End).unwrap();
        assert!((p.snapshot().unwrap().solid.volume() - doc.solid.volume()).abs() < 1e-8);
        assert_eq!(
            doc.tiers.iter().map(|t| t.id).collect::<Vec<_>>(),
            construction
        );
        assert_eq!(
            persistence::decode(&persistence::encode(&doc).unwrap())
                .unwrap()
                .instruction_order,
            order
        );
        doc.undo();
        assert_eq!(doc.instruction_order, original);
        assert!(moved_order(&original, 999, original[0], true).is_err());
    }
    #[test]
    fn imported_directions_stay_exact_and_invalid_sources_are_refused() {
        let doc = crate::imports::from_bytes(
            "asc",
            "off_tooth.asc",
            include_bytes!("../tests/fixtures/interchange/off_tooth.asc"),
        )
        .unwrap()
        .document;
        let mut p = Playback::new(&doc).unwrap();
        assert!(p.rows[0].placements[0].index.starts_with("Source azimuth"));
        assert_eq!(
            p.rows[0].placements[0].plane.normal,
            doc.tiers[0].planes[0].normal
        );
        p.act(Action::End).unwrap();
        assert!((p.snapshot().unwrap().solid.volume() - doc.solid.volume()).abs() < 1e-8);
        let mut a = doc.authoring();
        a.tiers[0].facets[0].source.as_mut().unwrap().depth_mm = -10000.;
        let invalid = Document::from_authoring(a).unwrap();
        assert!(Playback::new(&invalid).is_err());
    }
    #[test]
    fn oriented_rough_and_reversed_index_labels_are_independent_of_authoring() {
        let doc = operations::transform(&optimizer::demo(), Transform::RotateTeeth(3))
            .unwrap()
            .document;
        let mut a = doc.authoring();
        a.reverse_instructions = true;
        let doc = Document::from_authoring(a).unwrap();
        let p = Playback::new(&doc).unwrap();
        assert!((p.snapshot().unwrap().solid.volume() - doc.rough_volume()).abs() < 1e-9);
        let tier = &doc.tiers[0];
        let tooth = doc.instruction_tooth(tier.facets[0].tooth, tier.spec.gear);
        assert_eq!(
            p.rows[0].placements[0].index,
            format!(
                "{} / {}",
                if tooth == 0 { tier.spec.gear } else { tooth },
                tier.spec.gear
            )
        );
        assert_eq!(p.rows[0].placements[0].plane.normal, tier.planes[0].normal);
    }
}
