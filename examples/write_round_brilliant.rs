//! Writes assets/examples/Round Brilliant Highlite.gemcraft, the README example.
//!     cargo run --example write_round_brilliant
//!
//! Design: "PC 1.554 Round Brilliant HIGHLITE" by Evan A. Williams, Australian
//! Facet Designs (1994) 1-19, CC BY-SA, as published on facetdiagrams.org.
//! Tiers, angles and indices are the published ones. Heights come from the
//! published GCS geometry (girdle vertex radius 1); P2, C2, the table and C4
//! are linked to the same meetpoints the published geometry shows.
use gemcraft::{
    geometry::{CutSpec, Side, Vec3},
    material::GemMaterial,
    optics::MATERIALS,
    parametric::{Document, Meet, MeetTarget},
    persistence,
};

const GEAR: u32 = 96;
/// Girdle facet plane distance in model units (the rough cube spans ±1).
const GIRDLE: f64 = 0.9;
// Published geometry, in units of the girdle vertex radius.
const GIRDLE_BOTTOM: f64 = 0.22904870248831485;
const GIRDLE_TOP: f64 = 0.26477302815487125;
const CULET: f64 = -0.6907144238810066;
const TABLE: f64 = 0.6907144238810066;
const TABLE_RADIUS: f64 = 0.49238;
/// Where P4 meets the P1 ridge on its own azimuth.
const P4_RIDGE: [f64; 3] = [
    -0.2860090546476694,
    -0.6904869386919084,
    -0.0461258234613021,
];

fn spec(side: Side, angle: f64, index: u32, symmetry: u32, offset: f64) -> CutSpec {
    CutSpec {
        side,
        angle,
        offset,
        index,
        gear: GEAR,
        symmetry,
    }
}
/// Plane offset for a facet at `angle` and azimuth index through a point at
/// horizontal distance `r` along that azimuth and height `z`.
fn offset_through(side: Side, angle: f64, r: f64, z: f64) -> f64 {
    let a = angle.to_radians();
    let s = if side == Side::Crown { 1. } else { -1. };
    a.sin() * r + s * a.cos() * z
}
fn azimuth_deg(p: Vec3) -> f64 {
    p.x.atan2(p.y).to_degrees().rem_euclid(360.)
}
/// A vertex of the latest stage on the given azimuth, chosen by `key`
/// (largest wins). The meet links to it by its three planes.
fn meet_at(doc: &Document, azimuth: f64, key: impl Fn(Vec3) -> f64) -> Meet {
    meet_where(
        doc,
        |p| radius(p) > 1e-6 && ((azimuth_deg(p) - azimuth + 540.) % 360. - 180.).abs() < 1e-6,
        key,
    )
}
fn meet_where(doc: &Document, keep: impl Fn(Vec3) -> bool, key: impl Fn(Vec3) -> f64) -> Meet {
    let stage = *doc.stage_ids().last().unwrap();
    let (_, v) = doc
        .vertex_refs(stage)
        .into_iter()
        .filter(|(p, _)| keep(*p))
        .max_by(|(a, _), (b, _)| key(*a).total_cmp(&key(*b)))
        .expect("meet vertex");
    Meet {
        stage,
        target: MeetTarget::Vertex(v),
    }
}
fn radius(p: Vec3) -> f64 {
    (p.x * p.x + p.y * p.y).sqrt()
}
fn verts(doc: &Document) -> Vec<Vec3> {
    doc.solid.vertices()
}

fn build() -> Result<Document, String> {
    // Model units per published unit: the girdle vertex radius.
    let k = GIRDLE / (std::f64::consts::PI / 16.).cos();
    let (z0, z1) = (GIRDLE_BOTTOM * k, GIRDLE_TOP * k);
    let mut d = Document::default();
    // Pavilion: P1 and the girdle give a level lower girdle rim at z0.
    d.commit(spec(
        Side::Pavilion,
        48.,
        3,
        16,
        offset_through(Side::Pavilion, 48., GIRDLE, z0),
    ))
    .map_err(|e| format!("P1: {e}"))?;
    d.commit(spec(Side::Pavilion, 90., 3, 16, GIRDLE))
        .map_err(|e| format!("G1: {e}"))?;
    // P2 kites reach the girdle at the main azimuths.
    let m = meet_at(&d, 0., |p| -p.z);
    d.commit_meets(spec(Side::Pavilion, 45., 0, 8, 0.), vec![m], false)
        .map_err(|e| format!("P2: {e}"))?;
    // P3 mains meet at the culet.
    d.commit(spec(
        Side::Pavilion,
        40.,
        0,
        8,
        offset_through(Side::Pavilion, 40., 0., CULET * k),
    ))
    .map_err(|e| format!("P3: {e}"))?;
    // P4 runs from the P1 ridge across the P2/P3 edges.
    d.commit(spec(
        Side::Pavilion,
        43.,
        6,
        8,
        offset_through(
            Side::Pavilion,
            43.,
            P4_RIDGE[0].hypot(P4_RIDGE[1]) * k,
            P4_RIDGE[2] * k,
        ),
    ))
    .map_err(|e| format!("P4: {e}"))?;
    // Crown: C1 and the girdle give a level upper girdle rim at z1.
    d.commit(spec(
        Side::Crown,
        47.,
        3,
        16,
        offset_through(Side::Crown, 47., GIRDLE, z1),
    ))
    .map_err(|e| format!("C1: {e}"))?;
    // C2 kites reach the girdle at the main azimuths.
    let m = meet_at(&d, 0., |p| {
        if p.z > z0 + 1e-6 && radius(p) > k - 1e-6 {
            p.z
        } else {
            f64::MIN
        }
    });
    d.commit_meets(spec(Side::Crown, 40., 0, 8, 0.), vec![m], false)
        .map_err(|e| format!("C2: {e}"))?;
    // C3 forms the 16 table edges and sets the table size.
    d.commit(spec(
        Side::Crown,
        34.,
        3,
        16,
        offset_through(
            Side::Crown,
            34.,
            TABLE_RADIUS * k * (std::f64::consts::PI / 16.).cos(),
            TABLE * k,
        ),
    ))
    .map_err(|e| format!("C3: {e}"))?;
    // The table meets the C2 kites' upper tips.
    let m = meet_at(&d, 0., |p| p.z);
    d.commit_meets(spec(Side::Crown, 0., 0, 1, 0.), vec![m], false)
        .map_err(|e| format!("T: {e}"))?;
    // C4 meets the table corner at 22.5°.
    let m = meet_at(&d, 22.5, |p| p.z);
    d.commit_meets(spec(Side::Crown, 37.78, 6, 8, 0.), vec![m], false)
        .map_err(|e| format!("C4: {e}"))?;
    Ok(d)
}

