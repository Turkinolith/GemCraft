//! GPU-only optical tracing, with bounded allocations and one dispatch in flight.
use crate::{
    geometry::{Solid, Vec3},
    optics::{OpticalSettings, STUDIO_LIGHT_RADIUS_DEGREES},
    parametric::MM_PER_UNIT,
};
use eframe::{egui, egui_wgpu, wgpu};
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, Ordering},
};
use wgpu::util::DeviceExt;

pub const SHADER: &str = include_str!("optical.wgsl");
/// Hardware ray tracing replaces the per-facet loop from this many facets.
/// Measured on an RTX 5090: a cube (6) renders equally fast either way, a
/// 25-facet design 2× faster and a 1,001-facet design about 50× faster.
pub const RAY_TRACING_MIN_FACES: usize = 8;
/// The surface lookup used with hardware ray queries. A hit is accepted only
/// on the side the ray must reach (entering from outside, leaving from
/// inside); anything else, including a miss from inside, falls back to the
/// exact plane intersection.
const RAY_QUERY_HIT: &str = r#"
@group(1) @binding(0) var scene_bvh: acceleration_structure;
@group(1) @binding(1) var<storage, read> triangle_faces: array<u32>;
fn hit_surface(origin: vec3<f32>, direction: vec3<f32>, inside: bool) -> SurfaceHit {
    var query: ray_query;
    rayQueryInitialize(&query, scene_bvh, RayDesc(RAY_FLAG_FORCE_OPAQUE, 0xFFu, 1e-5, 1e20, origin, direction));
    rayQueryProceed(&query);
    let found = rayQueryGetCommittedIntersection(&query);
    if found.kind == RAY_QUERY_INTERSECTION_NONE {
        if !inside { return SurfaceHit(vec4<f32>(0.0,0.0,0.0,-1.0), 0u); }
    } else {
        let face = triangle_faces[found.primitive_index];
        let plane = planes[face];
        let denom = dot(plane.xyz, direction);
        if (inside && denom > 0.0) || (!inside && denom < 0.0) {
            return SurfaceHit(vec4<f32>(plane.xyz, found.t), face);
        }
    }
    return hit_planes(origin,direction,inside);
}
"#;
/// Texels per side of the baked bench shadow.
const SHADOW_SIZE: usize = 256;
/// Directions sampled over the bench lamp's disk for the shadow.
const SHADOW_DIRECTIONS: usize = 64;
/// Fraction of lamp light a clear stone still passes into its shadow.
const SHADOW_TRANSMISSION: f64 = 0.42;

