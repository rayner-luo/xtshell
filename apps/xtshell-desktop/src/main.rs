#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod mcp;

use std::sync::Arc;

fn load_icon() -> Option<Arc<egui::IconData>> {
    let bytes = include_bytes!("../../../src-tauri/icons/icon.png");
    let image = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
        .ok()?
        .into_rgba8();
    let (width, height) = image.dimensions();
    Some(Arc::new(egui::IconData {
        rgba: image.into_raw(),
        width,
        height,
    }))
}

/// On Windows, eframe/wgpu defaults to enabling DX12 + Vulkan (+ GL) and
/// lets wgpu pick an adapter. Some graphics drivers crash while initializing
/// the Vulkan adapter (known Intel/AMD driver issue), before the app can even
/// show a window. Restrict the default to DX12 — the backend Windows is
/// designed around — and keep `WGPU_BACKEND` as an explicit escape hatch
/// (`WGPU_BACKEND=gl` can be used for diagnostics/fallback).
fn apply_windows_backend_default(options: &mut eframe::NativeOptions) {
    #[cfg(not(target_os = "windows"))]
    let _ = options;

    #[cfg(target_os = "windows")]
    {
        if std::env::var_os("WGPU_BACKEND").is_none() {
            if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) =
                &mut options.wgpu_options.wgpu_setup
            {
                setup.instance_descriptor.backends = eframe::wgpu::Backends::DX12;
            }
        }
    }
}

fn main() -> eframe::Result {
    env_logger::init();
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1100.0, 720.0])
        .with_min_inner_size([680.0, 420.0]);
    if let Some(icon) = load_icon() {
        viewport = viewport.with_icon(icon);
    }
    let mut options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    apply_windows_backend_default(&mut options);
    let title = std::env::var("XTSHELL_TITLE").unwrap_or_else(|_| "xtshell 2.0".to_string());
    eframe::run_native(
        &title,
        options,
        Box::new(|cc| Ok(Box::new(app::XtShellApp::new(cc)))),
    )
}
