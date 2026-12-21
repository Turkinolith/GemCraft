//! Deterministic, dimensionless, convex plane-cut geometry. All arithmetic is f64.
//! The display mesh is derived data; the cut planes remain authoritative.
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;
use std::ops::{Add, Div, Mul, Neg, Sub};

pub const EPS: f64 = 1.0e-9;
pub const MIN_VOLUME: f64 = 1.0e-9;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Vec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}
impl Vec3 {
    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }
    pub fn dot(self, b: Self) -> f64 {
        self.x * b.x + self.y * b.y + self.z * b.z
    }
    pub fn cross(self, b: Self) -> Self {
        Self::new(
            self.y * b.z - self.z * b.y,
            self.z * b.x - self.x * b.z,
            self.x * b.y - self.y * b.x,
        )
    }
    pub fn length(self) -> f64 {
        self.dot(self).sqrt()
    }
    pub fn normalized(self) -> Self {
        self / self.length()
    }
    pub fn finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }
    pub fn near(self, b: Self) -> bool {
        (self - b).length() < EPS * 8.0
    }
}
impl Add for Vec3 {
    type Output = Self;
    fn add(self, b: Self) -> Self {
        Self::new(self.x + b.x, self.y + b.y, self.z + b.z)
    }
}
impl Sub for Vec3 {
    type Output = Self;
    fn sub(self, b: Self) -> Self {
        Self::new(self.x - b.x, self.y - b.y, self.z - b.z)
    }
}
impl Mul<f64> for Vec3 {
    type Output = Self;
    fn mul(self, b: f64) -> Self {
        Self::new(self.x * b, self.y * b, self.z * b)
    }
}
impl Div<f64> for Vec3 {
    type Output = Self;
    fn div(self, b: f64) -> Self {
        self * (1.0 / b)
    }
}
impl Neg for Vec3 {
    type Output = Self;
    fn neg(self) -> Self {
        self * (-1.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Side {
    Crown,
    Pavilion,
}
impl Side {
    pub fn name(self) -> &'static str {
        match self {
            Self::Crown => "Crown",
            Self::Pavilion => "Pavilion",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CutSpec {
    pub side: Side,
    pub angle: f64,
    pub offset: f64,
    pub index: u32,
    pub gear: u32,
    pub symmetry: u32,
}
impl Default for CutSpec {
    fn default() -> Self {
        Self {
            side: Side::Pavilion,
            angle: 45.0,
            offset: 1.75,
            index: 0,
            gear: 96,
            symmetry: 4,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Plane {
    pub normal: Vec3,
    pub offset: f64,
    pub tier: usize,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    pub normal: Vec3,
    pub vertices: Vec<Vec3>,
    pub tier: Option<usize>,
    pub frosted: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Solid {
    pub faces: Vec<Face>,
}

impl CutSpec {
    /// Snap the pending azimuth to the nearest physical tooth on the new gear.
    /// Committed tiers retain their original gear and planes in Document.
    pub fn remap_gear(&mut self, gear: u32) -> Result<(), String> {
        if !(3..=3600).contains(&gear) || !(3..=3600).contains(&self.gear) {
            return Err("Index gear must have 3 to 3600 teeth.".into());
        }
        if self.index > self.gear {
            return Err("Index exceeds the gear tooth count.".into());
        }
        self.index = (((self.index % self.gear) as u64 * gear as u64 + self.gear as u64 / 2)
            / self.gear as u64) as u32
            % gear;
        self.gear = gear;
        if self.symmetry == 0 || self.symmetry > gear || !gear.is_multiple_of(self.symmetry) {
            self.symmetry = 1;
        }
        Ok(())
    }
    pub fn validate(&self) -> Result<(), String> {
        if !self.angle.is_finite() || !(0.0..=90.0).contains(&self.angle) {
            return Err("Angle must be a finite number from 0 to 90 degrees.".into());
        }
        if !self.offset.is_finite() || !(-1.75..=1.75).contains(&self.offset) {
            return Err("Plane offset must be between -1.75 and 1.75.".into());
        }
        if !(3..=3600).contains(&self.gear) {
            return Err("Index gear must have 3 to 3600 teeth.".into());
        }
        if self.index > self.gear {
            return Err("Index must be a whole tooth from 0 to the gear tooth count.".into());
        }
        if self.symmetry == 0 || self.symmetry > self.gear || self.symmetry > 360 {
            return Err("Symmetry must be between 1 and 360 and no greater than the gear.".into());
        }
        if self.angle != 0.0 && !self.gear.is_multiple_of(self.symmetry) {
            let choices = (1..=self.gear.min(360))
                .filter(|s| self.gear.is_multiple_of(*s))
                .map(|s| s.to_string())
                .collect::<Vec<_>>()
                .join(", ");
            return Err(format!(
                "{}-fold symmetry doesn't fit gear {}: cuts would fall between teeth. Valid symmetry counts: {choices}.",
                self.symmetry, self.gear
            ));
        }
        Ok(())
    }
    /// Normal of the cut at its reference tooth. The symmetry count is ignored:
    /// a tier with explicit teeth (for example one converted from an import)
    /// records its facet count there, which need not divide the gear.
    pub fn reference_normal(&self) -> Result<Vec3, String> {
        Ok(CutSpec {
            symmetry: 1,
            ..*self
        }
        .planes(0)?[0]
            .normal)
    }
    /// Zero index points toward +Y. Angles are measured from the table plane.
    /// Each symmetric plane corresponds to an actual integer tooth.
    pub fn planes(&self, tier: usize) -> Result<Vec<Plane>, String> {
        self.validate()?;
        let a = self.angle.to_radians();
        let sign = if self.side == Side::Crown { 1.0 } else { -1.0 };
        let indices = if self.angle == 0.0 {
            vec![0]
        } else {
            self.indices()?
        };
        Ok(indices
            .into_iter()
            .map(|index| {
                let phi = TAU * index as f64 / self.gear as f64;
                let mut n = Vec3::new(a.sin() * phi.sin(), a.sin() * phi.cos(), sign * a.cos());
                if n.x.abs() < 1e-14 {
                    n.x = 0.0
                }
                if n.y.abs() < 1e-14 {
                    n.y = 0.0
                }
                if n.z.abs() < 1e-14 {
                    n.z = 0.0
                }
                Plane {
                    normal: n.normalized(),
                    offset: self.offset,
                    tier,
                }
            })
            .collect())
    }
    pub fn indices(&self) -> Result<Vec<u32>, String> {
        self.validate()?;
        if self.angle == 0.0 {
            return Ok(vec![]);
        }
        Ok((0..self.symmetry)
            .map(|i| (self.index % self.gear + i * (self.gear / self.symmetry)) % self.gear)
            .collect())
    }
}

fn basis(n: Vec3) -> (Vec3, Vec3) {
    let axis = if n.z.abs() < 0.8 {
        Vec3::new(0.0, 0.0, 1.0)
    } else {
        Vec3::new(0.0, 1.0, 0.0)
    };
    let u = axis.cross(n).normalized();
    (u, n.cross(u))
}
fn unique(points: impl IntoIterator<Item = Vec3>) -> Vec<Vec3> {
    let mut result = Vec::new();
    for p in points {
        if !result.iter().any(|q: &Vec3| q.near(p)) {
            result.push(p)
        }
    }
    result
}
fn clean_polygon(points: Vec<Vec3>) -> Vec<Vec3> {
    let mut p = Vec::new();
    for v in points {
        if p.last().is_none_or(|q: &Vec3| !q.near(v)) {
            p.push(v)
        }
    }
    if p.len() > 1 && p[0].near(*p.last().unwrap()) {
        p.pop();
    }
    loop {
        if p.len() < 3 {
            break;
        }
        let remove = (0..p.len()).find(|&i| {
            let a = p[i] - p[(i + p.len() - 1) % p.len()];
            let b = p[(i + 1) % p.len()] - p[i];
            a.cross(b).length() <= EPS * (a.length() + b.length())
        });
        if let Some(i) = remove {
            p.remove(i);
        } else {
            break;
        }
    }
    p
}

impl Solid {
    pub fn cube() -> Self {
        let ns = [
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(-1.0, 0.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(0.0, -1.0, 0.0),
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::new(0.0, 0.0, -1.0),
        ];
        Self {
            faces: ns
                .into_iter()
                .map(|n| {
                    let (u, v) = basis(n);
                    Face {
                        normal: n,
                        vertices: vec![n - u - v, n + u - v, n + u + v, n - u + v],
                        tier: None,
                        frosted: false,
                    }
                })
                .collect(),
        }
    }
    pub fn from_planes(planes: &[Plane]) -> Result<Self, String> {
        let mut s = Self::cube();
        for &p in planes {
            s = s.clipped(p)?
        }
        Ok(s)
    }
    pub fn vertices(&self) -> Vec<Vec3> {
        unique(self.faces.iter().flat_map(|f| f.vertices.iter().copied()))
    }
    pub fn volume(&self) -> f64 {
        self.faces
            .iter()
            .map(|f| {
                (1..f.vertices.len().saturating_sub(1))
                    .map(|i| f.vertices[0].dot(f.vertices[i].cross(f.vertices[i + 1])) / 6.0)
                    .sum::<f64>()
            })
            .sum::<f64>()
            .abs()
    }
    pub fn clipped(&self, p: Plane) -> Result<Self, String> {
        self.clipped_with_finish(p, false)
    }

    pub(crate) fn clipped_with_finish(&self, p: Plane, frosted: bool) -> Result<Self, String> {
        if !p.normal.finite() || !p.offset.is_finite() || (p.normal.length() - 1.0).abs() > 1e-6 {
            return Err("Invalid cutting plane.".into());
        }
        let vertices = self.vertices();
        let distances: Vec<_> = vertices
            .iter()
            .map(|v| p.normal.dot(*v) - p.offset)
            .collect();
        if distances.iter().all(|d| *d <= EPS) {
            return Ok(self.clone());
        }
        if distances.iter().all(|d| *d >= -EPS) {
            return Err("This cut would remove the entire stone.".into());
        }
        let mut faces = Vec::new();
        let mut cap = Vec::new();
        for face in &self.faces {
            let mut polygon = Vec::new();
            for i in 0..face.vertices.len() {
                let a = face.vertices[i];
                let b = face.vertices[(i + 1) % face.vertices.len()];
                let da = p.normal.dot(a) - p.offset;
                let db = p.normal.dot(b) - p.offset;
                let ina = da <= EPS;
                let inb = db <= EPS;
                if ina {
                    polygon.push(a);
                    if da.abs() <= EPS {
                        cap.push(a)
                    }
                }
                if ina != inb {
                    let t = (da / (da - db)).clamp(0.0, 1.0);
                    let q = a + (b - a) * t;
                    polygon.push(q);
                    cap.push(q);
                }
            }
            let polygon = clean_polygon(polygon);
            if polygon.len() >= 3 {
                faces.push(Face {
                    normal: face.normal,
                    vertices: polygon,
                    tier: face.tier,
                    frosted: face.frosted,
                })
            }
        }
        let mut cap = unique(cap);
        if cap.len() >= 3 {
            let c = cap.iter().copied().fold(Vec3::default(), |a, b| a + b) / cap.len() as f64;
            let (u, v) = basis(p.normal);
            cap.sort_by(|a, b| {
                let a = *a - c;
                let b = *b - c;
                a.dot(v)
                    .atan2(a.dot(u))
                    .total_cmp(&b.dot(v).atan2(b.dot(u)))
            });
            cap = clean_polygon(cap);
            if cap.len() >= 3 {
                faces.push(Face {
                    normal: p.normal,
                    vertices: cap,
                    tier: Some(p.tier),
                    frosted,
                })
            }
        }
        let result = Self { faces };
        if result.faces.len() < 4 || result.volume() < MIN_VOLUME {
            return Err("Cut leaves no usable solid. Increase the plane offset.".into());
        }
        Ok(result)
    }
    pub fn validate_closed(&self) -> Result<(), String> {
        let vertices = self.vertices();
        let mut edges = std::collections::BTreeMap::new();
        for f in &self.faces {
            if f.vertices.len() < 3 {
                return Err("Degenerate face".into());
            }
            let origin = f.vertices[0];
            let signed_area: f64 = f.vertices[1..]
                .windows(2)
                .map(|pair| (pair[0] - origin).cross(pair[1] - origin).dot(f.normal))
                .sum();
            if signed_area <= 0.0 {
                return Err("Inward face winding".into());
            }
            for (i, &a) in f.vertices.iter().enumerate() {
                if !a.finite() {
                    return Err("Nonfinite vertex".into());
                }
                let b = f.vertices[(i + 1) % f.vertices.len()];
                let ia = vertices.iter().position(|v| v.near(a)).unwrap();
                let ib = vertices.iter().position(|v| v.near(b)).unwrap();
                let entry = edges.entry((ia.min(ib), ia.max(ib))).or_insert((0, 0));
                entry.0 += 1;
                entry.1 += if ia < ib { 1 } else { -1 };
            }
        }
        if edges.values().any(|v| *v != (2, 0)) {
            return Err("Non-manifold edge".into());
        }
        if vertices.len() as isize - edges.len() as isize + self.faces.len() as isize != 2 {
            return Err("Euler characteristic failed".into());
        }
        Ok(())
    }
}
