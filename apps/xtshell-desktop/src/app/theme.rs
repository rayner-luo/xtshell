use super::*;

/// Shared height of the sidebar tab strip and terminal tab bar so their bottom dividers align.
pub(super) const TAB_BAR_HEIGHT: f32 = 28.0;

/// 1.0-style toolbar icons (SVG paths rendered to white/alpha PNGs, tinted at draw time).
#[derive(Clone)]
pub(super) struct ToolbarIcons {
    pub add: egui::TextureHandle,
    pub disconnect: egui::TextureHandle,
    pub reconnect: egui::TextureHandle,
    pub font: egui::TextureHandle,
    pub encoding: egui::TextureHandle,
    pub copy: egui::TextureHandle,
    pub paste: egui::TextureHandle,
    pub sftp: egui::TextureHandle,
    pub mcp: egui::TextureHandle,
    pub diagnostic: egui::TextureHandle,
    pub log: egui::TextureHandle,
    pub exit: egui::TextureHandle,
    pub about: egui::TextureHandle,
    pub palette: egui::TextureHandle,
    pub theme: egui::TextureHandle,
    pub forward: egui::TextureHandle,
    pub language: egui::TextureHandle,
    /// 1.0 `FolderIcon` (outline folder SVG), tinted at draw time.
    pub folder: egui::TextureHandle,
}

impl ToolbarIcons {
    pub(super) fn load(ctx: &egui::Context) -> Self {
        fn load_icon(ctx: &egui::Context, name: &str, bytes: &[u8]) -> egui::TextureHandle {
            let rgba = image::load_from_memory(bytes)
                .expect("decode toolbar icon")
                .to_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];
            let color = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
            ctx.load_texture(name, color, egui::TextureOptions::LINEAR)
        }
        Self {
            add: load_icon(ctx, "toolbar-add", include_bytes!("toolbar_icons/add.png")),
            disconnect: load_icon(
                ctx,
                "toolbar-disconnect",
                include_bytes!("toolbar_icons/disconnect.png"),
            ),
            reconnect: load_icon(
                ctx,
                "toolbar-reconnect",
                include_bytes!("toolbar_icons/reconnect.png"),
            ),
            font: load_icon(ctx, "toolbar-font", include_bytes!("toolbar_icons/font.png")),
            encoding: load_icon(
                ctx,
                "toolbar-encoding",
                include_bytes!("toolbar_icons/encoding.png"),
            ),
            copy: load_icon(ctx, "toolbar-copy", include_bytes!("toolbar_icons/copy.png")),
            paste: load_icon(
                ctx,
                "toolbar-paste",
                include_bytes!("toolbar_icons/paste.png"),
            ),
            sftp: load_icon(ctx, "toolbar-sftp", include_bytes!("toolbar_icons/sftp.png")),
            mcp: load_icon(ctx, "toolbar-mcp", include_bytes!("toolbar_icons/mcp.png")),
            diagnostic: load_icon(
                ctx,
                "toolbar-diagnostic",
                include_bytes!("toolbar_icons/diagnostic.png"),
            ),
            log: load_icon(ctx, "toolbar-log", include_bytes!("toolbar_icons/log.png")),
            exit: load_icon(ctx, "menu-exit", include_bytes!("toolbar_icons/exit.png")),
            about: load_icon(ctx, "menu-about", include_bytes!("toolbar_icons/about.png")),
            palette: load_icon(
                ctx,
                "menu-palette",
                include_bytes!("toolbar_icons/palette.png"),
            ),
            theme: load_icon(ctx, "menu-theme", include_bytes!("toolbar_icons/theme.png")),
            forward: load_icon(
                ctx,
                "menu-forward",
                include_bytes!("toolbar_icons/forward.png"),
            ),
            language: load_icon(
                ctx,
                "menu-language",
                include_bytes!("toolbar_icons/language.png"),
            ),
            folder: load_icon(
                ctx,
                "sidebar-folder",
                include_bytes!("toolbar_icons/folder.png"),
            ),
        }
    }
}

