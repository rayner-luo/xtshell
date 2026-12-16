mod app;
mod mcp;

fn main() -> eframe::Result {
    env_logger::init();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1100.0, 720.0])
            .with_min_inner_size([680.0, 420.0]),
        ..Default::default()
    };
    let title = std::env::var("XTSHELL_TITLE").unwrap_or_else(|_| "xtshell 2.0".to_string());
    eframe::run_native(
        &title,
        options,
        Box::new(|cc| Ok(Box::new(app::XtShellApp::new(cc)))),
    )
}
