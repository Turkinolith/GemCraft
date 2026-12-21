//! Shared definitions for compact user-interface labels.
pub const RI: &str = "Refractive index (RI): how strongly the stone bends light. GemCraft quotes this value at the sodium D line, 589.3 nanometers.";
pub const DISPERSION: &str = "B–G dispersion: the refractive index at the G line (blue-violet, 430.8 nanometers) minus the index at the B line (red, 686.7 nanometers). It describes how differently the stone bends different colors of light.";
pub const SG: &str = "Specific gravity (SG): the stone's density relative to water. It converts gemstone volume into estimated carat weight; it does not change refraction.";
pub const AA: &str = "Antialiasing (AA): multiple samples per pixel that smooth jagged edges and small details. More samples take longer to render.";
pub const RETURN: &str = "ISO return: light returning toward the observer-facing hemisphere under uniform white illumination. COS return: the same return weighted by the cosine of its angle from the viewing direction. Both are relative optical-return metrics.";
pub const CARAT: &str = "ct means carats. One carat is 0.2 grams (200 milligrams). Estimated weight requires the stone's specific gravity.";
pub const RATIOS: &str = "L is length, W is width, T is table length, U is table width, V is volume, P is pavilion height, C is crown height and H is total height. A/B means A divided by B. V/W³ is volume divided by width cubed. %W is percentage of the gemstone's width.";
pub const CROWN: &str = "Crown: the top of the stone, above the girdle, with the table and the facets around it. Crown angles shape how light leaves the stone and how much fire you see.";
pub const PAVILION: &str = "Pavilion: the bottom of the stone, below the girdle, ending in the culet or keel. Pavilion angles decide whether light reflects back up through the crown (brightness) or leaks out the back (dark areas, windowing).";
pub const GIRDLE: &str = "Girdle: the narrow band around the widest part of the stone, between crown and pavilion. It sets the outline and protects the edge when the stone is set.";
pub const CUT_ANGLE: &str = "Cut angle: the facet's tilt, set on the faceting machine's angle quadrant. 0° is the flat table or culet and 90° is a girdle facet. Small angle changes alter brightness, fire and where facets meet.";
pub const DEPTH: &str = "Depth (mm): how deep the facet is cut, measured as the cutting plane's perpendicular distance from the design's center in millimeters. A smaller value cuts deeper and makes the facet larger, moving its meetpoints.";
pub const GEAR: &str = "Index gear: the notched wheel on the faceting machine that sets each facet's direction around the stone. Its tooth count (96, 80, 72, 64 …) decides which directions are possible.";
pub const INDEX: &str = "Index: the gear tooth a facet is cut on, i.e. its direction around the stone. Facets in a tier are spaced evenly around the gear.";
pub const SYMMETRY: &str = "Symmetry: how many identical facets the tier cuts, spaced evenly around the gear (8 for an eight-fold round). It must divide the gear's tooth count.";
pub const FACETS: &str = "Facets: the flat polished planes of a cut stone. A tier is a set of facets cut at the same angle and depth on different index teeth.";
pub const TIER: &str = "Tier: one row of the cutting sequence: facets that share an angle and depth and are cut on different index teeth.";
pub const MEETPOINT: &str = "Meetpoint: a point where three or more facets come together. Cutters work each tier down until its facets meet cleanly at the meetpoints, which confirms the depth is right.";
pub const FROST: &str = "Frosted facet: left matte instead of polished. It scatters light rather than reflecting it, for a decorative contrast or to mark facets still to polish.";
pub const ROUGH: &str = "Rough: the uncut gem material the design is cut from. Its dimensions limit the finished stone's size.";
pub const YIELD: &str = "Yield: how much of the rough ends up in the finished stone, as a share of its volume or weight. Higher yield keeps more carats; the trade-off is usually optical performance.";
pub const LIGHT_RETURN: &str = "Light return (brightness): how much light entering the stone comes back out through the crown toward the viewer. Low return shows as dark areas or a see-through window.";
pub const FIRE: &str = "Fire: flashes of rainbow color, from dispersion splitting white light. It needs a material with high dispersion and crown angles that let the colors separate.";
pub const SPARKLE: &str = "Sparkle (scintillation): flashes of light and dark facets as the stone, light or viewer moves.";
pub const TILT: &str = "Tilt: rocking the stone away from face-up, as happens when it is worn. A good design keeps returning light when tilted instead of going dark.";
pub const RETAINED: &str = "Rough retained: the finished stone's volume as a percentage of the rough's. This is the design's yield.";
pub const UNRESOLVED: &str = "Unresolved energy: light still bouncing inside the stone when tracing stopped. Higher values make the score less certain; suggestions above 0.5% are refused.";
pub const CONE_RETURN: &str = "30° cone return: light return averaged over viewing directions up to 30° from straight on, closer to how a stone is actually seen than face-up alone.";
pub const TABLE: &str =
    "Table: the large flat facet on top of the crown, the main window into the stone.";