pub(super) fn configure_style(ctx: &egui::Context) {
    ctx.all_styles_mut(|style| {
        let body_size = style
            .text_styles
            .get(&egui::TextStyle::Body)
            .map(|font| font.size)
            .unwrap_or(14.0);
        style.text_styles.insert(
            egui::TextStyle::Heading,
            egui::FontId::proportional(body_size),
        );
        style.spacing.item_spacing = egui::vec2(8.0, 8.0);
        style.spacing.window_margin = egui::Margin::symmetric(16, 12);
        style.spacing.menu_margin = egui::Margin::symmetric(4, 4);
        // Labels in clickable rows (tree/menu) must not steal pointer interactions.
        style.interaction.selectable_labels = false;
    });
}

pub(super) fn dialog_footer(
    ui: &mut egui::Ui,
    add_buttons: impl FnOnce(&mut egui::Ui),
) {
    ui.add_space(8.0);
    ui.separator();
    ui.add_space(4.0);
    // Wrap in a horizontal row so the RTL layout only claims button height
    // instead of stretching the auto-sized window and lifting the divider.
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            add_buttons(ui);
        });
    });
}

/// Standard dialog button matching 1.0 `.btn`: 28px tall, 12px text, 6/18 padding.
pub(super) fn dialog_button(
    ui: &mut egui::Ui,
    label: &str,
    primary: bool,
    enabled: bool,
) -> egui::Response {
    let mut button = egui::Button::new(egui::RichText::new(label).size(12.0))
        .min_size(egui::vec2(0.0, 28.0))
        .corner_radius(egui::CornerRadius::same(4));
    if primary {
        button = button.fill(ui.visuals().selection.bg_fill);
    }
    ui.scope(|ui| {
        ui.spacing_mut().button_padding = egui::vec2(18.0, 4.0);
        ui.add_enabled(enabled, button)
    })
    .inner
}

/// Compact button for picker controls (`浏览…`/`清除`): 28px tall, 11px text, 12px horizontal padding.
pub(super) fn dialog_compact_button(
    ui: &mut egui::Ui,
    label: &str,
    enabled: bool,
) -> egui::Response {
    let button = egui::Button::new(egui::RichText::new(label).size(11.0))
        .min_size(egui::vec2(0.0, 28.0))
        .corner_radius(egui::CornerRadius::same(4));
    ui.scope(|ui| {
        ui.spacing_mut().button_padding = egui::vec2(12.0, 4.0);
        ui.add_enabled(enabled, button)
    })
    .inner
}

/// Small button like 1.0 `.btn.small` (`+ 添加`): 11px text.
pub(super) fn dialog_small_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let button = egui::Button::new(egui::RichText::new(label).size(11.0))
        .min_size(egui::vec2(0.0, 24.0))
        .corner_radius(egui::CornerRadius::same(4));
    ui.scope(|ui| {
        ui.spacing_mut().button_padding = egui::vec2(12.0, 3.0);
        ui.add_enabled(true, button)
    })
    .inner
}

/// 26x26 remove button like 1.0 `.fwd-del`.
pub(super) fn dialog_square_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let button = egui::Button::new(egui::RichText::new(label).size(11.0))
        .min_size(egui::vec2(26.0, 26.0))
        .corner_radius(egui::CornerRadius::same(4));
    ui.add_enabled(true, button)
}