/// The jeweller's bench shadow, computed once per stone shape and lamp
/// direction instead of tracing shadow rays for every bench hit.
///
/// The lamp is a 0.3-radian disk. For each of 64 directions over it the
/// stone, being convex, shadows exactly the convex hull of its vertices
/// projected onto the bench along that direction. Each texel sums, over the
/// directions, the lamp's cosine on the bench, reduced where the texel lies
/// in that direction's hull. Returns the region (centre x and y, half-size),
/// the unshadowed value used outside it, and the texels row by row.
fn bench_shadow(solid: &Solid, extent: f64, lamp: Vec3, floor: f64) -> ([f32; 4], Arc<Vec<f32>>) {
    type Cached = (u64, [f32; 4], Arc<Vec<f32>>);
    static CACHE: std::sync::Mutex<Vec<Cached>> = std::sync::Mutex::new(Vec::new());
    let mut points: Vec<Vec3> = solid
        .faces
        .iter()
        .flat_map(|f| f.vertices.iter().map(|v| *v * (1.0 / extent)))
        .collect();
    points.sort_by(|a, b| {
        a.x.total_cmp(&b.x)
            .then(a.y.total_cmp(&b.y))
            .then(a.z.total_cmp(&b.z))
    });
    points.dedup_by(|a, b| (*a - *b).length() < 1e-9);
    let key = {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for v in points.iter().chain([&lamp, &Vec3::new(floor, 0.0, 0.0)]) {
            [v.x, v.y, v.z].map(f64::to_bits).hash(&mut h);
        }
        h.finish()
    };
    let mut cache = CACHE.lock().unwrap_or_else(|p| p.into_inner());
    if let Some((_, region, texels)) = cache.iter().find(|c| c.0 == key) {
        return (*region, texels.clone());
    }
    let mut x = Vec3::new(0.0, 0.0, 1.0).cross(lamp);
    x = if x.length() < 1e-4 {
        Vec3::new(1.0, 0.0, 0.0)
    } else {
        x.normalized()
    };
    let y = lamp.cross(x);
    let directions: Vec<(Vec3, f64)> = (0..SHADOW_DIRECTIONS)
        .map(|k| {
            let r = 0.3 * ((k as f64 + 0.5) / SHADOW_DIRECTIONS as f64).sqrt();
            let a = k as f64 * 2.399_963_2;
            let toward = (lamp + x * (r * a.cos()) + y * (r * a.sin())).normalized();
            (toward, toward.z.max(0.0) / SHADOW_DIRECTIONS as f64)
        })
        .collect();
    let unshadowed: f64 = directions.iter().map(|d| d.1).sum();
    let (lo, hi) = points.iter().fold(
        (
            Vec3::new(f64::MAX, f64::MAX, f64::MAX),
            Vec3::new(f64::MIN, f64::MIN, f64::MIN),
        ),
        |(lo, hi), v| {
            (
                Vec3::new(lo.x.min(v.x), lo.y.min(v.y), lo.z.min(v.z)),
                Vec3::new(hi.x.max(v.x), hi.y.max(v.y), hi.z.max(v.z)),
            )
        },
    );
    let center = [(lo.x + hi.x) * 0.5, (lo.y + hi.y) * 0.5];
    let reach = points
        .iter()
        .map(|v| (v.x - center[0]).hypot(v.y - center[1]))
        .fold(0.0, f64::max);
    let stretch = directions
        .iter()
        .filter(|d| d.0.z > 0.02)
        .map(|d| d.0.x.hypot(d.0.y) / d.0.z)
        .fold(0.0, f64::max);
    let half = (reach + (hi.z - floor) * stretch).clamp(0.25, 8.0) * 1.02;
    let cell = 2.0 * half / SHADOW_SIZE as f64;
    let n = SHADOW_SIZE;
    let mut diff = vec![0.0f64; n * (n + 1)];
    for (toward, weight) in &directions {
        if toward.z <= 0.02 || *weight == 0.0 {
            continue;
        }
        let mut hull: Vec<[f64; 2]> = points
            .iter()
            .map(|v| {
                let t = (v.z - floor) / toward.z;
                [v.x - toward.x * t, v.y - toward.y * t]
            })
            .collect();
        hull.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
        let cross = |o: [f64; 2], a: [f64; 2], b: [f64; 2]| {
            (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
        };
        let mut chain: Vec<[f64; 2]> = Vec::with_capacity(hull.len() * 2);
        for pass in 0..2 {
            let start = chain.len();
            let iter: Box<dyn Iterator<Item = &[f64; 2]>> = if pass == 0 {
                Box::new(hull.iter())
            } else {
                Box::new(hull.iter().rev())
            };
            for &p in iter {
                while chain.len() >= start + 2
                    && cross(chain[chain.len() - 2], chain[chain.len() - 1], p) <= 0.0
                {
                    chain.pop();
                }
                chain.push(p);
            }
            chain.pop();
        }
        if chain.len() < 3 {
            continue;
        }
        let shade = weight * (1.0 - SHADOW_TRANSMISSION);
        let y0 = center[1] - half;
        let x0 = center[0] - half;
        for row in 0..n {
            let yc = y0 + (row as f64 + 0.5) * cell;
            let (mut left, mut right) = (f64::MAX, f64::MIN);
            for i in 0..chain.len() {
                let a = chain[i];
                let b = chain[(i + 1) % chain.len()];
                if (a[1] <= yc) != (b[1] <= yc) {
                    let xc = a[0] + (yc - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
                    left = left.min(xc);
                    right = right.max(xc);
                }
            }
            if left > right {
                continue;
            }
            let first = ((left - x0) / cell - 0.5).ceil().max(0.0) as usize;
            let last = ((right - x0) / cell - 0.5).floor();
            if last < 0.0 || first >= n {
                continue;
            }
            let last = (last as usize).min(n - 1);
            if first > last {
                continue;
            }
            diff[row * (n + 1) + first] -= shade;
            diff[row * (n + 1) + last + 1] += shade;
        }
    }
    let mut texels = Vec::with_capacity(n * n);
    for row in 0..n {
        let mut value = unshadowed;
        for column in 0..n {
            value += diff[row * (n + 1) + column];
            texels.push(value as f32);
        }
    }
    let region = [
        center[0] as f32,
        center[1] as f32,
        half as f32,
        unshadowed as f32,
    ];
    let texels = Arc::new(texels);
    cache.insert(0, (key, region, texels.clone()));
    cache.truncate(4);
    (region, texels)
}
pub const MAX_SAMPLES: u32 = 256;
const MAX_PLANES: usize = 2048;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RenderQuality {
    pub resolution_scale: f32,
    pub target_samples: u32,
    pub samples_per_update: u32,
}
impl Default for RenderQuality {
    fn default() -> Self {
        Self {
            resolution_scale: 1.0,
            target_samples: 16,
            samples_per_update: 4,
        }
    }
}
impl RenderQuality {
    pub const FAST: Self = Self {
        resolution_scale: 0.75,
        target_samples: 4,
        samples_per_update: 1,
    };
    pub const FINE: Self = Self {
        resolution_scale: 1.0,
        target_samples: 64,
        samples_per_update: 8,
    };
    pub fn validate(self) -> Result<(), String> {
        if !self.resolution_scale.is_finite()
            || !(0.25..=1.0).contains(&self.resolution_scale)
            || !(1..=MAX_SAMPLES).contains(&self.target_samples)
            || !(1..=32).contains(&self.samples_per_update)
        {
            return Err("Render quality is outside the supported range.".into());
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
pub struct OpticalCamera {
    pub right: Vec3,
    pub up: Vec3,
    pub eye: Vec3,
    pub extent: f64,
    pub zoom: f64,
}

pub fn floats(values: impl IntoIterator<Item = f32>) -> Vec<u8> {
    values.into_iter().flat_map(f32::to_le_bytes).collect()
}

/// One plane record per face: outward normal and offset, in normalized units.
fn plane_records(solid: &Solid, extent: f64) -> Result<Vec<u8>, String> {
    let mut planes = Vec::with_capacity(solid.faces.len() * 16);
    for face in &solid.faces {
        let vertex = face.vertices.first().ok_or("Empty render face.")?;
        let d = face.normal.dot(*vertex) / extent;
        if !face.normal.finite()
            || !d.is_finite()
            || d.abs() > 100.0
            || (face.normal.length() - 1.0).abs() > 1e-5
        {
            return Err("Invalid optical face plane.".into());
        }
        planes.extend(floats([
            face.normal.x as f32,
            face.normal.y as f32,
            face.normal.z as f32,
            d as f32,
        ]));
    }
    Ok(planes)
}

/// Normalized rendering coordinates improve f32 precision without changing mm absorption.
pub fn scene_bytes(
    solid: &Solid,
    camera: OpticalCamera,
    settings: &OpticalSettings,
    size: [u32; 2],
) -> Result<(Vec<u8>, Vec<u8>), String> {
    settings.validate()?;
    if solid.faces.is_empty()
        || solid.faces.len() > MAX_PLANES
        || size.contains(&0)
        || !camera.extent.is_finite()
        || camera.extent <= 0.0
        || !camera.zoom.is_finite()
        || camera.zoom <= 0.0
        || [camera.right, camera.up, camera.eye]
            .iter()
            .any(|v| !v.finite() || (v.length() - 1.0).abs() > 1e-5)
    {
        return Err("Optical preview requires valid bounded geometry and camera inputs.".into());
    }
    let mut planes = plane_records(solid, camera.extent)?;
    let has_frost = solid.faces.iter().any(|face| face.frosted);
    let finish_records = if has_frost {
        solid.faces.len().div_ceil(4)
    } else {
        0
    };
    if has_frost {
        // Keep the original plane records for geometry-only analysis. Append
        // four finish flags per storage vector for the appearance shader.
        for group in solid.faces.chunks(4) {
            let mut finish = [0.0; 4];
            for (slot, face) in finish.iter_mut().zip(group) {
                *slot = f32::from(face.frosted);
            }
            planes.extend(floats(finish));
        }
    }
    let mut params: Vec<u8> = [size[0], size[1], 0, solid.faces.len() as u32]
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect();
    let short = size[0].min(size[1]) as f64;
    let width = size[0] as f64 / short / (0.27 * camera.zoom);
    let height = size[1] as f64 / short / (0.27 * camera.zoom);
    let light = settings.light_direction();
    let absorption = settings.absorption_per_mm();
    let vertices = solid.faces.iter().flat_map(|face| face.vertices.iter());
    let minimum = vertices.clone().fold(
        Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY),
        |a, v| Vec3::new(a.x.min(v.x), a.y.min(v.y), a.z.min(v.z)),
    );
    let maximum = vertices.fold(
        Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY),
        |a, v| Vec3::new(a.x.max(v.x), a.y.max(v.y), a.z.max(v.z)),
    );
    let center = (minimum + maximum) * 0.5 / camera.extent;
    let floor = minimum.z / camera.extent - 0.16;
    // This projected footprint is constant for a scene snapshot. Compute it once
    // in Rust rather than repeating its covariance inverse for every traced ray.
    let stage_height = (center.z - floor).max(0.1);
    let incidence = light.z.max(0.35);
    let horizontal = Vec3::new(light.x, light.y, 0.0);
    let along = if horizontal.length() > 1e-5 {
        horizontal.normalized()
    } else {
        Vec3::new(1.0, 0.0, 0.0)
    };
    let across = Vec3::new(-along.y, along.x, 0.0);
    let pool_center = Vec3::new(
        center.x - light.x * stage_height / incidence,
        center.y - light.y * stage_height / incidence,
        floor,
    );
    let project = |v: Vec3| [v.dot(camera.right), -v.dot(camera.up)];
    let pool_center = project(pool_center);
    let a = project(along * (0.95 / incidence));
    let b = project(across * 0.95);
    let xx = a[0] * a[0] + b[0] * b[0] + 0.0025;
    let yy = a[1] * a[1] + b[1] * b[1] + 0.0064;
    let xy = a[0] * a[1] + b[0] * b[1];
    let determinant = (xx * yy - xy * xy).max(1e-6);
    let power = 0.07 * (settings.light_intensity as f64 / 8.0) * light.z.max(0.0) / 0.819152;
    // The jeweller's bench map switches the backdrop to a lit bench surface,
    // shaded by a shadow baked once per shape. The bench does not use the
    // backplate footprint, so its uniform slots carry the shadow instead:
    // stage holds the region and unshadowed value, stage_params.x the
    // shadow's first record in the plane buffer.
    let bench = settings
        .environment
        .as_ref()
        .is_some_and(|m| m.hash == crate::design_preview::bench_light().hash);
    let bench_floor = minimum.z / camera.extent - 0.02;
    let mut footprint = [
        pool_center[0] as f32,
        pool_center[1] as f32,
        (yy / determinant) as f32,
        (xx / determinant) as f32,
    ];
    let mut footprint_cross = (-2.0 * xy / determinant) as f32;
    if bench {
        let (region, texels) = bench_shadow(solid, camera.extent, light, bench_floor);
        footprint = region;
        footprint_cross = (solid.faces.len() + finish_records) as f32;
        planes.extend(floats(texels.iter().copied()));
    }
    for values in [
        [
            camera.right.x as f32,
            camera.right.y as f32,
            camera.right.z as f32,
            width as f32,
        ],
        [
            camera.up.x as f32,
            camera.up.y as f32,
            camera.up.z as f32,
            height as f32,
        ],
        [
            camera.eye.x as f32,
            camera.eye.y as f32,
            camera.eye.z as f32,
            8.0,
        ],
        [
            settings.ior,
            (camera.extent * MM_PER_UNIT) as f32,
            1.0,
            settings.max_bounces as f32,
        ],
        [absorption[0], absorption[1], absorption[2], 0.0],
        [
            light.x as f32,
            light.y as f32,
            light.z as f32,
            STUDIO_LIGHT_RADIUS_DEGREES.to_radians().cos(),
        ],
        [
            settings.light_color[0],
            settings.light_color[1],
            settings.light_color[2],
            settings.light_intensity,
        ],
        footprint,
        [
            footprint_cross,
            power as f32,
            if bench { 1.0 } else { 0.0 },
            bench_floor as f32,
        ],
    ] {
        params.extend(floats(values));
    }
    let hash = settings.environment.as_ref().map_or(0, |m| m.hash);
    params.extend(
        [
            if hash == 0 { 0 } else { 256 },
            hash as u32,
            (hash >> 32) as u32,
            settings.environment.as_ref().map_or(0, |m| m.mean_packed),
        ]
        .into_iter()
        .flat_map(u32::to_le_bytes),
    );
    let [r, g, b] = settings
        .background_color_srgb
        .map(crate::optics::srgb_to_linear);
    params.extend(floats([r, g, b, 0.]));
    let bg = if settings.dispersion_enabled {
        settings.dispersion_bg
    } else {
        0.
    };
    params.extend(floats([
        bg,
        settings.spectral_bands as f32,
        f32::from(has_frost),
        0.,
    ]));
    let bands = crate::dispersion::bands(settings.spectral_bands);
    for i in 0..crate::dispersion::MAX_BANDS {
        let band = bands.get(i).copied().unwrap_or([589.3, 0., 0., 0.]);
        params.extend(floats([
            crate::dispersion::index(f64::from(settings.ior), f64::from(bg), f64::from(band[0]))
                as f32,
            band[1],
            band[2],
            band[3],
        ]));
    }
    Ok((planes, params))
}

pub struct Target {
    pub texture: wgpu::Texture,
    pub accumulation: wgpu::Buffer,
    pub bind_group: wgpu::BindGroup,
    pub size: [u32; 2],
}

/// Shared by the UI and the real-GPU smoke test; no alternate test shader path.
pub struct Tracer {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub pipeline: wgpu::ComputePipeline,
    pub uniform: wgpu::Buffer,
    pub(crate) planes: wgpu::Buffer,
    map: wgpu::Buffer,
    map_key: AtomicU64,
    ray_tracing: Option<RayTracing>,
}
/// Hardware ray tracing state: a pipeline whose surface lookup uses ray
/// queries, and the acceleration structure of the current stone.
struct RayTracing {
    pipeline: wgpu::ComputePipeline,
    layout: wgpu::BindGroupLayout,
    scene: std::sync::Mutex<Option<RayScene>>,
}
struct RayScene {
    /// Hash of the plane records this structure was built from.
    key: u64,
    bind_group: wgpu::BindGroup,
    _blas: wgpu::Blas,
    _tlas: wgpu::Tlas,
}
fn records_key(records: &[u8]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    records.hash(&mut h);
    h.finish()
}
impl Tracer {
    pub fn new(device: wgpu::Device, queue: wgpu::Queue) -> Self {
        let mut tracer = Self::program(device, queue, SHADER.to_owned(), "main");
        tracer.ray_tracing = tracer.ray_tracing_pipeline();
        tracer
    }
    /// What intersects rays with the stone on this device.
    pub fn acceleration(&self) -> &'static str {
        if self.ray_tracing.is_some() {
            "hardware ray tracing"
        } else {
            "per-facet intersection"
        }
    }
    /// Builds the ray-query variant of the main entry when the device has
    /// hardware ray tracing. Any failure leaves the per-facet loop in use.
    fn ray_tracing_pipeline(&self) -> Option<RayTracing> {
        if !self
            .device
            .features()
            .contains(wgpu::Features::EXPERIMENTAL_RAY_QUERY)
        {
            return None;
        }
        let begin = SHADER.find("// BEGIN SURFACE HIT")?;
        let end = SHADER.find("// END SURFACE HIT")?;
        let source = format!(
            "enable wgpu_ray_query;\n{}{}{}",
            &SHADER[..begin],
            RAY_QUERY_HIT,
            &SHADER[end..]
        );
        let scope = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let shader = self
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("GemCraft dielectric optics, ray queries"),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            });
        let layout = self
            .device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("Stone acceleration structure"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::COMPUTE,
                        ty: wgpu::BindingType::AccelerationStructure {
                            vertex_return: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::COMPUTE,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Storage { read_only: true },
                            has_dynamic_offset: false,
                            min_binding_size: None,
                        },
                        count: None,
                    },
                ],
            });
        let pipeline_layout = self
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("Optical ray query layout"),
                bind_group_layouts: &[Some(&self.pipeline.get_bind_group_layout(0)), Some(&layout)],
                immediate_size: 0,
            });
        let pipeline = self
            .device
            .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("GemCraft optical trace, ray queries"),
                layout: Some(&pipeline_layout),
                module: &shader,
                entry_point: Some("main"),
                compilation_options: Default::default(),
                cache: None,
            });
        if crate::tilt_gpu::block_on(scope.pop()).is_some() {
            return None;
        }
        Some(RayTracing {
            pipeline,
            layout,
            scene: std::sync::Mutex::new(None),
        })
    }
    /// Gives hardware ray tracing the stone's triangles. Call before
    /// dispatching a scene; without it, or for small stones, dispatches use
    /// the per-facet loop. Rebuilds only when the shape changes.
    pub fn set_geometry(&self, solid: &Solid, extent: f64) {
        let Some(rt) = &self.ray_tracing else {
            return;
        };
        if solid.faces.len() < RAY_TRACING_MIN_FACES {
            return;
        }
        let Ok(records) = plane_records(solid, extent) else {
            return;
        };
        let key = records_key(&records);
        let mut scene = rt.scene.lock().unwrap_or_else(|p| p.into_inner());
        if scene.as_ref().is_some_and(|s| s.key == key) {
            return;
        }
        *scene = None;
        let mut vertices: Vec<f32> = vec![];
        let mut indices: Vec<u32> = vec![];
        let mut faces: Vec<u32> = vec![];
        for (index, face) in solid.faces.iter().enumerate() {
            let first = (vertices.len() / 3) as u32;
            for v in &face.vertices {
                vertices.extend([v.x, v.y, v.z].map(|c| (c / extent) as f32));
            }
            for k in 1..face.vertices.len().saturating_sub(1) as u32 {
                indices.extend([first, first + k, first + k + 1]);
                faces.push(index as u32);
            }
        }
        if faces.is_empty() {
            return;
        }
        let device = &self.device;
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Stone triangle vertices"),
            contents: &floats(vertices.iter().copied()),
            usage: wgpu::BufferUsages::BLAS_INPUT,
        });
        let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Stone triangle indices"),
            contents: &indices
                .iter()
                .flat_map(|i| i.to_le_bytes())
                .collect::<Vec<u8>>(),
            usage: wgpu::BufferUsages::BLAS_INPUT,
        });
        let face_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Triangle facets"),
            contents: &faces
                .iter()
                .flat_map(|i| i.to_le_bytes())
                .collect::<Vec<u8>>(),
            usage: wgpu::BufferUsages::STORAGE,
        });
        let size = wgpu::BlasTriangleGeometrySizeDescriptor {
            vertex_format: wgpu::VertexFormat::Float32x3,
            vertex_count: (vertices.len() / 3) as u32,
            index_format: Some(wgpu::IndexFormat::Uint32),
            index_count: Some(indices.len() as u32),
            flags: wgpu::AccelerationStructureGeometryFlags::OPAQUE,
        };
        let blas = device.create_blas(
            &wgpu::CreateBlasDescriptor {
                label: Some("Stone triangles"),
                flags: wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE,
                update_mode: wgpu::AccelerationStructureUpdateMode::Build,
            },
            wgpu::BlasGeometrySizeDescriptors::Triangles {
                descriptors: vec![size.clone()],
            },
        );
        let mut tlas = device.create_tlas(&wgpu::CreateTlasDescriptor {
            label: Some("Stone"),
            max_instances: 1,
            flags: wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE,
            update_mode: wgpu::AccelerationStructureUpdateMode::Build,
        });
        tlas[0] = Some(wgpu::TlasInstance::new(
            &blas,
            [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0],
            0,
            0xFF,
        ));
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("Build stone acceleration structure"),
        });
        encoder.build_acceleration_structures(
            [&wgpu::BlasBuildEntry {
                blas: &blas,
                geometry: wgpu::BlasGeometries::TriangleGeometries(vec![
                    wgpu::BlasTriangleGeometry {
                        size: &size,
                        vertex_buffer: &vertex_buffer,
                        first_vertex: 0,
                        vertex_stride: 12,
                        index_buffer: Some(&index_buffer),
                        first_index: Some(0),
                        transform_buffer: None,
                        transform_buffer_offset: None,
                    },
                ]),
            }],
            [&tlas],
        );
        self.queue.submit([encoder.finish()]);
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Stone acceleration structure"),
            layout: &rt.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: tlas.as_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: face_buffer.as_entire_binding(),
                },
            ],
        });
        if crate::tilt_gpu::block_on(scope.pop()).is_some() {
            return;
        }
        *scene = Some(RayScene {
            key,
            bind_group,
            _blas: blas,
            _tlas: tlas,
        });
    }
    pub fn diagnostic(device: wgpu::Device, queue: wgpu::Queue) -> Self {
        Self::program(
            device,
            queue,
            format!("{SHADER}\n{}", include_str!("tilt.wgsl")),
            "diagnostic_preview",
        )
    }
    fn program(device: wgpu::Device, queue: wgpu::Queue, source: String, entry: &str) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("GemCraft dielectric optics"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let buffer_entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let bindings = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Optical bindings"),
            entries: &[
                buffer_entry(0, wgpu::BufferBindingType::Uniform),
                buffer_entry(1, wgpu::BufferBindingType::Storage { read_only: true }),
                buffer_entry(2, wgpu::BufferBindingType::Storage { read_only: false }),
                buffer_entry(4, wgpu::BufferBindingType::Storage { read_only: true }),
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: wgpu::TextureFormat::Rgba8Unorm,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    count: None,
                },
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Optical pipeline layout"),
            bind_group_layouts: &[Some(&bindings)],
            immediate_size: 0,
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("GemCraft optical trace"),
            layout: Some(&layout),
            module: &shader,
            entry_point: Some(entry),
            compilation_options: Default::default(),
            cache: None,
        });
        let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Optical inputs"),
            contents: &[0; 592],
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let planes = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Convex optical planes"),
            size: ((MAX_PLANES + MAX_PLANES.div_ceil(4)) * 16 + SHADOW_SIZE * SHADOW_SIZE * 4)
                as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let map = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Custom lighting map"),
            size: 256 * 256 * 16,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            device,
            queue,
            pipeline,
            uniform,
            planes,
            map,
            map_key: AtomicU64::new(0),
            ray_tracing: None,
        }
    }
    pub fn target(&self, size: [u32; 2]) -> Target {
        self.target_storage(size, 16)
    }
    pub fn set_environment(&self, settings: &OpticalSettings) {
        let key = settings.environment.as_ref().map_or(0, |m| m.hash);
        if self.map_key.load(Ordering::Acquire) != key {
            if let Some(map) = &settings.environment {
                self.queue.write_buffer(&self.map, 0, &map.buffer());
            }
            self.map_key.store(key, Ordering::Release);
        }
    }
    pub(crate) fn analysis_target(&self, size: [u32; 2]) -> Target {
        self.target_storage(size, 48)
    }
    fn target_storage(&self, size: [u32; 2], bytes_per_pixel: u64) -> Target {
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Optical preview"),
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::STORAGE_BINDING
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let accumulation = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Linear optical accumulation"),
            size: size[0] as u64 * size[1] as u64 * bytes_per_pixel,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let view = texture.create_view(&Default::default());
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Optical scene bindings"),
            layout: &self.pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: self.planes.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: accumulation.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: self.map.as_entire_binding(),
                },
            ],
        });
        Target {
            texture,
            accumulation,
            bind_group,
            size,
        }
    }
    pub fn dispatch(
        &self,
        target: &Target,
        planes: &[u8],
        params: &[u8],
        previous_samples: u32,
    ) -> wgpu::SubmissionIndex {
        self.dispatch_batch(target, planes, params, previous_samples, 1)
    }
    pub fn dispatch_batch(
        &self,
        target: &Target,
        planes: &[u8],
        params: &[u8],
        previous_samples: u32,
        samples: u32,
    ) -> wgpu::SubmissionIndex {
        self.dispatch_rows(
            target,
            planes,
            params,
            previous_samples,
            samples,
            0..target.size[1],
            None,
        )
    }
    /// Traces `samples` more samples for a band of image rows. With a
    /// timestamp query set, writes the pass's start and end times to its
    /// first two queries.
    #[allow(clippy::too_many_arguments)]
    pub fn dispatch_rows(
        &self,
        target: &Target,
        planes: &[u8],
        params: &[u8],
        previous_samples: u32,
        samples: u32,
        rows: std::ops::Range<u32>,
        timestamps: Option<&wgpu::QuerySet>,
    ) -> wgpu::SubmissionIndex {
        assert!((1..=32).contains(&samples));
        assert!(rows.start < rows.end && rows.end <= target.size[1]);
        self.queue.write_buffer(&self.planes, 0, planes);
        let mut params = params.to_vec();
        params[8..12].copy_from_slice(&previous_samples.to_le_bytes());
        params[92..96].copy_from_slice(&(samples as f32).to_le_bytes());
        params[188..192].copy_from_slice(&(rows.start as f32).to_le_bytes());
        self.queue.write_buffer(&self.uniform, 0, &params);
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Optical sample"),
            });
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("Dielectric path tracing"),
                timestamp_writes: timestamps.map(|query_set| wgpu::ComputePassTimestampWrites {
                    query_set,
                    beginning_of_pass_write_index: Some(0),
                    end_of_pass_write_index: Some(1),
                }),
            });
            // Ray queries when the prepared structure matches these planes.
            let faces = u32::from_le_bytes(params[12..16].try_into().unwrap()) as usize;
            let scene = self.ray_tracing.as_ref().and_then(|rt| {
                let guard = rt.scene.lock().unwrap_or_else(|p| p.into_inner());
                let records = planes.get(..faces * 16)?;
                let current = guard.as_ref()?.key == records_key(records);
                current.then(|| (rt, guard.as_ref().unwrap().bind_group.clone()))
            });
            if let Some((rt, bind_group)) = &scene {
                pass.set_pipeline(&rt.pipeline);
                pass.set_bind_group(1, bind_group, &[]);
            } else {
                pass.set_pipeline(&self.pipeline);
            }
            pass.set_bind_group(0, &target.bind_group, &[]);
            pass.dispatch_workgroups(
                target.size[0].div_ceil(8),
                (rows.end - rows.start).div_ceil(8),
                1,
            );
        }
        self.queue.submit([encoder.finish()])
    }
    /// Adds `samples` samples to `target` and waits, one sample per
    /// submission and in bands of rows sized from the measured time, so no
    /// submission approaches the Windows GPU watchdog (about 2 s).
    pub fn render_blocking(
        &self,
        target: &Target,
        planes: &[u8],
        params: &[u8],
        previous_samples: u32,
        samples: u32,
        cancel: &AtomicBool,
    ) -> Result<(), String> {
        let [width, height] = target.size;
        let mut slicer = Slicer::default();
        for sample in previous_samples..previous_samples + samples {
            let mut row = 0;
            while row < height {
                if cancel.load(Ordering::Acquire) {
                    return Err("Cancelled.".into());
                }
                let band = slicer.rows(width, height - row, BLOCKING_BUDGET_MS);
                let start = std::time::Instant::now();
                let index =
                    self.dispatch_rows(target, planes, params, sample, 1, row..row + band, None);
                self.device
                    .poll(wgpu::PollType::Wait {
                        submission_index: Some(index),
                        timeout: Some(std::time::Duration::from_secs(60)),
                    })
                    .map_err(|e| e.to_string())?;
                slicer.record(
                    width as f64 * band as f64,
                    start.elapsed().as_secs_f64() * 1000.0,
                );
                row += band;
            }
        }
        Ok(())
    }
}