struct Ratios {
    p: f64,
    c: f64,
    t: f64,
    h: f64,
    vol: f64,
}
fn ratios(d: &Document) -> Ratios {
    let v = verts(d);
    let (minx, maxx) = v
        .iter()
        .fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p.x), b.max(p.x)));
    let w = maxx - minx;
    let zmin = v.iter().map(|p| p.z).fold(f64::MAX, f64::min);
    let zmax = v.iter().map(|p| p.z).fold(f64::MIN, f64::max);
    let rv = GIRDLE / (std::f64::consts::PI / 16.).cos();
    let rim: Vec<_> = v.iter().filter(|p| radius(**p) > rv - 1e-6).collect();
    let z0 = rim.iter().map(|p| p.z).fold(f64::MAX, f64::min);
    let z1 = rim.iter().map(|p| p.z).fold(f64::MIN, f64::max);
    let table: Vec<_> = v.iter().filter(|p| (p.z - zmax).abs() < 1e-9).collect();
    let tw = table.iter().map(|p| p.x).fold(f64::MIN, f64::max)
        - table.iter().map(|p| p.x).fold(f64::MAX, f64::min);
    Ratios {
        p: (z0 - zmin) / w,
        c: (zmax - z1) / w,
        t: tw / w,
        h: (zmax - zmin) / w,
        vol: d.solid.volume() / w.powi(3),
    }
}

fn main() -> Result<(), String> {
    let doc = build()?;
    if !doc.is_valid() {
        return Err(format!("{} invalid tiers", doc.invalid_count()));
    }
    let r = ratios(&doc);
    println!(
        "P/W {:.3} (0.460)  C/W {:.3} (0.213)  T/W {:.3} (0.492)  H/W {:.3} (0.691)  Vol/W³ {:.3} (0.242)",
        r.p, r.c, r.t, r.h, r.vol
    );
    for t in &doc.tiers {
        println!(
            "{:<10} {:>6.2}° offset {:.6} facets {} meets {}",
            t.name,
            t.spec.angle,
            t.spec.offset,
            t.facets.len(),
            t.meets.len()
        );
    }
    let mut a = doc.authoring();
    for (tier, name) in a
        .tiers
        .iter_mut()
        .zip(["P1", "G1", "P2", "P3", "P4", "C1", "C2", "C3", "T", "C4"])
    {
        tier.name = name.into();
    }
    let mut doc = Document::from_authoring(a)?;
    doc.title = "Round Brilliant Highlite".into();
    doc.metadata.author = "Evan A. Williams".into();
    doc.metadata.shape = "Round".into();
    doc.metadata.date = "1994".into();
    doc.metadata.ri_range = Some([1.74, 1.74]);
    doc.metadata.headers[0] = "Williams, Evan: Australian Facet Designs (1994) V1p19".into();
    doc.metadata.comments = "PC 1.554 Round Brilliant HIGHLITE by Evan A. Williams, Australian \
        Facet Designs (1994) 1-19, from facetdiagrams.org under CC BY-SA. Angles are for \
        RI 1.74; this example shows it in quartz. Shared under CC BY-SA."
        .into();
    let quartz = MATERIALS.iter().position(|m| m.name == "Quartz").unwrap();
    doc.metadata.material =
        GemMaterial::preset(quartz, GemMaterial::default().color).ok_or("Quartz preset")?;
    let path = std::path::Path::new("assets/examples/Round Brilliant Highlite.gemcraft");
    std::fs::write(path, persistence::encode(&doc)?).map_err(|e| e.to_string())?;
    let back = persistence::load(path)?;
    assert!(back.is_valid());
    assert_eq!(back.tiers.len(), 10);
    println!(
        "Wrote {} with {} facets",
        path.display(),
        back.tiers.iter().map(|t| t.facets.len()).sum::<usize>()
    );
    Ok(())
}
