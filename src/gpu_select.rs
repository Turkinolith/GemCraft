//! Graphics processor choice for the whole app (interface and gem render).
//!
//! The default follows the operating system: on Windows, DXGI lists the GPU
//! Windows uses by default first, so the first Direct3D 12 hardware adapter
//! names it. A user override names a GPU instead. Either way, the Vulkan
//! adapter for that GPU is preferred, then Direct3D 12, and every optional
//! feature the renderer can use is requested when the adapter supports it.
use eframe::wgpu;

/// Optional adapter features the optical renderer uses when they are present.
pub const OPTIONAL_FEATURES: wgpu::Features =
    wgpu::Features::TIMESTAMP_QUERY.union(wgpu::Features::EXPERIMENTAL_RAY_QUERY);

fn hardware(adapter: &wgpu::Adapter) -> bool {
    let info = adapter.get_info();
    info.device_type != wgpu::DeviceType::Cpu && info.backend != wgpu::Backend::Gl
}

/// The name of the GPU the operating system uses by default.
pub fn system_default(adapters: &[wgpu::Adapter]) -> Option<String> {
    adapters
        .iter()
        .find(|a| hardware(a) && a.get_info().backend == wgpu::Backend::Dx12)
        .or_else(|| {
            adapters
                .iter()
                .find(|a| hardware(a) && a.get_info().device_type == wgpu::DeviceType::DiscreteGpu)
        })
        .or_else(|| adapters.iter().find(|a| hardware(a)))
        .or_else(|| adapters.first())
        .map(|a| a.get_info().name)
}

/// Distinct hardware GPU names, the system default first.
pub fn names(adapters: &[wgpu::Adapter]) -> Vec<String> {
    let mut names: Vec<String> = system_default(adapters).into_iter().collect();
    let mut ordered: Vec<&wgpu::Adapter> = adapters.iter().filter(|a| hardware(a)).collect();
    ordered.sort_by_key(|a| a.get_info().backend != wgpu::Backend::Dx12);
    for adapter in ordered {
        let name = adapter.get_info().name;
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

fn backend_rank(backend: wgpu::Backend) -> u8 {
    match backend {
        wgpu::Backend::Vulkan => 0,
        wgpu::Backend::Dx12 => 1,
        wgpu::Backend::Metal => 2,
        _ => 3,
    }
}

/// The adapter for `preferred` (a GPU name), or for the system default when it
/// is empty or no longer present. `usable` filters out adapters that cannot
/// present to the window.
pub fn choose(
    adapters: &[wgpu::Adapter],
    preferred: &str,
    usable: impl Fn(&wgpu::Adapter) -> bool,
) -> Option<wgpu::Adapter> {
    let usable: Vec<&wgpu::Adapter> = adapters.iter().filter(|a| usable(a)).collect();
    let present = |name: &str| usable.iter().any(|a| a.get_info().name == name);
    let target = if !preferred.is_empty() && present(preferred) {
        Some(preferred.to_owned())
    } else {
        system_default(adapters).filter(|name| present(name))
    };
    let mut candidates: Vec<&&wgpu::Adapter> = usable
        .iter()
        .filter(|a| target.as_ref().is_none_or(|t| &a.get_info().name == t))
        .collect();
    candidates.sort_by_key(|a| {
        let info = a.get_info();
        (
            !hardware(a),
            backend_rank(info.backend),
            // Prefer the adapter exposing the most of the optional features.
            u8::from(!a.features().contains(OPTIONAL_FEATURES)),
        )
    });
    candidates.first().map(|a| (**a).clone())
}

/// A device request with every optional feature the adapter supports.
pub fn device_descriptor(
    adapter: &wgpu::Adapter,
    label: &'static str,
) -> wgpu::DeviceDescriptor<'static> {
    let features = adapter.features() & OPTIONAL_FEATURES;
    let base = if adapter.get_info().backend == wgpu::Backend::Gl {
        wgpu::Limits::downlevel_webgl2_defaults()
    } else {
        wgpu::Limits::default()
    };
    let mut limits = wgpu::Limits {
        max_texture_dimension_2d: 8192,
        ..base
    };
    if features.contains(wgpu::Features::EXPERIMENTAL_RAY_QUERY) {
        limits = limits.using_acceleration_structure_values(adapter.limits());
    }
    wgpu::DeviceDescriptor {
        label: Some(label),
        required_features: features,
        required_limits: limits,
        experimental_features: if features.contains(wgpu::Features::EXPERIMENTAL_RAY_QUERY) {
            // SAFETY: ray queries are only used for closest-hit lookups against
            // one triangle mesh built and validated by `optical_gpu`; every
            // result is checked and falls back to the plane intersection.
            unsafe { wgpu::ExperimentalFeatures::enabled() }
        } else {
            wgpu::ExperimentalFeatures::disabled()
        },
        ..Default::default()
    }
}

/// A short description of the device's renderer accelerations.
pub fn accelerations(device: &wgpu::Device) -> String {
    let features = device.features();
    let mut parts = vec![];
    if features.contains(wgpu::Features::EXPERIMENTAL_RAY_QUERY) {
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