/// GPU time per submission for blocking renders (exports): long enough to
/// keep the GPU busy, far below the watchdog.
const BLOCKING_BUDGET_MS: f64 = 150.0;
/// GPU time per frame for the live render, leaving the interface smooth.
const LIVE_BUDGET_MS: f64 = 12.0;
/// Without timestamp queries the cost comes from completion latency, which
/// includes up to a frame of waiting; a larger budget keeps light scenes
/// converging at full speed while heavy ones are still split.
const LATENCY_BUDGET_MS: f64 = 50.0;
/// A band never drops below this many pixels: fewer threads than this leave
/// a large GPU mostly idle (measured: 8-row bands of a 240-pixel-wide image
/// ran 14× slower in total than whole images).
const MIN_BAND_PIXELS: f64 = 262_144.0;

/// Learns the cost of one pixel-sample from measured times, and sizes work
/// to a time budget.
#[derive(Default, Clone, Copy)]
struct Slicer {
    /// Milliseconds per pixel-sample; None until measured.
    cost: Option<f64>,
}
impl Slicer {
    fn record(&mut self, pixel_samples: f64, ms: f64) {
        if pixel_samples <= 0.0 || !ms.is_finite() {
            return;
        }
        let measured = ms.max(0.01) / pixel_samples;
        // Follow increases at once (safety); ease decreases in.
        self.cost = Some(match self.cost {
            Some(c) if measured < c => c * 0.5 + measured * 0.5,
            _ => measured,
        });
    }
    /// Rows for one sample of a band, a multiple of the 8-row workgroup.
    fn rows(&self, width: u32, remaining: u32, budget_ms: f64) -> u32 {
        let width = width.max(1) as f64;
        let floor_rows = (MIN_BAND_PIXELS / width).ceil();
        let rows = match self.cost {
            // Unknown scenes start with one minimum band.
            None => floor_rows,
            Some(c) => (budget_ms / (c * width)).max(floor_rows),
        };
        let rows = ((rows / 8.0).ceil() * 8.0) as u32;
        rows.clamp(1, remaining)
    }
    /// Whole-image samples that fit the budget (at least one).
    fn samples(&self, pixels: f64, budget_ms: f64) -> u32 {
        match self.cost {
            None => 1,
            Some(c) => ((budget_ms / (c * pixels)).floor() as u32).max(1),
        }
    }
}