pub(super) fn app_data_dir() -> PathBuf {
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

pub(super) fn install_fonts(ctx: &egui::Context) -> HashSet<String> {
    let mut fonts = egui::FontDefinitions::default();
    let mut loaded = HashSet::new();
    let mut cjk_key: Option<String> = None;

    let mut cjk_candidates: Vec<String> = Vec::new();
    if let Ok(path) = std::env::var("XTSHELL_CJK_FONT") {
        cjk_candidates.push(path);
    }
    #[cfg(windows)]
    cjk_candidates.push(r"C:\Windows\Fonts\simhei.ttf".to_string());
    #[cfg(not(windows))]
    cjk_candidates.push("/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf".to_string());
    for path in cjk_candidates {
        if !std::path::Path::new(&path).is_file() {
            continue;
        }
        match std::fs::read(&path) {
            Ok(bytes) => {
                let key = "cjk-fallback".to_string();
                fonts
                    .font_data
                    .insert(key.clone(), Arc::new(egui::FontData::from_owned(bytes)));
                cjk_key = Some(key);
                log::info!("已加载 CJK 字体: {path}");
                break;
            }
            Err(err) => log::warn!("读取 CJK 字体失败 {path}: {err}"),
        }
    }

    for (value, label) in FONT_OPTIONS {
        for path in font_file_candidates(label) {
            if !std::path::Path::new(&path).is_file() {
                continue;
            }
            match std::fs::read(&path) {
                Ok(bytes) => {
                    let key = format!("terminal-font-{value}");
                    fonts
                        .font_data
                        .insert(key.clone(), Arc::new(egui::FontData::from_owned(bytes)));
                    let mut family_fonts = vec![key];
                    if let Some(cjk) = &cjk_key {
                        family_fonts.push(cjk.clone());
                    }
                    fonts
                        .families
                        .insert(egui::FontFamily::Name(Arc::from(value)), family_fonts);
                    loaded.insert(value.to_string());
                    log::info!("已加载终端字体 {value}: {path}");
                    break;
                }
                Err(err) => log::warn!("读取终端字体失败 {path}: {err}"),
            }
        }
    }

    if let Some(cjk) = &cjk_key {
        for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            fonts
                .families
                .entry(family)
                .or_default()
                .push(cjk.clone());
        }
    } else {
        log::warn!("未找到 CJK 字体，中文可能无法显示");
    }
    ctx.set_fonts(fonts);
    loaded
}

fn font_file_candidates(label: &str) -> Vec<String> {
    match label {
        "Cascadia Mono" => vec![
            r"C:\Windows\Fonts\CascadiaMono.ttf".to_string(),
            r"C:\Windows\Fonts\CascadiaCode.ttf".to_string(),
            "/usr/share/fonts/truetype/cascadia-code/CascadiaMono.ttf".to_string(),
        ],
        "Consolas" => vec![r"C:\Windows\Fonts\consola.ttf".to_string()],
        "Courier New" => vec![r"C:\Windows\Fonts\cour.ttf".to_string()],
        "JetBrains Mono" => vec![
            "/usr/share/fonts/truetype/jetbrains-mono/JetBrainsMono-Regular.ttf".to_string(),
            r"C:\Windows\Fonts\JetBrainsMono-Regular.ttf".to_string(),
        ],
        "Fira Code" => vec![
            "/usr/share/fonts/truetype/firacode/FiraCode-Regular.ttf".to_string(),
            r"C:\Windows\Fonts\FiraCode-Regular.ttf".to_string(),
        ],
        "DejaVu Sans Mono" => vec![
            "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf".to_string(),
            r"C:\Windows\Fonts\DejaVuSansMono.ttf".to_string(),
        ],
        _ => Vec::new(),
    }
}

pub(super) fn decoder_for_encoding(encoding: &str) -> Option<encoding_rs::Decoder> {
    if encoding == "utf-8" {
        return None;
    }
    let encoding = encoding_rs::Encoding::for_label(encoding.as_bytes())
        .unwrap_or(encoding_rs::UTF_8);
    Some(encoding.new_decoder_without_bom_handling())
}

pub(super) fn terminal_font_family(value: &str, loaded: &HashSet<String>) -> egui::FontFamily {
    if loaded.contains(value) {
        egui::FontFamily::Name(Arc::from(value))
    } else {
        egui::FontFamily::Monospace
    }
}

