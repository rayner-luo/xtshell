#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod mcp;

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
/// designed around — and keep `WGPU_BACKEND` as an explicit escape hatch.
fn make_options(
    backends: Option<eframe::wgpu::Backends>,
    renderer: eframe::Renderer,
) -> eframe::NativeOptions {
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1100.0, 720.0])
        .with_min_inner_size([680.0, 420.0]);
    if let Some(icon) = load_icon() {
        viewport = viewport.with_icon(icon);
    }
    #[allow(unused_mut)]
    let mut options = eframe::NativeOptions {
        viewport,
        renderer,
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

fn configure_software_gl() {
    #[cfg(target_os = "windows")]
    {
        // When Mesa's opengl32.dll is shipped next to the exe, force its
        // llvmpipe CPU driver so WGL works in RDP/GPU-less sessions.
        if std::env::var_os("GALLIUM_DRIVER").is_none() {
            std::env::set_var("GALLIUM_DRIVER", "llvmpipe");
        }
        if std::env::var_os("LIBGL_ALWAYS_SOFTWARE").is_none() {
            std::env::set_var("LIBGL_ALWAYS_SOFTWARE", "1");
        }
    }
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

fn run_native(
    backends: Option<eframe::wgpu::Backends>,
    renderer: eframe::Renderer,
) -> Result<(), String> {
    let title = std::env::var("XTSHELL_TITLE").unwrap_or_else(|_| "xtshell 2.0".to_string());
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        eframe::run_native(
            &title,
            make_options(backends, renderer),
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

fn log_path_string() -> String {
    xtshell_core::applog::path()
        .map(|path| path.display().to_string())
        .unwrap_or_default()
}

fn main() -> Result<(), String> {
    env_logger::init();
    let data_dir = startup_data_dir();
    let _ = std::fs::create_dir_all(&data_dir);
    xtshell_core::applog::init(&data_dir);
    xtshell_core::applog::info(&format!(
        "启动 xtshell {} (WGPU_BACKEND={}, XTSHELL_RENDERER={})",
        env!("CARGO_PKG_VERSION"),
        std::env::var("WGPU_BACKEND").unwrap_or_else(|_| "(default DX12)".into()),
        std::env::var("XTSHELL_RENDERER").unwrap_or_else(|_| "(default wgpu)".into())
    ));
    std::panic::set_hook(Box::new(|info| {
        xtshell_core::applog::error(&format!("panic: {info}"));
        eprintln!("{info}");
    }));

    if std::env::var("XTSHELL_RENDERER").ok().as_deref() == Some("glow") {
        configure_software_gl();
        xtshell_core::applog::info("按 XTSHELL_RENDERER 强制使用 Glow OpenGL 渲染器");
        return match run_native(None, eframe::Renderer::Glow) {
            Ok(()) => Ok(()),
            Err(err) => {
                xtshell_core::applog::error(&format!("Glow 渲染器启动失败: {err}"));
                show_startup_error(&format!(
                    "xtshell 启动失败。\n\nGlow OpenGL 渲染器: {err}\n\n详细信息已写入：\n{}",
                    log_path_string()
                ));
                Err(err)
            }
        };
    }

    let first = run_native(primary_backends(), eframe::Renderer::Wgpu);
    match first {
        Ok(()) => Ok(()),
        Err(first_err) => {
            xtshell_core::applog::error(&format!("主渲染后端启动失败: {first_err}"));
            #[cfg(target_os = "windows")]
            if std::env::var_os("WGPU_BACKEND").is_none() {
                configure_software_gl();
                xtshell_core::applog::info("尝试回退到 OpenGL (wgpu GL backend)");
                match run_native(Some(eframe::wgpu::Backends::GL), eframe::Renderer::Wgpu) {
                    Ok(()) => return Ok(()),
                    Err(gl_err) => {
                        xtshell_core::applog::error(&format!("OpenGL 回退启动失败: {gl_err}"));
                        xtshell_core::applog::info(
                            "尝试回退到 Glow OpenGL 渲染器（可使用随程序提供的软件 OpenGL）",
                        );
                        match run_native(None, eframe::Renderer::Glow) {
                            Ok(()) => return Ok(()),
                            Err(glow_err) => {
                                xtshell_core::applog::error(&format!(
                                    "Glow 回退启动失败: {glow_err}"
                                ));
                                show_startup_error(&format!(
                                    "xtshell 启动失败。\n\n主渲染后端（DirectX 12）: {first_err}\n回退后端（wgpu OpenGL）: {gl_err}\n回退后端（Glow OpenGL）: {glow_err}\n\n详细信息已写入：\n{}",
                                    log_path_string()
                                ));
                                return Err(glow_err);
                            }
                        }
                    }
                }
            }
            show_startup_error(&format!(
                "xtshell 启动失败。\n\n{first_err}\n\n详细信息已写入：\n{}",
                log_path_string()
            ));
            Err(first_err)
        }
    }
}