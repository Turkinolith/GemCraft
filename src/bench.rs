//! Bench companion data: the Cutting Assistant's plan and position as JSON
//! for a phone or tablet beside the faceting machine, and the commands it
//! may send back. The companion steps through playback only; it never
//! changes the design.
use crate::cutting_assistant::{Action, Playback, Position};
use serde_json::{Value, json};

/// What a companion may ask for. Each moves playback; none edits the design.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    Act(Action),
    /// Show the stone after this many placements (0 = Begin).
    GoTo(usize),
}

/// Parse a command body such as "next-facet", "tier:3" or "goto:12".
pub fn parse_command(text: &str) -> Option<Command> {
    let text = text.trim();
    Some(match text {
        "begin" => Command::Act(Action::Begin),
        "end" => Command::Act(Action::End),
        "next-facet" => Command::Act(Action::NextFacet),
        "prev-facet" => Command::Act(Action::PreviousFacet),
        "next-tier" => Command::Act(Action::NextTier),
        "prev-tier" => Command::Act(Action::PreviousTier),
        _ => {
            let (kind, number) = text.split_once(':')?;
            let number: usize = number.parse().ok()?;
            match kind {
                "tier" => Command::Act(Action::SelectTier(number)),
                "goto" => Command::GoTo(number),
                _ => return None,
            }
        }
    })
}

/// Identifies a plan: the same design, order and settings give the same id,
/// so a phone can keep using its saved copy.
pub fn plan_id(source: &[u8], angle_decimals: usize) -> String {
    // FNV-1a; changing PLAN_FORMAT invalidates saved plans after an update.
    const PLAN_FORMAT: u64 = 1;
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325 ^ PLAN_FORMAT;
    for b in source.iter().chain(&(angle_decimals as u64).to_le_bytes()) {
        hash = (hash ^ *b as u64).wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// The playback position as the companion shows it.
pub fn position_json(playback: &Playback) -> Value {
    let (kind, tier, facet) = match playback.position {
        Position::Begin => ("begin", None, None),
        Position::End => ("end", None, None),
        Position::Tier { tier } => ("tier", Some(tier), None),
        Position::Facet { tier, facet } => ("facet", Some(tier), Some(facet)),
    };
    json!({"kind": kind, "tier": tier, "facet": facet, "count": playback.count()})
}

/// The whole cutting plan: the rough, every placement's plane and callout
/// in cutting order, and the tiers. The phone draws the stone at any step
/// by cutting the rough with the planes, so it works without the PC.
pub fn plan_json(playback: &Playback, title: &str, angle_decimals: usize) -> Value {
    let round = |x: f64| (x * 1e9).round() / 1e9;
    let rough: Vec<Value> = playback
        .rough()
        .faces
        .iter()
        .map(|f| {
            json!({
                "n": [round(f.normal.x), round(f.normal.y), round(f.normal.z)],
                "v": f.vertices.iter().map(|v| [round(v.x), round(v.y), round(v.z)]).collect::<Vec<_>>(),
            })
        })
        .collect();
    let mut placements = vec![];
    let mut rows = vec![];
    for (r, row) in playback.rows.iter().enumerate() {
        for (i, p) in row.placements.iter().enumerate() {
            let n = row.start + i;
            let (head, meet) = playback.callout(n).unwrap_or_default();
            let plain = p.index.trim_end_matches(" · Frosted");
            let (index_label, index_value) =
                if let Some(rest) = plain.strip_prefix("Source azimuth ") {
                    ("AZIMUTH", rest.to_string())
                } else if plain.starts_with("Any index") {
                    ("INDEX", "Any".to_string())
                } else {
                    ("INDEX", plain.to_string())
                };
            placements.push(json!({
                "row": r,
                "index_label": index_label,
                "index_value": index_value,
                "plane": [round(p.plane.normal.x), round(p.plane.normal.y), round(p.plane.normal.z), round(p.plane.offset)],
                "angle": format!("{:.*}°", angle_decimals, p.angle),
                "index": p.index,
                "head": head,
                "meet": meet,
                "frosted": p.frosted,
            }));
        }
        let first = row.placements[0].angle;
        let angle = if row
            .placements
            .iter()
            .all(|p| (p.angle - first).abs() < 1e-8)
        {
            format!("{first:.angle_decimals$}°")
        } else {
            "Mixed source angles".into()
        };
        let count = row.placements.len();
        rows.push(json!({
            "code": row.code,
            "title": row.title(),
            "name": row.name,
            "side": row.side.name(),
            "angle": angle,
            "start": row.start,
            "count": count,
            "instructions": row.instructions,
        }));
    }
    json!({
        "title": title,
        "total": playback.total,
        "extent": playback.rough().vertices().iter().map(|v| v.length()).fold(0.0, f64::max),
        "rough": rough,
        "placements": placements,
        "rows": rows,
        "warnings": playback.warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn commands_parse_and_reject_anything_else() {
        assert_eq!(
            parse_command("next-facet"),
            Some(Command::Act(Action::NextFacet))
        );
        assert_eq!(
            parse_command(" tier:3\n"),
            Some(Command::Act(Action::SelectTier(3)))
        );
        assert_eq!(parse_command("goto:12"), Some(Command::GoTo(12)));
        for bad in ["", "delete", "goto:-1", "tier:x", "save:1", "goto:"] {
            assert_eq!(parse_command(bad), None, "{bad}");
        }
    }
    #[test]
    fn plan_lists_every_placement_with_its_callout_and_plane() {
        let doc = crate::persistence::decode(include_bytes!(
            "../assets/examples/Meetpoint Demo.gemcraft"
        ))
        .unwrap();
        let mut p = Playback::new(&doc).unwrap();
        let plan = plan_json(&p, &doc.title, 2);
        assert_eq!(plan["total"], 12);
        assert_eq!(plan["placements"].as_array().unwrap().len(), 12);
        assert_eq!(plan["placements"][5]["head"], "Facet 6 (P1, index 24)");
        assert_eq!(plan["placements"][5]["index_value"], "24 / 96");
        assert_eq!(plan["rows"][0]["title"], "G1 · girdle driver");
        assert_ne!(plan_id(&p.source, 2), plan_id(&p.source, 3));
        assert_eq!(plan_id(&p.source, 2), plan_id(&p.source.clone(), 2));
        assert_eq!(
            plan["placements"][5]["meet"],
            "cut to meetpoint of 1 (G1, index 96), 2 (G1, index 24) and 5"
        );
        assert_eq!(plan["rows"][1]["code"], "P1");
        assert_eq!(plan["rows"][1]["start"], 4);
        assert_eq!(plan["rough"].as_array().unwrap().len(), 6);
        // The planes cut the rough into the design: same volume as playback.
        let mut solid = p.rough().clone();
        for placement in plan["placements"].as_array().unwrap() {
            let v: Vec<f64> = serde_json::from_value(placement["plane"].clone()).unwrap();
            let plane = crate::geometry::Plane {
                normal: crate::geometry::Vec3::new(v[0], v[1], v[2]),
                offset: v[3],
                tier: 0,
            };
            solid = solid.clipped(plane).unwrap();
        }
        assert!((solid.volume() - doc.solid.volume()).abs() < 1e-6);
        p.go_to(6);
        assert_eq!(
            position_json(&p),
            json!({"kind":"facet","tier":1,"facet":1,"count":6})
        );
    }
}