pub struct GpuPreview {
    state: egui_wgpu::RenderState,
    tracer: Option<Tracer>,
    target: Option<Target>,
    texture_id: Option<egui::TextureId>,
    display: Option<DisplayFrame>,
    key: Vec<u8>,
    pub samples: u32,
    pub resets: u64,
    busy: Arc<AtomicBool>,
    submitted: Option<std::time::Instant>,
    pub last_completion_ms: f64,
    pub quality: RenderQuality,
    pub refresh_pending: bool,
    pub held_frames: u64,
    pub presentations: u64,
    pub diagnostic: Option<crate::tilt::DiagnosticMode>,
    pub head_shadow: f32,
    tracer_mode: Option<crate::tilt::DiagnosticMode>,
    /// Learned cost of the current scene, for sizing each frame's work.
    slicer: Slicer,
    /// First row of the next band while a sample pass is split into bands.
    band_row: u32,
    /// Pixel-samples in flight and whether they finish a sample pass.
    in_flight: Option<(f64, bool)>,
    timing: Option<GpuTiming>,
    /// GPU milliseconds of the last completed dispatch, when measured.
    pub last_gpu_ms: Option<f64>,
}
/// Reads pass start and end times on GPUs with timestamp queries, so work is
/// sized from GPU time rather than frame-paced completion latency.
struct GpuTiming {
    queries: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    read: wgpu::Buffer,
    /// Readback state: 0 waiting, 1 mapped, 2 failed.
    mapped: Arc<std::sync::atomic::AtomicU8>,
    pending: bool,
}
impl GpuTiming {
    fn new(device: &wgpu::Device) -> Option<Self> {
        if !device.features().contains(wgpu::Features::TIMESTAMP_QUERY) {
            return None;
        }
        Some(Self {
            queries: device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("Optical pass time"),
                ty: wgpu::QueryType::Timestamp,
                count: 2,
            }),
            resolve: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Optical pass time resolve"),
                size: 16,
                usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            }),
            read: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Optical pass time readback"),
                size: 16,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            }),
            mapped: Arc::new(std::sync::atomic::AtomicU8::new(0)),
            pending: false,
        })
    }
    /// After the pass: copy its times out and request them.
    fn request(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("Read optical pass time"),
        });
        encoder.resolve_query_set(&self.queries, 0..2, &self.resolve, 0);
        encoder.copy_buffer_to_buffer(&self.resolve, 0, &self.read, 0, 16);
        queue.submit([encoder.finish()]);
        let mapped = self.mapped.clone();
        self.read
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |r| {
                mapped.store(if r.is_ok() { 1 } else { 2 }, Ordering::Release);
            });
        self.pending = true;
    }
    /// The measured milliseconds, once the readback has arrived.
    fn take(&mut self, queue: &wgpu::Queue) -> Option<f64> {
        if !self.pending {
            return None;
        }
        match self.mapped.swap(0, Ordering::AcqRel) {
            0 => return None,
            2 => {
                self.pending = false;
                return None;
            }
            _ => {}
        }
        let ms = self.read.slice(..).get_mapped_range().ok().map(|data| {
            let t0 = u64::from_le_bytes(data[0..8].try_into().unwrap());
            let t1 = u64::from_le_bytes(data[8..16].try_into().unwrap());
            t1.saturating_sub(t0) as f64 * f64::from(queue.get_timestamp_period()) / 1.0e6
        });
        self.read.unmap();
        self.pending = false;
        ms
    }
}
struct DisplayFrame {
    texture: wgpu::Texture,
    size: [u32; 2],
    key: Vec<u8>,
    samples: u32,
}
impl GpuPreview {
    pub fn new(state: egui_wgpu::RenderState) -> Self {
        Self {
            state,
            tracer: None,
            target: None,
            texture_id: None,
            display: None,
            key: vec![],
            samples: 0,
            resets: 0,
            busy: Arc::new(AtomicBool::new(false)),
            submitted: None,
            last_completion_ms: 0.0,
            quality: RenderQuality::default(),
            refresh_pending: true,
            held_frames: 0,
            presentations: 0,
            diagnostic: None,
            head_shadow: 10.,
            tracer_mode: None,
            slicer: Slicer::default(),
            band_row: 0,
            in_flight: None,
            timing: None,
            last_gpu_ms: None,
        }
    }
    pub fn restart(&mut self) {
        self.key.clear();
    }
    pub fn size(&self) -> Option<[u32; 2]> {
        self.target.as_ref().map(|t| t.size)
    }
    pub fn adapter(&self) -> &wgpu::Adapter {
        &self.state.adapter
    }
    pub fn adapters(&self) -> &[wgpu::Adapter] {
        &self.state.available_adapters
    }
    /// The renderer accelerations in use: hardware ray tracing once the
    /// tracer has built its ray-query pipeline, and GPU timing.
    pub fn acceleration(&self) -> String {
        let features = self.state.device.features();
        let ray_tracing = match &self.tracer {
            Some(tracer) => tracer.ray_tracing.is_some(),
            None => features.contains(wgpu::Features::EXPERIMENTAL_RAY_QUERY),
        };
        let mut parts = vec![];
        if ray_tracing {
            parts.push("hardware ray tracing");
        }
        if features.contains(wgpu::Features::TIMESTAMP_QUERY) {
            parts.push("GPU timing");
        }
        if parts.is_empty() {
            "standard compute".into()
        } else {
            parts.join(", ")
        }
    }
    pub fn output_device(&self) -> (wgpu::Device, wgpu::Queue) {
        (self.state.device.clone(), self.state.queue.clone())
    }
    pub fn displayed_samples(&self) -> u32 {
        self.display.as_ref().map_or(0, |d| d.samples)
    }
    fn publish(&mut self) {
        let Some(target) = &self.target else {
            return;
        };
        if self.display.as_ref().is_none_or(|d| d.size != target.size) {
            let texture = self.state.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Completed optical frame"),
                size: wgpu::Extent3d {
                    width: target.size[0],
                    height: target.size[1],
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let view = texture.create_view(&Default::default());
            if let Some(id) = self.texture_id {
                self.state
                    .renderer
                    .write()
                    .update_egui_texture_from_wgpu_texture(
                        &self.state.device,
                        &view,
                        wgpu::FilterMode::Linear,
                        id,
                    );
            } else {
                self.texture_id = Some(self.state.renderer.write().register_native_texture(
                    &self.state.device,
                    &view,
                    wgpu::FilterMode::Linear,
                ));
            }
            self.display = Some(DisplayFrame {
                texture,
                size: target.size,
                key: Vec::new(),
                samples: 0,
            });
        }
        let display = self.display.as_mut().unwrap();
        let mut encoder =
            self.state
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("Publish completed optical frame"),
                });
        encoder.copy_texture_to_texture(
            target.texture.as_image_copy(),
            display.texture.as_image_copy(),
            wgpu::Extent3d {
                width: target.size[0],
                height: target.size[1],
                depth_or_array_layers: 1,
            },
        );
        self.state.queue.submit([encoder.finish()]);
        display.key = self.key.clone();
        display.samples = self.samples;
        self.presentations += 1;
    }
    pub fn cached(&self, ui: &egui::Ui, rect: egui::Rect) {
        if let (Some(id), Some(size)) = (self.texture_id, self.display.as_ref().map(|d| d.size)) {
            let fit = (rect.width() / size[0] as f32).min(rect.height() / size[1] as f32);
            let fitted = egui::Rect::from_center_size(
                rect.center(),
                egui::vec2(size[0] as f32 * fit, size[1] as f32 * fit),
            );
            ui.painter_at(rect).image(
                id,
                fitted,
                egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        }
    }
    pub fn paint(
        &mut self,
        ui: &mut egui::Ui,
        rect: egui::Rect,
        solid: &Solid,
        camera: OpticalCamera,
        settings: &OpticalSettings,
    ) -> Result<(), String> {
        self.quality.validate()?;
        self.state
            .device
            .poll(wgpu::PollType::Poll)
            .map_err(|e| e.to_string())?;
        let ready = !self.busy.load(Ordering::Acquire);
        if ready && let Some(start) = self.submitted.take() {
            self.last_completion_ms = start.elapsed().as_secs_f64() * 1000.0;
            // GPU time when the device can measure it; otherwise completion
            // latency, which overstates it by up to a frame.
            let gpu_ms = self.timing.as_mut().and_then(|t| t.take(&self.state.queue));
            self.last_gpu_ms = gpu_ms;
            if let Some((pixel_samples, finishes_pass)) = self.in_flight.take() {
                self.slicer
                    .record(pixel_samples, gpu_ms.unwrap_or(self.last_completion_ms));
                // A sample split into bands is shown only once complete.
                if finishes_pass {
                    self.publish();
                }
            }
        }
        // A readback still mapping blocks the next copy into it; wait for it.
        let timing_busy = self.timing.as_ref().is_some_and(|t| t.pending);
        if let Some(t) = self.timing.as_mut()
            && t.pending
            && ready
        {
            let _ = t.take(&self.state.queue);
        }
        // Bound allocation by actual device limits; retain aspect ratio on large displays.
        let limits = self.state.device.limits();
        let max_pixels = (limits.max_storage_buffer_binding_size / 16).min(8_000_000);
        let desired = [
            (rect.width() * ui.ctx().pixels_per_point() * self.quality.resolution_scale).max(1.0)
                as u32,
            (rect.height() * ui.ctx().pixels_per_point() * self.quality.resolution_scale).max(1.0)
                as u32,
        ];
        let scale = (max_pixels as f64 / (desired[0] as f64 * desired[1] as f64))
            .sqrt()
            .min(1.0)
            .min(limits.max_texture_dimension_2d as f64 / desired[0].max(desired[1]) as f64);
        let size = [
            (desired[0] as f64 * scale).max(1.0) as u32,
            (desired[1] as f64 * scale).max(1.0) as u32,
        ];
        let (planes, mut params) = scene_bytes(solid, camera, settings, size)?;
        if let Some(mode) = self.diagnostic {
            if !self.head_shadow.is_finite() || !(0.0..=30.0).contains(&self.head_shadow) {
                return Err("Diagnostic observer angle is out of bounds.".into());
            }
            params[152..156].copy_from_slice(&(mode.code() as f32).to_le_bytes());
            params[156..160].copy_from_slice(
                &(if self.head_shadow == 0. {
                    2.0
                } else {
                    self.head_shadow.to_radians().cos()
                })
                .to_le_bytes(),
            );
        }
        let mut key = planes.clone();
        key.extend(&params);
        key.push(self.diagnostic.map_or(0, |m| m.code() as u8 + 1));
        let changed = key != self.key;
        self.refresh_pending = self.display.as_ref().is_none_or(|d| d.key != key);
        if changed {
            if ready {
                if self.key.get(..planes.len()) != Some(&planes[..]) {
                    // A new shape can cost very differently: measure again.
                    self.slicer = Slicer::default();
                }
                self.key = key;
                self.resets += 1;
                self.samples = 0;
                self.band_row = 0;
                if self.tracer_mode != self.diagnostic {
                    self.tracer = None;
                    self.target = None;
                    self.tracer_mode = self.diagnostic;
                }
                if self.tracer.is_none() {
                    self.tracer = Some(if self.diagnostic.is_some() {
                        Tracer::diagnostic(self.state.device.clone(), self.state.queue.clone())
                    } else {
                        Tracer::new(self.state.device.clone(), self.state.queue.clone())
                    });
                }
                if self.target.as_ref().is_none_or(|t| t.size != size) {
                    let target = self.tracer.as_ref().unwrap().target(size);
                    self.target = Some(target);
                }
            } else {
                self.held_frames += 1;
            }
        }
        let timing_ready = !timing_busy || self.timing.as_ref().is_none_or(|t| !t.pending);
        if ready && timing_ready && self.samples < self.quality.target_samples {
            let tracer = self.tracer.as_ref().unwrap();
            tracer.set_environment(settings);
            tracer.set_geometry(solid, camera.extent);
            if self.timing.is_none() {
                self.timing = GpuTiming::new(&self.state.device);
            }
            let [width, height] = self.target.as_ref().unwrap().size;
            let pixels = width as f64 * height as f64;
            let budget = if self.timing.is_some() {
                LIVE_BUDGET_MS
            } else {
                LATENCY_BUDGET_MS
            };
            // Each frame gets about `budget` of GPU work: several whole
            // samples for light scenes, or one band of rows for heavy ones.
            let rows = if self.band_row == 0
                && self.slicer.cost.is_some_and(|c| c * pixels <= budget)
                || pixels <= MIN_BAND_PIXELS
            {
                height
            } else {
                self.slicer.rows(width, height - self.band_row, budget)
            };
            let batch = if self.samples == 0 || rows < height {
                1
            } else {
                self.slicer
                    .samples(pixels, budget)
                    .min(self.quality.samples_per_update)
                    .min(self.quality.target_samples - self.samples)
            };
            let band = self.band_row..(self.band_row + rows).min(height);
            let finishes_pass = band.end == height;
            tracer.dispatch_rows(
                self.target.as_ref().unwrap(),
                &planes,
                &params,
                self.samples,
                batch,
                band.clone(),
                self.timing.as_ref().map(|t| &t.queries),
            );
            if let Some(t) = self.timing.as_mut() {
                t.request(&self.state.device, &self.state.queue);
            }
            self.in_flight = Some((
                width as f64 * (band.end - band.start) as f64 * batch as f64,
                finishes_pass,
            ));
            if finishes_pass {
                self.samples += batch;
                self.band_row = 0;
            } else {
                self.band_row = band.end;
            }
            self.busy.store(true, Ordering::Release);
            let busy = self.busy.clone();
            let ctx = ui.ctx().clone();
            self.state.queue.on_submitted_work_done(move || {
                busy.store(false, Ordering::Release);
                ctx.request_repaint();
            });
            self.submitted = Some(std::time::Instant::now());
        }
        self.cached(ui, rect);
        if self.samples < self.quality.target_samples || !ready {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(8));
        }
        Ok(())
    }
}
impl Drop for GpuPreview {
    fn drop(&mut self) {
        if let Some(id) = self.texture_id {
            self.state.renderer.write().free_texture(&id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn render_key_tracks_optical_inputs_geometry_and_physical_scale() {
        let solid = Solid::cube();
        let settings = OpticalSettings::default();
        let camera = OpticalCamera {
            right: Vec3::new(1.0, 0.0, 0.0),
            up: Vec3::new(0.0, 1.0, 0.0),
            eye: Vec3::new(0.0, 0.0, 1.0),
            extent: 1.0,
            zoom: 1.0,
        };
        let key = scene_bytes(&solid, camera, &settings, [1280, 720]).unwrap();
        assert_eq!(key.1.len(), 592);
        for changed in [
            OpticalSettings {
                ior: 2.42,
                ..settings.clone()
            },
            OpticalSettings {
                stone_color_srgb: [64, 255, 255],
                ..settings.clone()
            },
            OpticalSettings {
                light_azimuth: 60.0,
                ..settings.clone()
            },
            OpticalSettings {
                light_intensity: 16.0,
                ..settings.clone()
            },
            OpticalSettings {
                max_bounces: 128,
                ..settings.clone()
            },
        ] {
            assert_ne!(
                scene_bytes(&solid, camera, &changed, [1280, 720]).unwrap(),
                key
            );
        }
        assert_ne!(
            scene_bytes(
                &solid,
                OpticalCamera {
                    extent: 2.0,
                    ..camera
                },
                &settings,
                [1280, 720]
            )
            .unwrap(),
            key
        );
        assert_ne!(
            scene_bytes(
                &solid,
                OpticalCamera {
                    zoom: 2.0,
                    ..camera
                },
                &settings,
                [1280, 720]
            )
            .unwrap(),
            key
        );
        assert_ne!(
            scene_bytes(&solid, camera, &settings, [5120, 1440]).unwrap(),
            key
        );
        let mut changed = solid.clone();
        changed.faces[0].vertices[0].x += 0.1;
        assert_ne!(
            scene_bytes(&changed, camera, &settings, [1280, 720]).unwrap(),
            key
        );
        assert_eq!(solid, Solid::cube());
    }
}
