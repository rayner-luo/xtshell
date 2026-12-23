#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod cpu_renderer;
mod mcp;
mod software;

use std::path::PathBuf;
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

fn startup_data_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("XTSHELL_DATA_DIR") {
        if !dir.trim().is_empty() {
            return PathBuf::from(dir);
        }
    }
    let base = if cfg!(target_os = "windows") {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|home| PathBuf::from(home).join("Library/Application Support"))
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))
    };
    base.unwrap_or_else(std::env::temp_dir).join("com.rayner.xtshell")
}

/// On Windows, eframe/wgpu defaults to enabling DX12 + Vulkan (+ GL) and
/// lets wgpu pick an adapter. Some graphics drivers crash while initializing
/// the Vulkan adapter (known Intel/AMD driver issue), before the app can even
/// show a window. Restrict the default to DX12 — the backend Windows is
/// designed around — and keep `WGPU_BACKEND` as an explicit escape hatch
/// (`WGPU_BACKEND=gl` can be used for diagnostics/fallback).
fn make_options(backends: Option<eframe::wgpu::Backends>) -> eframe::NativeOptions {
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1100.0, 720.0])
        .with_min_inner_size([680.0, 420.0]);
    if let Some(icon) = load_icon() {
        viewport = viewport.with_icon(icon);
    }
    #[allow(unused_mut)]
    let mut options = eframe::NativeOptions {
        viewport,
        // RDP needs raw Ctrl+C/X/V events so the remote session receives them
        // (including file clipboard paste). The app re-synthesizes the usual
        // egui clipbd events for local widgets in XtShellApp::ui.
        clipboard_shortcuts: false,
        ..Default::default()
    };
    #[cfg(target_os = "windows")]
    if std::env::var_os("WGPU_BACKEND").is_none() {
        if let Some(backends) = backends {
            if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) =
                &mut options.wgpu_options.wgpu_setup
            {
                setup.instance_descriptor.backends = backends;
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = backends;
    options
}

fn primary_backends() -> Option<eframe::wgpu::Backends> {
    #[cfg(target_os = "windows")]
    {
        Some(eframe::wgpu::Backends::DX12)
    }
    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

fn software_requested() -> bool {
    let mut args = std::env::args().skip(1);
    while let Some(argument) = args.next() {
        match argument.as_str() {
            "--software" | "--cpu" => return true,
            "--renderer" => {
                if let Some(value) = args.next() {
                    if matches!(value.as_str(), "software" | "cpu" | "soft") {
                        return true;
                    }
                }
            }
            _ => {
                if let Some(value) = argument.strip_prefix("--renderer=") {
                    if matches!(value, "software" | "cpu" | "soft") {
                        return true;
                    }
                }
            }
        }
    }
    std::env::var("XTSHELL_RENDERER").is_ok_and(|value| {
        matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "software" | "cpu" | "soft"
        )
    })
}

fn run_native(backends: Option<eframe::wgpu::Backends>) -> Result<(), String> {
    let title = std::env::var("XTSHELL_TITLE").unwrap_or_else(|_| "xtshell 2.0".to_string());
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        eframe::run_native(
            &title,
            make_options(backends),
            Box::new(|cc| Ok(Box::new(app::XtShellApp::new(cc)))),
        )
    }));
    match result {
        Ok(Ok(())) => Ok(()),
        Ok(Err(err)) => Err(format!("{err}")),
        Err(_) => Err("启动时发生 panic（详见日志）".to_string()),
    }
}

fn show_startup_error(message: &str) {
    if std::env::var_os("XTSHELL_NO_STARTUP_DIALOG").is_some() {
        return;
    }
    let _ = rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title("xtshell 启动失败")
        .set_description(message)
        .show();
}

fn main() -> Result<(), String> {
    env_logger::init();
    let data_dir = startup_data_dir();
    let _ = std::fs::create_dir_all(&data_dir);
    xtshell_core::applog::init(&data_dir);
    xtshell_core::applog::info(&format!(
        "启动 xtshell {} (WGPU_BACKEND={})",
        env!("CARGO_PKG_VERSION"),
        std::env::var("WGPU_BACKEND").unwrap_or_else(|_| "(default DX12)".into())
    ));
    std::panic::set_hook(Box::new(|info| {
        xtshell_core::applog::error(&format!("panic: {info}"));
        eprintln!("{info}");
    }));

    if software_requested() {
        xtshell_core::applog::info("使用 CPU 软件渲染模式启动");
        return match software::run_software() {
            Ok(()) => Ok(()),
            Err(error) => {
                xtshell_core::applog::error(&format!("软件渲染启动失败: {error}"));
                let log_path = xtshell_core::applog::path()
                    .map(|path| path.display().to_string())
                    .unwrap_or_default();
                show_startup_error(&format!(
                    "xtshell 软件渲染启动失败。\n\n{error}\n\n详细信息已写入：\n{log_path}"
                ));
                Err(error)
            }
        };
    }

    let first = run_native(primary_backends());
    match first {
        Ok(()) => Ok(()),
        Err(first_err) => {
            xtshell_core::applog::error(&format!("主渲染后端启动失败: {first_err}"));
            xtshell_core::applog::info("主渲染后端不可用，尝试在新进程中启动 CPU 软件渲染回退");
            match software::relaunch_software() {
                Ok(()) => Ok(()),
                Err(fallback_err) => {
                    xtshell_core::applog::error(&format!("软件渲染回退启动失败: {fallback_err}"));
                    let log_path = xtshell_core::applog::path()
                        .map(|path| path.display().to_string())
                        .unwrap_or_default();
                    show_startup_error(&format!(
                        "xtshell 启动失败。\n\n主渲染后端: {first_err}\n软件渲染回退: {fallback_err}\n\n详细信息已写入：\n{log_path}"
                    ));
                    Err(fallback_err)
                }
            }
        }
    }
}
