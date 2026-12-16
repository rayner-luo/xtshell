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

fn main() -> eframe::Result {
    env_logger::init();
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1100.0, 720.0])
        .with_min_inner_size([680.0, 420.0]);
    if let Some(icon) = load_icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    let title = std::env::var("XTSHELL_TITLE").unwrap_or_else(|_| "xtshell 2.0".to_string());
    eframe::run_native(
        &title,
        options,
        Box::new(|cc| Ok(Box::new(app::XtShellApp::new(cc)))),
    )
}
