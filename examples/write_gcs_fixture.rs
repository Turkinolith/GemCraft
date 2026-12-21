//! Writes tests/fixtures/interchange/manual_square.gcs: GemCraft's own
//! "Manual Square" example in the GCS XML 1000 interchange layout, so the
//! importer tests run on a sample made by GemCraft.
//!     cargo run --example write_gcs_fixture
use gemcraft::{
    cutting_assistant::{Action, Playback},
    persistence,
};
use std::fmt::Write;

fn main() -> Result<(), String> {
    let doc = persistence::load(std::path::Path::new(
        "assets/examples/Manual Square.gemcraft",
    ))?;
    let mut playback = Playback::new(&doc)?;
    playback.act(Action::End)?;
    let snapshot = playback.snapshot()?;
    let solid = &snapshot.solid;
    // Model units become girdle half-widths, the GCS convention.
    let scale = solid
        .faces
        .iter()
        .flat_map(|f| &f.vertices)
        .map(|v| v.x.abs().max(v.y.abs()))
        .fold(0., f64::max);
    let attr = |s: &str| {
        s.replace('&', "&amp;")
            .replace('"', "&quot;")
            .replace('<', "&lt;")
    };
    let mut xml =
        String::from("<?xml version='1.0' encoding='utf-8'?>\n<GemCutStudio version=\"1000\">\n");
    writeln!(
        xml,
        "  <index gear=\"{}\" base=\"0\" symmetry=\"4\" mirror=\"0\" />",
        doc.gear
    )
    .unwrap();
    // Pavilion tiers first, as GCS designs usually list them.
    let mut rows: Vec<_> = playback.rows.iter().collect();
    rows.sort_by_key(|r| {
        r.side != gemcraft::geometry::Side::Pavilion || r.placements[0].angle > 89.99
    });
    for row in rows {
        let span = row.start..row.start + row.placements.len();
        let faces: Vec<_> = solid
            .faces
            .iter()
            .zip(&snapshot.numbers)
            .filter(|(_, n)| n.is_some_and(|n| span.contains(&(n - 1))))
            .map(|(f, _)| f)
            .collect();
        if faces.is_empty() {
            continue;
        }
        // GCS tier depth is a mast reading, not the facet's distance from the
        // center: here, where the cut plane crosses the stone's axis, in
        // half-widths. Readers take each facet's offset from its vertices.
        let n = faces[0].normal;
        let v = faces[0].vertices[0];
        let offset = (n.x * v.x + n.y * v.y + n.z * v.z) / scale;
        let depth = if n.z.abs() > 1e-9 {
            offset / n.z.abs()
        } else {
            offset
        };
        writeln!(
            xml,
            "  <tier angle=\"{}\" depth=\"{depth}\" name=\"{}\" instructions=\"{}\" visible=\"true\" guide=\"false\" frosting=\"0\">",
            // GCS measures pavilion angles from the table side: 180° minus the cut angle.
            if row.side == gemcraft::geometry::Side::Pavilion {
                180. - row.placements[0].angle
            } else {
                row.placements[0].angle
            },
            attr(&row.name),
            attr(&row.instructions)
        )
        .unwrap();
        for face in faces {
            let n = face.normal;
            let azimuth = (n.x.atan2(-n.y).to_degrees() + 360.) % 360.;
            let azimuth = if n.x.hypot(n.y) < 1e-9 { 0. } else { azimuth };
            writeln!(
                xml,
                "    <facet nx=\"{}\" ny=\"{}\" nz=\"{}\" index_angle=\"{}\">",
                n.x,
                n.y,
                n.z,
                (azimuth * 1e6).round() / 1e6
            )
            .unwrap();
            for v in &face.vertices {
                writeln!(
                    xml,
                    "      <vertex x=\"{}\" y=\"{}\" z=\"{}\" />",
                    v.x / scale,
                    v.y / scale,
                    v.z / scale
                )
                .unwrap();
            }
            xml.push_str("    </facet>\n");
        }
        xml.push_str("  </tier>\n");
    }
    xml.push_str("  <render refractive_index=\"1.766\" dispersion=\"0.018\" clarity=\"100\" density=\"4\" lighting_model=\"Random\">\n    <color r=\"1\" g=\"1\" b=\"1\" />\n  </render>\n");
    writeln!(
        xml,
        "  <info title=\"{}\" author=\"GemCraft\" date=\"Dec 21 2026\" header2=\"GemCraft test fixture\" size_min=\"5\" size_max=\"15\" shape=\"Square\" footer1=\"Written by examples/write_gcs_fixture.rs.\" />",
        attr(&doc.title)
    )
    .unwrap();
    xml.push_str("</GemCutStudio>\n");
    std::fs::write("tests/fixtures/interchange/manual_square.gcs", xml).map_err(|e| e.to_string())
}
