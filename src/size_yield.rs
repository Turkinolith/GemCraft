//! Fixed-shape dimensional and mass estimates. Never edits the source document.
use crate::{
    geometry::Vec3,
    parametric::{Document, MM_PER_UNIT},
};
use serde::Serialize;

#[derive(Clone, Copy, Debug)]
pub struct SgPreset {
    pub name: &'static str,
    pub sg: f64,
}
/// The calculator's stone list: every stone in `optics::MATERIALS` with a
/// sourced specific gravity, in catalog order.
pub fn sg_presets() -> impl Iterator<Item = SgPreset> {
    crate::optics::MATERIALS
        .iter()
        .filter_map(|m| m.sg.map(|(sg, _)| SgPreset { name: m.name, sg }))
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Components {
    pub crown: f64,
    pub pavilion: f64,
    pub girdle: f64,
}
#[derive(Clone, Debug, Serialize)]
pub struct Measurements {
    pub length: f64,
    pub width: f64,
    pub height: f64,
    pub volume: f64,
    pub components: Option<Components>,
    pub component_note: Option<String>,
    pub table_width: Option<f64>,
    pub table_length: Option<f64>,
    pub rough_retained: f64,
}
fn bounds(points: impl IntoIterator<Item = Vec3>) -> (Vec3, Vec3) {
    let mut lo = Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
    let mut hi = -lo;
    for p in points {
        lo = Vec3::new(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z));
        hi = Vec3::new(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z));
    }
    (lo, hi)
}
fn components(doc: &Document, lo: Vec3, hi: Vec3) -> Result<Components, String> {
    let tol = doc.view_extent() * 1e-7;
    let mut rim: Option<(f64, f64)> = None;
    let mut count = 0;
    for f in &doc.solid.faces {
        if f.normal.z.abs() > 1e-8 {
            continue;
        }
        if f.tier.is_none() {
            return Err(
                "Crown/pavilion/girdle heights need an authored, level-rim vertical girdle.".into(),
            );
        }
        let (a, b) = bounds(f.vertices.iter().copied());
        if b.z - a.z <= tol
            || f.vertices
                .iter()
                .any(|p| (p.z - a.z).abs() > tol && (p.z - b.z).abs() > tol)
        {
            return Err(
                "Nonlevel girdle: separate crown/pavilion/girdle heights are unavailable.".into(),
            );
        }
        if let Some((bottom, top)) = rim {
            if (bottom - a.z).abs() > tol || (top - b.z).abs() > tol {
                return Err(
                    "Nonlevel girdle: separate crown/pavilion/girdle heights are unavailable."
                        .into(),
                );
            }
        } else {
            rim = Some((a.z, b.z));
        }
        count += 1;
    }
    let (bottom, top) = rim
        .filter(|_| count >= 3)
        .ok_or("A continuous, finite-height vertical girdle is needed for separate heights.")?;
    for f in &doc.solid.faces {
        if f.normal.z > 1e-8 && f.vertices.iter().any(|p| p.z < top - tol)
            || f.normal.z < -1e-8 && f.vertices.iter().any(|p| p.z > bottom + tol)
        {
            return Err("Facets cross the girdle band: separate heights are unavailable.".into());
        }
    }
    Ok(Components {
        crown: (hi.z - top).max(0.) * MM_PER_UNIT,
        pavilion: (bottom - lo.z).max(0.) * MM_PER_UNIT,
        girdle: (top - bottom) * MM_PER_UNIT,
    })
}
impl Measurements {
    pub fn from_document(doc: &Document) -> Result<Self, String> {
        if !doc.is_valid() {
            return Err("Repair invalid tiers before calculating dimensions or weight.".into());
        }
        doc.solid.validate_closed()?;
        let (lo, hi) = bounds(doc.solid.vertices());
        let span = (hi - lo) * MM_PER_UNIT;
        let volume = doc.solid.volume() * MM_PER_UNIT.powi(3);
        if [span.x, span.y, span.z, volume]
            .iter()
            .any(|v| !v.is_finite() || *v <= 0.)
        {
            return Err("A finite, nonzero closed stone is required.".into());
        }
        let components = components(doc, lo, hi);
        let table_points: Vec<_> = doc
            .solid
            .faces
            .iter()
            .filter(|f| {
                f.tier.is_some()
                    && f.normal.z > 1. - 1e-8
                    && f.vertices
                        .iter()
                        .all(|p| (p.z - hi.z).abs() < doc.view_extent() * 1e-7)
            })
            .flat_map(|f| f.vertices.iter().copied())
            .collect();
        let (table_width, table_length) = if table_points.is_empty() {
            (None, None)
        } else {
            let (a, b) = bounds(table_points);
            (
                Some((b.x - a.x) * MM_PER_UNIT),
                Some((b.y - a.y) * MM_PER_UNIT),
            )
        };
        Ok(Self {
            length: span.y,
            width: span.x,
            height: span.z,
            volume,
            components: components.as_ref().ok().copied(),
            component_note: components.err(),
            table_width,
            table_length,
            rough_retained: doc.solid.volume() / doc.rough_volume(),
        })
    }
    pub fn ratios(&self) -> Ratios {
        Ratios {
            length_width: self.length / self.width,
            pavilion_width: self.components.map(|c| c.pavilion / self.width),
            crown_width: self.components.map(|c| c.crown / self.width),
            pavilion_crown: self
                .components
                .filter(|c| c.crown > 1e-10)
                .map(|c| c.pavilion / c.crown),
            table_width: self.table_width.map(|t| t / self.width),
            table_length: self.table_length.map(|t| t / self.width),
            height_width: self.height / self.width,
            volume_width_cubed: self.volume / self.width.powi(3),
        }
    }
}
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Ratios {
    pub length_width: f64,
    pub pavilion_width: Option<f64>,
    pub crown_width: Option<f64>,
    pub pavilion_crown: Option<f64>,
    pub table_width: Option<f64>,
    pub table_length: Option<f64>,
    pub height_width: f64,
    pub volume_width_cubed: f64,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Quantity {
    Length,
    Width,
    Crown,
    Pavilion,
    Girdle,
    Height,
    Weight,
}
#[derive(Clone, Debug, Serialize)]
pub struct Values {
    pub length: f64,
    pub width: f64,
    pub height: f64,
    pub components: Option<Components>,
    pub volume: f64,
    pub weight_ct: f64,
    pub sg: f64,
}
#[derive(Clone, Debug, Serialize)]
pub struct Calculator {
    pub source: Measurements,
    scale: f64,
    sg: f64,
}
impl Calculator {
    pub fn new(source: Measurements) -> Self {
        Self {
            source,
            scale: 1.,
            sg: 2.65,
        }
    }
    pub fn values(&self) -> Values {
        let s = self.scale;
        Values {
            length: self.source.length * s,
            width: self.source.width * s,
            height: self.source.height * s,
            components: self.source.components.map(|c| Components {
                crown: c.crown * s,
                pavilion: c.pavilion * s,
                girdle: c.girdle * s,
            }),
            volume: self.source.volume * s.powi(3),
            weight_ct: self.source.volume * s.powi(3) * self.sg / 200.,
            sg: self.sg,
        }
    }
    fn valid(&self) -> Result<(), String> {
        let v = self.values();
        if [v.length, v.width, v.height, v.volume, v.weight_ct, v.sg]
            .iter()
            .any(|v| !v.is_finite() || *v <= 0.)
        {
            Err("Value must be finite, positive, and within calculable range.".into())
        } else {
            Ok(())
        }
    }
    pub fn set_sg(&mut self, sg: f64) -> Result<(), String> {
        let next = Self { sg, ..self.clone() };
        next.valid()?;
        self.sg = sg;
        Ok(())
    }
    pub fn set(&mut self, quantity: Quantity, value: f64) -> Result<(), String> {
        if !value.is_finite() || value <= 0. {
            return Err("Enter a finite number greater than zero.".into());
        }
        let base = match quantity {
            Quantity::Length => self.source.length,
            Quantity::Width => self.source.width,
            Quantity::Height => self.source.height,
            Quantity::Crown => self.source.components.map_or(0., |c| c.crown),
            Quantity::Pavilion => self.source.components.map_or(0., |c| c.pavilion),
            Quantity::Girdle => self.source.components.map_or(0., |c| c.girdle),
            Quantity::Weight => self.source.volume * self.sg / 200.,
        };
        if base <= 0. {
            return Err(
                "This dimension is zero or unavailable; use width, length, height or weight."
                    .into(),
            );
        }
        let scale = if quantity == Quantity::Weight {
            (value / base).cbrt()
        } else {
            value / base
        };
        let next = Self {
            scale,
            ..self.clone()
        };
        next.valid()?;
        self.scale = scale;
        Ok(())
    }
    pub fn reset_size(&mut self) {
        self.scale = 1.;
    }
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
    fn rectangular_box_units_mass_and_volume_are_analytical() {
        let mut d = Document::default();
        d.set_rough([10., 20., 30.]).unwrap();
        let m = Measurements::from_document(&d).unwrap();
        assert_eq!((m.width, m.length, m.height), (10., 20., 30.));
        assert!((m.volume - 6000.).abs() < 1e-10);
        assert!(m.components.is_none() && m.table_width.is_none());
        assert_eq!(m.ratios().length_width, 2.);
        let mut c = Calculator::new(m);
        c.set_sg(3.52).unwrap();
        assert!((c.values().weight_ct - 105.6).abs() < 1e-10);
        c.set(Quantity::Weight, 13.2).unwrap();
        assert!((c.values().width - 5.).abs() < 1e-10);
        assert!((c.values().volume - 750.).abs() < 1e-10);
    }
    #[test]
    fn finished_components_table_and_all_drivers_preserve_fixed_proportions() {
        let d = optimizer::demo();
        let bytes = crate::persistence::encode(&d).unwrap();
        let m = Measurements::from_document(&d).unwrap();
        let parts = m.components.unwrap();
        assert!((parts.crown + parts.pavilion + parts.girdle - m.height).abs() < 1e-10);
        assert!(m.table_width.unwrap() > 0.);
        let mut c = Calculator::new(m.clone());
        for (q, base) in [
            (Quantity::Length, m.length),
            (Quantity::Width, m.width),
            (Quantity::Height, m.height),
            (Quantity::Crown, parts.crown),
            (Quantity::Pavilion, parts.pavilion),
            (Quantity::Girdle, parts.girdle),
        ] {
            c.set(q, base * 1.7).unwrap();
            assert!((c.values().width - m.width * 1.7).abs() < 1e-10);
            assert!(
                (c.values().weight_ct - m.volume * 1.7_f64.powi(3) * 2.65 / 200.).abs() < 1e-10
            );
        }
        let size = c.values().width;
        c.set_sg(4.).unwrap();
        assert_eq!(c.values().width, size);
        assert_eq!(crate::persistence::encode(&d).unwrap(), bytes);
        let scaled = operations::transform(&d, Transform::Uniform(1.7))
            .unwrap()
            .document;
        let actual = Measurements::from_document(&scaled).unwrap();
        assert!((actual.volume - c.values().volume).abs() < 1e-7);
        assert!(
            (actual.components.unwrap().girdle - c.values().components.unwrap().girdle).abs()
                < 1e-8
        );
    }
    #[test]
    fn unavailable_zero_and_invalid_values_never_propagate_nan_or_mutate_estimates() {
        let mut d = optimizer::demo();
        let mut c = Calculator::new(Measurements::from_document(&d).unwrap());
        let before = serde_json::to_value(&c).unwrap();
        for value in [
            0.,
            -1.,
            f64::NAN,
            f64::INFINITY,
            f64::MAX,
            f64::MIN_POSITIVE,
        ] {
            assert!(c.set(Quantity::Width, value).is_err());
            assert_eq!(serde_json::to_value(&c).unwrap(), before);
        }
        for sg in [0., -1., f64::NAN, f64::INFINITY] {
            assert!(c.set_sg(sg).is_err());
        }
        assert_eq!(serde_json::to_value(&c).unwrap(), before);
        // No assumed table or component heights on raw rough.
        let mut box_calc =
            Calculator::new(Measurements::from_document(&Document::default()).unwrap());
        assert!(box_calc.set(Quantity::Crown, 1.).is_err());
        let mut plate = Document::default();
        for spec in [
            CutSpec {
                angle: 90.,
                offset: 0.8,
                symmetry: 4,
                ..Default::default()
            },
            CutSpec {
                side: Side::Crown,
                angle: 0.,
                offset: 0.2,
                ..Default::default()
            },
            CutSpec {
                angle: 0.,
                offset: 0.2,
                ..Default::default()
            },
        ] {
            plate.commit(spec).unwrap();
        }
        let plate_measure = Measurements::from_document(&plate).unwrap();
        assert_eq!(plate_measure.components.unwrap().crown, 0.);
        assert_eq!(plate_measure.ratios().pavilion_crown, None);
        assert!(
            Calculator::new(plate_measure)
                .set(Quantity::Crown, 1.)
                .is_err()
        );
        let mut a = d.authoring();
        a.tiers[1].error = Some("invalid".into());
        a.tiers[1].spec.offset = -100.;
        d = Document::from_authoring(a).unwrap();
        assert!(Measurements::from_document(&d).is_err());
    }
    #[test]
    fn nonlevel_girdles_keep_total_dimensions_and_mass_without_inventing_components() {
        let mut d = Document::default();
        for s in [
            CutSpec {
                side: Side::Pavilion,
                angle: 90.,
                offset: 0.8,
                symmetry: 8,
                ..Default::default()
            },
            CutSpec {
                side: Side::Pavilion,
                angle: 42.,
                offset: 0.6,
                symmetry: 8,
                ..Default::default()
            },
            CutSpec {
                side: Side::Crown,
                angle: 36.,
                offset: 0.55,
                index: 6,
                symmetry: 8,
                ..Default::default()
            },
            CutSpec {
                side: Side::Crown,
                angle: 0.,
                offset: 0.4,
                ..Default::default()
            },
        ] {
            d.commit(s).unwrap();
        }
        let m = Measurements::from_document(&d).unwrap();
        assert!(m.components.is_none());
        assert!(m.component_note.unwrap().contains("Nonlevel"));
        assert!(m.volume > 0. && m.table_width.is_some());
    }
    #[test]
    fn calculator_stones_use_the_sourced_catalog_specific_gravities() {
        let presets: Vec<_> = sg_presets().collect();
        assert!(presets.len() >= 20);
        assert!(presets.iter().all(|p| (1.0..=8.0).contains(&p.sg)));
        let diamond = presets.iter().find(|p| p.name == "Diamond").unwrap();
        assert_eq!(diamond.sg, 3.52);
    }
}