pub(super) fn network_state_label(state: NetworkState) -> &'static str {
    match state {
        NetworkState::Starting => tr("启动中"),
        NetworkState::Listening => tr("监听中"),
        NetworkState::Failed => tr("失败"),
        NetworkState::Stopped => tr("已停止"),
    }
}

pub(super) fn network_state_color(state: NetworkState) -> egui::Color32 {
    match state {
        NetworkState::Starting => egui::Color32::from_rgb(200, 160, 60),
        NetworkState::Listening => egui::Color32::from_rgb(80, 170, 100),
        NetworkState::Failed => egui::Color32::from_rgb(220, 90, 90),
        NetworkState::Stopped => egui::Color32::from_rgb(140, 140, 140),
    }
}

pub(super) fn terminal_theme_for(scheme: &str) -> TerminalTheme {
    TerminalTheme::new(Box::new(terminal_palette(scheme)))
}

fn terminal_palette(scheme: &str) -> ColorPalette {
    let mut palette = ColorPalette::default();
    match scheme {
        "light" => {
            palette.background = "#ffffff".into();
            palette.foreground = "#2e3436".into();
            palette.black = "#000000".into();
            palette.red = "#cc0000".into();
            palette.green = "#4e9a06".into();
            palette.yellow = "#c4a000".into();
            palette.blue = "#3465a4".into();
            palette.magenta = "#75507b".into();
            palette.cyan = "#06989a".into();
            palette.white = "#d3d7cf".into();
            palette.bright_black = "#555753".into();
            palette.bright_red = "#ef2929".into();
            palette.bright_green = "#8ae234".into();
            palette.bright_yellow = "#fce94f".into();
            palette.bright_blue = "#729fcf".into();
            palette.bright_magenta = "#ad7fa8".into();
            palette.bright_cyan = "#34e2e2".into();
            palette.bright_white = "#eeeeec".into();
            palette.bright_foreground = None;
            palette.dim_foreground = "#555753".into();
        }
        "solarized-dark" => {
            palette.background = "#002b36".into();
            palette.foreground = "#839496".into();
            palette.black = "#073642".into();
            palette.red = "#dc322f".into();
            palette.green = "#859900".into();
            palette.yellow = "#b58900".into();
            palette.blue = "#268bd2".into();
            palette.magenta = "#d33682".into();
            palette.cyan = "#2aa198".into();
            palette.white = "#eee8d5".into();
            palette.bright_black = "#002b36".into();
            palette.bright_red = "#cb4b16".into();
            palette.bright_green = "#586e75".into();
            palette.bright_yellow = "#657b83".into();
            palette.bright_blue = "#839496".into();
            palette.bright_magenta = "#6c71c4".into();
            palette.bright_cyan = "#93a1a1".into();
            palette.bright_white = "#fdf6e3".into();
            palette.bright_foreground = Some("#fdf6e3".into());
            palette.dim_foreground = "#586e75".into();
        }
        "solarized-light" => {
            palette.background = "#fdf6e3".into();
            palette.foreground = "#657b83".into();
            palette.black = "#073642".into();
            palette.red = "#dc322f".into();
            palette.green = "#859900".into();
            palette.yellow = "#b58900".into();
            palette.blue = "#268bd2".into();
            palette.magenta = "#d33682".into();
            palette.cyan = "#2aa198".into();
            palette.white = "#eee8d5".into();
            palette.bright_black = "#002b36".into();
            palette.bright_red = "#cb4b16".into();
            palette.bright_green = "#586e75".into();
            palette.bright_yellow = "#657b83".into();
            palette.bright_blue = "#839496".into();
            palette.bright_magenta = "#6c71c4".into();
            palette.bright_cyan = "#93a1a1".into();
            palette.bright_white = "#eee8d5".into();
            palette.bright_foreground = Some("#002b36".into());
            palette.dim_foreground = "#93a1a1".into();
        }
        _ => {}
    }
    palette
}
