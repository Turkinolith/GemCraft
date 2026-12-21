//! Read-only subdivisions between adjacent directions of the latest useful tier.
//! These never create fractional machine indices or persistent meet constraints.
use crate::{gears, parametric::Document};
use serde::Serialize;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum MarkKind {
    Cut,
    Quarter,
    Half,
    ThreeQuarter,
}
impl MarkKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Cut => "cut",
            Self::Quarter => "1/4",
            Self::Half => "1/2",
            Self::ThreeQuarter => "3/4",
        }
    }
}
#[derive(Clone, Debug, Serialize)]
pub struct IndexMark {
    pub turn: f64,
    pub kind: MarkKind,
    pub tooth: Option<u32>,
    pub gap_turns: f64,
}
#[derive(Clone, Debug, Serialize)]
pub struct IndexGuides {
    pub tier_id: u64,
    pub tier_name: String,
    pub gear: u32,
    pub marks: Vec<IndexMark>,
}
/// Unwrapped mouse travel for display only. Authored cuts always use integer teeth.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct DragDial {
    pub phase: f64,
    pub start_phase: f64,
}
impl DragDial {
    pub fn rotation(self, gear: u32) -> f64 {
        (self.start_phase - self.phase) / f64::from(gear)
    }
    pub fn selected(self, gear: u32) -> u32 {
        self.phase.round().rem_euclid(f64::from(gear)) as u32
    }
}
pub fn alignment(guides: &IndexGuides, index: u32) -> Option<&IndexMark> {
    if guides.gear == 0 {
        return None;
    }
    guides
        .marks
        .iter()
        .find(|m| m.tooth == Some(index % guides.gear))
}
pub fn alignment_label(guides: &IndexGuides, mark: &IndexMark) -> String {
    if mark.kind == MarkKind::Cut {
        return format!("Existing cut · {}", guides.tier_name);
    }
    let f = match mark.kind {
        MarkKind::Quarter => 0.25,
        MarkKind::Half => 0.5,
        MarkKind::ThreeQuarter => 0.75,
        MarkKind::Cut => 0.,
    };
    let from = (mark.turn - f * mark.gap_turns).rem_euclid(1.);
    let to = (from + mark.gap_turns).rem_euclid(1.);
    let display = |turn: f64| {
        let n = (turn * guides.gear as f64).round() as u32 % guides.gear;
        if n == 0 { guides.gear } else { n }
    };
    if [from, to]
        .iter()
        .all(|t| ((t * guides.gear as f64) - (t * guides.gear as f64).round()).abs() < 1e-7)
    {
        format!(
            "{} between {} and {}",
            mark.kind.label(),
            display(from),
            display(to)
        )
    } else {
        format!("{} between source cuts", mark.kind.label())
    }
}
pub fn last_tier_guides(doc: &Document, gear: u32) -> Option<IndexGuides> {
    if !gears::is_supported(gear) {
        return None;
    }
    for tier in doc
        .tiers
        .iter()
        .rev()
        .filter(|t| t.error.is_none() && !t.hidden)
    {
        let mut turns = tier
            .planes
            .iter()
            .filter(|p| p.normal.x.hypot(p.normal.y) > 1e-10)
            .map(|p| {
                let t = (p.normal.x.atan2(p.normal.y) / std::f64::consts::TAU).rem_euclid(1.);
                if 1. - t < 1e-10 { 0. } else { t }
            })
            .collect::<Vec<_>>();
        turns.sort_by(f64::total_cmp);
        turns.dedup_by(|a, b| (*a - *b).abs() < 1e-10);
        if turns.len() < 2 {
            continue;
        }
        let mut marks = vec![];
        for (i, &start) in turns.iter().enumerate() {
            let end = turns.get(i + 1).copied().unwrap_or(turns[0] + 1.);
            let gap = end - start;
            for (fraction, kind) in [
                (0., MarkKind::Cut),
                (0.25, MarkKind::Quarter),
                (0.5, MarkKind::Half),
                (0.75, MarkKind::ThreeQuarter),
            ] {
                let turn = (start + gap * fraction).rem_euclid(1.);
                let exact = turn * gear as f64;
                let tooth = ((exact - exact.round()).abs() * 360. / gear as f64 <= 1e-7)
                    .then_some(exact.round() as u32 % gear);
                marks.push(IndexMark {
                    turn,
                    kind,
                    tooth,
                    gap_turns: gap,
                });
            }
        }
        return Some(IndexGuides {
            tier_id: tier.id,
            tier_name: tier.name.clone(),
            gear,
            marks,
        });
    }
    None
}
/// The rim moves with the hand; angular guides move with the engraved teeth.
pub fn relative_teeth(mark: &IndexMark, selected: u32, gear: u32) -> f64 {
    relative_phase(mark, selected as f64, gear)
}
pub fn relative_phase(mark: &IndexMark, phase: f64, gear: u32) -> f64 {
    let delta = (mark.turn * gear as f64 - phase).rem_euclid(gear as f64);
    if delta > gear as f64 / 2. {
        delta - gear as f64
    } else {
        delta
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::{CutSpec, Side};
    fn four() -> Document {
        let mut d = Document::default();
        d.commit(CutSpec {
            offset: 0.8,
            ..Default::default()
        })
        .unwrap();
        d
    }
    #[test]
    fn dial_alignment_uses_real_teeth_and_labels_wrapped_gaps() {
        let g = last_tier_guides(&four(), 96).unwrap();
        assert_eq!(
            alignment_label(&g, alignment(&g, 12).unwrap()),
            "1/2 between 96 and 24"
        );
        assert_eq!(
            alignment_label(&g, alignment(&g, 90).unwrap()),
            "3/4 between 72 and 96"
        );
        assert!(alignment(&g, 13).is_none());
        let mut d = Document::default();
        d.commit(CutSpec {
            gear: 77,
            symmetry: 7,
            offset: 0.8,
            ..Default::default()
        })
        .unwrap();
        let g = last_tier_guides(&d, 77).unwrap();
        assert!(alignment(&g, 5).is_none());
        assert!(alignment(&g, 6).is_none());
    }
    #[test]
    fn fourfold_on_96_marks_real_quarters_and_halfway_including_wrap() {
        let d = four();
        let before = crate::persistence::encode(&d).unwrap();
        let g = last_tier_guides(&d, 96).unwrap();
        assert_eq!(g.marks.len(), 16);
        let values = |kind| {
            g.marks
                .iter()
                .filter(|m| m.kind == kind)
                .map(|m| m.tooth.unwrap())
                .collect::<Vec<_>>()
        };
        assert_eq!(values(MarkKind::Cut), vec![0, 24, 48, 72]);
        assert_eq!(values(MarkKind::Quarter), vec![6, 30, 54, 78]);
        assert_eq!(values(MarkKind::Half), vec![12, 36, 60, 84]);
        assert_eq!(values(MarkKind::ThreeQuarter), vec![18, 42, 66, 90]);
        assert_eq!(crate::persistence::encode(&d).unwrap(), before);
    }
    #[test]
    fn sevenfold_on_77_marks_between_teeth_without_fabricating_integer_targets() {
        let mut d = Document::default();
        d.commit(CutSpec {
            gear: 77,
            symmetry: 7,
            offset: 0.8,
            ..Default::default()
        })
        .unwrap();
        let g = last_tier_guides(&d, 77).unwrap();
        assert_eq!(g.marks.iter().filter(|m| m.tooth.is_some()).count(), 7);
        assert!(
            g.marks
                .iter()
                .filter(|m| m.kind != MarkKind::Cut)
                .all(|m| m.tooth.is_none())
        );
    }
    #[test]
    fn table_and_instruction_order_do_not_replace_the_latest_directional_tier() {
        let mut d = four();
        let id = d.tiers[0].id;
        d.commit(CutSpec {
            side: Side::Crown,
            angle: 0.,
            offset: 0.7,
            ..Default::default()
        })
        .unwrap();
        let mut order = d.instruction_order.clone();
        order.reverse();
        d.reorder_instructions(order).unwrap();
        assert_eq!(last_tier_guides(&d, 96).unwrap().tier_id, id);
        d.undo();
        d.undo();
        assert_eq!(last_tier_guides(&d, 96).unwrap().tier_id, id);
    }
    #[test]
    fn explicit_uneven_teeth_use_each_local_gap_and_active_gear() {
        let mut d = four();
        let t = &d.tiers[0];
        let edited = d
            .edit_candidate(t.id, t.spec, &[0, 12, 48], vec![], false)
            .unwrap();
        d.apply_candidate(edited);
        let g = last_tier_guides(&d, 96).unwrap();
        let half = g
            .marks
            .iter()
            .filter(|m| m.kind == MarkKind::Half)
            .map(|m| m.tooth.unwrap())
            .collect::<Vec<_>>();
        assert_eq!(half, vec![6, 30, 72]);
        let other = last_tier_guides(&d, 80).unwrap();
        assert_eq!(other.gear, 80);
        assert!(other.marks.iter().any(|m| m.tooth.is_none()));
    }
    #[test]
    fn rim_alignment_is_continuous_at_zero_and_guides_do_not_change_selection() {
        let g = last_tier_guides(&four(), 96).unwrap();
        let mark = g.marks.iter().find(|m| m.tooth == Some(90)).unwrap();
        assert!((relative_teeth(mark, 0, 96) + 6.).abs() < 1e-10);
        assert!((relative_teeth(mark, 95, 96) + 5.).abs() < 1e-10);
        assert!(last_tier_guides(&Document::default(), 96).is_none());
        assert!(last_tier_guides(&four(), 192).is_none());
    }
}
