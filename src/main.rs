#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod app;
mod assets_ui;
mod auto_optimizer_ui;
mod bench_server;
mod bench_ui;
mod camera;
mod controls;
mod cutting_assistant_ui;
mod datavue_ui;
mod depth_slider;
mod design_library_ui;
mod exports_ui;
mod help_ui;
mod index_dial;
mod index_gear;
mod light_gizmo;
mod light_path_ui;
mod material_ui;
mod optical_ui;
mod optimizer_ready_ui;
mod optimizer_ui;
mod outputs_ui;
mod paths;
mod pointer_drag;
mod printing_ui;
mod qr;
mod range_bar;
mod size_yield_ui;
mod terms;
#[cfg(test)]
mod test_viewport;
mod theme;
mod tilt_ui;
mod viewport;
use eframe::egui;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(format!("GemCraft {}", app::BUILD))
            .with_inner_size([1264.0, 680.0])
            .with_min_inner_size([960.0, 560.0])
            .with_icon(icon()),
        renderer: eframe::Renderer::Wgpu,
        wgpu_options: gpu_options(),
        persist_window: false,
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "GemCraft",
        options,
        Box::new(|cc| Ok(Box::new(app::GemCraft::new(cc)))),
    )
}
/// Runs the interface and gem render on the graphics processor chosen in
/// Render settings (saved in preferences), or on the system default GPU.
fn gpu_options() -> eframe::egui_wgpu::WgpuConfiguration {
    use eframe::egui_wgpu::{WgpuSetup, WgpuSetupCreateNew};
    use std::sync::Arc;
    let preferred = app::preferences_dir()
        .and_then(|dir| {
            gemcraft::workspace_data::Preferences::load(&dir.join("preferences.json")).ok()
        })
        .map(|p| p.render_gpu)
        .unwrap_or_default();
    let mut setup = WgpuSetupCreateNew::without_display_handle();
    setup.native_adapter_selector = Some(Arc::new(move |adapters, surface| {
        gemcraft::gpu_select::choose(adapters, &preferred, |a| {
            surface.is_none_or(|s| a.is_surface_supported(s))
        })
        .ok_or_else(|| "No graphics processor can show the GemCraft window.".to_owned())
    }));
    setup.device_descriptor =
        Arc::new(|adapter| gemcraft::gpu_select::device_descriptor(adapter, "GemCraft device"));
    eframe::egui_wgpu::WgpuConfiguration {
        wgpu_setup: WgpuSetup::CreateNew(setup),
        // eframe's own default surface setting.
        ..eframe::egui_wgpu::WgpuConfiguration::default()
            .with_surface_config(eframe::egui_wgpu::SurfaceConfig::LOW_LATENCY)
    }
}
fn icon() -> egui::IconData {
    let size = 64;
    let mut rgba = vec![0u8; size * size * 4];
    for y in 0..size {
        for x in 0..size {
            let fx = x as f32 - 31.5;
            let fy = y as f32 - 27.0;
            let inside = if fy < 0.0 {
                fy >= -17.0 && fx.abs() < 26.0 + fy * 0.5
            } else {
                fy < 29.0 && fx.abs() < 26.0 * (1.0 - fy / 29.0)
            };
            let i = (y * size + x) * 4;
            let c = if inside {
                if fx > 0.0 {
                    [71, 174, 164, 255]
                } else {
                    [116, 231, 210, 255]
                }
            } else {
                [18, 25, 34, 255]
            };
            rgba[i..i + 4].copy_from_slice(&c);
        }
    }
    egui::IconData {
        rgba,
        width: size as u32,
        height: size as u32,
    }
}