pub const CULET: &str = "Culet: the point or small flat facet at the bottom of the pavilion.";
pub const WINDOW: &str = "Window: a see-through area where light passes straight out the back of the stone instead of returning, usually from pavilion angles that are too shallow.";
pub const HEAD_SHADOW: &str = "Head shadow: light the viewer's own head blocks from entering the stone, which darkens the center of the face-up view.";

/// A region of the stone a term names. Hovering a tooltip that names one makes
/// the 3D views glow that region, so the term and the geometry read together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Crown,
    Pavilion,
    Girdle,
    Table,
    Culet,
    /// One tier of the cutting sequence, by index.
    Tier(usize),
    /// The points where facets come together.
    Meetpoints,
}

const PART_ID: &str = "gemcraft_hovered_part";

/// Tooltips that also glow the part of the stone they name.
pub trait PartHover {
    /// Shows `text` as the tooltip and, while hovered, marks `parts` for the 3D
    /// views to glow.
    fn part_hover(self, text: impl Into<eframe::egui::WidgetText>, parts: &[Part]) -> Self;
}
impl PartHover for eframe::egui::Response {
    fn part_hover(self, text: impl Into<eframe::egui::WidgetText>, parts: &[Part]) -> Self {
        if self.hovered() {
            let pass = self.ctx.cumulative_pass_nr();
            let parts = parts.to_vec();
            self.ctx
                .data_mut(|d| d.insert_temp(eframe::egui::Id::new(PART_ID), (pass, parts)));
        }
        self.on_hover_text(text)
    }
}

/// The parts named by the tooltip hovered in this or the previous frame (views
/// may be painted before the panel that holds the hovered term).
pub fn hovered_parts(ctx: &eframe::egui::Context) -> Vec<Part> {
    let pass = ctx.cumulative_pass_nr();
    ctx.data(|d| d.get_temp::<(u64, Vec<Part>)>(eframe::egui::Id::new(PART_ID)))
        .filter(|(at, _)| pass.saturating_sub(*at) <= 1)
        .map(|(_, parts)| parts)
        .unwrap_or_default()
}

/// Whether a face belongs to `part`. Sides come from the face's outward normal:
/// up is crown, down is pavilion, level is girdle; table and culet are the
/// flat top and bottom.
pub fn face_in_part(part: Part, normal: gemcraft::geometry::Vec3, tier: Option<usize>) -> bool {
    // Within half a degree of level, or of straight up or down.
    let level = 0.5f64.to_radians().sin();
    let flat = 0.5f64.to_radians().cos();
    match part {
        Part::Crown => normal.z > level,
        Part::Pavilion => normal.z < -level,
        Part::Girdle => normal.z.abs() <= level,
        Part::Table => normal.z >= flat,
        Part::Culet => normal.z <= -flat,
        Part::Tier(index) => tier == Some(index),
        Part::Meetpoints => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui;
    use gemcraft::geometry::Vec3;

    #[test]
    fn faces_are_classified_by_their_outward_direction() {
        let up = Vec3::new(0., 0., 1.);
        let crown = Vec3::new(0.6, 0., 0.8);
        let level = Vec3::new(1., 0., 0.);
        let pavilion = Vec3::new(0., 0.7, -0.71);
        let down = Vec3::new(0., 0., -1.);
        assert!(face_in_part(Part::Table, up, None) && face_in_part(Part::Crown, up, None));
        assert!(face_in_part(Part::Crown, crown, None) && !face_in_part(Part::Table, crown, None));
        assert!(face_in_part(Part::Girdle, level, None));
        assert!(
            !face_in_part(Part::Crown, level, None) && !face_in_part(Part::Pavilion, level, None)
        );
        assert!(face_in_part(Part::Pavilion, pavilion, None));
        assert!(face_in_part(Part::Culet, down, None) && face_in_part(Part::Pavilion, down, None));
        assert!(
            face_in_part(Part::Tier(3), crown, Some(3))
                && !face_in_part(Part::Tier(3), crown, Some(2))
        );
        assert!(
            !face_in_part(Part::Meetpoints, up, None),
            "Meetpoints are drawn as points"
        );
    }

    #[test]
    fn hovering_a_part_term_marks_it_until_the_pointer_leaves() {
        let ctx = egui::Context::default();
        let rect = std::cell::Cell::new(egui::Rect::NOTHING);
        let run = |events: Vec<egui::Event>| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(400., 300.),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    rect.set(ui.label("Crown").part_hover(CROWN, &[Part::Crown]).rect);
                },
            );
            output.textures_delta.clear();
        };
        run(vec![]);
        assert!(hovered_parts(&ctx).is_empty());
        let over = rect.get().center();
        run(vec![egui::Event::PointerMoved(over)]);
        run(vec![]);
        assert_eq!(hovered_parts(&ctx), vec![Part::Crown]);
        run(vec![egui::Event::PointerMoved(egui::pos2(390., 290.))]);
        run(vec![]);
        run(vec![]);
        assert!(
            hovered_parts(&ctx).is_empty(),
            "The glow stops when the pointer leaves"
        );
    }
}
