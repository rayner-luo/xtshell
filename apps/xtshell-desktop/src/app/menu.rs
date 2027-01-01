use super::*;

pub(super) const MENU_ITEM_WIDTH: f32 = 232.0;
pub(super) const CONTEXT_MENU_WIDTH: f32 = 148.0;
const MENU_ITEM_HEIGHT: f32 = 26.0;
const MENU_SHORTCUT_WIDTH: f32 = 46.0;

pub(super) fn menu_popup_style(ui: &mut egui::Ui) {
    ui.spacing_mut().item_spacing = egui::vec2(0.0, 2.0);
}

struct ToolbarPalette {
    panel_bg: egui::Color32,
    button_bg: egui::Color32,
    button_border: egui::Color32,
    hover_bg: egui::Color32,
    hover_border: egui::Color32,
    disabled_bg: egui::Color32,
    disabled: egui::Color32,
    text: egui::Color32,
    icon_accent: egui::Color32,
    accent: egui::Color32,
    blue: egui::Color32,
    danger: egui::Color32,
    bg_app: egui::Color32,
    divider: egui::Color32,
}

impl ToolbarPalette {
    fn new(ui: &egui::Ui) -> Self {
        if ui.visuals().dark_mode {
            Self {
                panel_bg: egui::Color32::from_rgb(0x25, 0x25, 0x25),
                button_bg: egui::Color32::from_rgb(0x33, 0x33, 0x33),
                button_border: egui::Color32::from_rgb(0x44, 0x44, 0x44),
                hover_bg: egui::Color32::from_rgb(0x3c, 0x3c, 0x3c),
                hover_border: egui::Color32::from_rgb(0x55, 0x55, 0x55),
                disabled_bg: egui::Color32::from_rgb(0x2a, 0x2a, 0x2a),
                disabled: egui::Color32::from_rgb(0x66, 0x66, 0x66),
                text: egui::Color32::from_rgb(0xcc, 0xcc, 0xcc),
                icon_accent: egui::Color32::from_rgb(0x64, 0xda, 0xfe),
                accent: egui::Color32::from_rgb(0x4e, 0xc9, 0xb0),
                blue: egui::Color32::from_rgb(0x9c, 0xdc, 0xfe),
                danger: egui::Color32::from_rgb(0xff, 0x6b, 0x6b),
                bg_app: egui::Color32::from_rgb(0x1e, 0x1e, 0x1e),
                divider: egui::Color32::from_rgb(0x44, 0x44, 0x44),
            }
        } else {
            Self {
                panel_bg: egui::Color32::from_rgb(0xf9, 0xf9, 0xfa),
                button_bg: egui::Color32::from_rgb(0xd5, 0xd5, 0xd8),
                button_border: egui::Color32::from_rgb(0xbc, 0xbc, 0xbf),
                hover_bg: egui::Color32::from_rgb(0xdc, 0xdc, 0xdf),
                hover_border: egui::Color32::from_rgb(0xc4, 0xc4, 0xc8),
                disabled_bg: egui::Color32::from_rgb(0xde, 0xde, 0xe0),
                disabled: egui::Color32::from_rgb(0xb0, 0xb0, 0xb5),
                text: egui::Color32::from_rgb(0x3a, 0x3a, 0x3c),
                icon_accent: egui::Color32::from_rgb(0x0e, 0x86, 0xa8),
                accent: egui::Color32::from_rgb(0x0e, 0x94, 0x88),
                blue: egui::Color32::from_rgb(0x1a, 0x7c, 0xa8),
                danger: egui::Color32::from_rgb(0xd9, 0x3b, 0x3b),
                bg_app: egui::Color32::from_rgb(0xf2, 0xf2, 0xf3),
                divider: egui::Color32::from_rgb(0xbc, 0xbc, 0xbf),
            }
        }
    }
}

/// Theme-aware accent used by 1.0 SVG icons (`--icon-accent`).
pub(super) fn icon_accent(ui: &egui::Ui) -> egui::Color32 {
    ToolbarPalette::new(ui).icon_accent
}

#[allow(clippy::too_many_arguments)]
fn toolbar_icon_button(
    ui: &mut egui::Ui,
    palette: &ToolbarPalette,
    texture: &egui::TextureHandle,
    tip: &str,
    enabled: bool,
    color: egui::Color32,
    hover_color: egui::Color32,
    active: bool,
    active_fill: Option<egui::Color32>,
    active_color: Option<egui::Color32>,
) -> bool {
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(30.0, 30.0), egui::Sense::click());
    let hovered = enabled && response.hovered();
    let (fill, border, icon_color) = if !enabled {
        (palette.disabled_bg, palette.button_border, palette.disabled)
    } else if active {
        (
            active_fill.unwrap_or(palette.icon_accent),
            palette.button_border,
            active_color.unwrap_or(palette.bg_app),
        )
    } else if hovered {
        (palette.hover_bg, palette.hover_border, hover_color)
    } else {
        (palette.button_bg, palette.button_border, color)
    };
    ui.painter().rect(
        rect,
        egui::CornerRadius::same(4),
        fill,
        egui::Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );
    let icon_rect = egui::Rect::from_center_size(rect.center(), egui::vec2(16.0, 16.0));
    let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
    ui.painter().image(texture.id(), icon_rect, uv, icon_color);
    let response = response.on_hover_text(tip);
    enabled && response.clicked()
}

fn toolbar_divider(ui: &mut egui::Ui, color: egui::Color32) {
    ui.add_space(4.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(1.0, 18.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, egui::CornerRadius::ZERO, color);
    ui.add_space(4.0);
}

enum MenuRowIcon<'a> {
    Glyph(&'a str),
    Texture(&'a egui::TextureHandle, egui::Color32),
}

#[allow(clippy::too_many_arguments)]
fn menu_row_sized(
    ui: &mut egui::Ui,
    width: f32,
    icon: MenuRowIcon<'_>,
    label: &str,
    shortcut: &str,
    enabled: bool,
    checked: bool,
    danger: bool,
    reserve_shortcut: bool,
) -> bool {
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(width, MENU_ITEM_HEIGHT),
        egui::Sense::hover(),
    );
    let pointer_inside = ui.rect_contains_pointer(rect);
    if enabled && pointer_inside {
        ui.painter().rect_filled(
            rect,
            egui::CornerRadius::same(3),
            ui.visuals().widgets.hovered.bg_fill,
        );
    }
    let weak = ui.visuals().weak_text_color();
    let text_color = if !enabled {
        weak
    } else if danger {
        egui::Color32::from_rgb(220, 90, 90)
    } else {
        ui.visuals().text_color()
    };
    let icon_color = if enabled {
        ui.visuals().hyperlink_color
    } else {
        weak
    };
    let mut row = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink2(egui::vec2(8.0, 0.0)))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    row.spacing_mut().item_spacing.x = 8.0;
    match icon {
        MenuRowIcon::Glyph(glyph) => {
            let glyph = if checked { "✓" } else { glyph };
            row.add_sized(
                egui::vec2(18.0, 18.0),
                egui::Label::new(egui::RichText::new(glyph).color(icon_color))
                    .halign(egui::Align::Center),
            );
        }
        MenuRowIcon::Texture(texture, color) => {
            let (icon_rect, _) =
                row.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::hover());
            let tint = if enabled { color } else { weak };
            let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            row.painter().image(
                texture.id(),
                egui::Rect::from_center_size(icon_rect.center(), egui::vec2(16.0, 16.0)),
                uv,
                tint,
            );
        }
    }
    row.label(egui::RichText::new(label).color(text_color));
    if reserve_shortcut {
        row.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_sized(
                egui::vec2(MENU_SHORTCUT_WIDTH, 18.0),
                egui::Label::new(
                    egui::RichText::new(shortcut)
                        .size(11.0)
                        .color(ui.visuals().weak_text_color()),
                )
                .halign(egui::Align::RIGHT),
            );
        });
    }
    if enabled {
        ui.interact(
            rect,
            ui.scope_id().with(("xtshell-menu-row", label)),
            egui::Sense::click(),
        )
        .clicked()
    } else {
        false
    }
}

#[allow(clippy::too_many_arguments)]
fn menu_row(
    ui: &mut egui::Ui,
    icon: &str,
    label: &str,
    shortcut: &str,
    enabled: bool,
    checked: bool,
    danger: bool,
) -> bool {
    menu_row_sized(
        ui,
        MENU_ITEM_WIDTH,
        MenuRowIcon::Glyph(icon),
        label,
        shortcut,
        enabled,
        checked,
        danger,
        true,
    )
}

/// Fixed-width context-menu row: icon + text only (no shortcut column).
pub(super) fn context_menu_row(ui: &mut egui::Ui, icon: &str, label: &str, danger: bool) -> bool {
    menu_row_sized(
        ui,
        CONTEXT_MENU_WIDTH,
        MenuRowIcon::Glyph(icon),
        label,
        "",
        true,
        false,
        danger,
        false,
    )
}

/// Menu-bar dropdown row with a 1.0-style icon texture.
#[allow(clippy::too_many_arguments)]
fn menu_icon_row(
    ui: &mut egui::Ui,
    texture: &egui::TextureHandle,
    color: egui::Color32,
    label: &str,
    shortcut: &str,
    enabled: bool,
    checked: bool,
    danger: bool,
) -> bool {
    menu_row_sized(
        ui,
        MENU_ITEM_WIDTH,
        MenuRowIcon::Texture(texture, color),
        label,
        shortcut,
        enabled,
        checked,
        danger,
        true,
    )
}

impl XtShellApp {
    pub(super) fn show_menu_and_toolbar(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let has_active = !self.tabs.is_empty();
        let active_menu_protocol = self
            .tabs
            .get(self.active)
            .map(|tab| tab.protocol.clone())
            .unwrap_or_default();
        let is_ssh_active = active_menu_protocol == "ssh";
        let can_reconnect = self
            .tabs
            .get(self.active)
            .map(|tab| tab.closed)
            .unwrap_or(false);
        let active_log_path = self
            .tabs
            .get(self.active)
            .and_then(|tab| tab.log_path.clone());
        let mut app_action: Option<AppAction> = None;
        let toolbar_icons = self.toolbar_icons.clone();
        let toolbar_palette = ToolbarPalette::new(ui);

        if ui.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, egui::Key::N)) {
            app_action = Some(AppAction::New);
        }

        egui::Panel::top("poc-menu").show(ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.menu_button(tr("文件"), |ui| {
                    menu_popup_style(ui);
                    if menu_icon_row(
                        ui,
                        &toolbar_icons.add,
                        toolbar_palette.icon_accent,
                        tr("新建"),
                        "Ctrl+N",
                        true,
                        false,
                        false,
                    ) {
                        app_action = Some(AppAction::New);
                        ui.close();
                    }
                    let _ = ui.separator();
                    if menu_icon_row(
                        ui,
                        &toolbar_icons.exit,
                        toolbar_palette.icon_accent,
                        tr("退出"),
                        "",
                        true,
                        false,
                        false,
                    ) {
                        app_action = Some(AppAction::Exit);
                        ui.close();
                    }
                });
                ui.menu_button(tr("编辑"), |ui| {
                    menu_popup_style(ui);
                    if menu_icon_row(
                        ui,
                        &toolbar_icons.copy,
                        toolbar_palette.icon_accent,
                        tr("复制"),
                        "",
                        has_active,
                        false,
                        false,
                    ) {
                        app_action = Some(AppAction::Copy);
                        ui.close();
                    }
                    if menu_icon_row(
                        ui,
                        &toolbar_icons.paste,
                        toolbar_palette.icon_accent,
                        tr("粘贴"),
                        "",
                        has_active,
                        false,
                        false,
                    ) {
                        app_action = Some(AppAction::Paste);
                        ui.close();
                    }
                });
                ui.menu_button(tr("会话"), |ui| {
                    menu_popup_style(ui);
                    if menu_icon_row(
                        ui,
                        &toolbar_icons.disconnect,
                        toolbar_palette.icon_accent,
                        tr("断开"),
                        "",
                        has_active,
                        false,
                        false,
                    ) {
                        app_action = Some(AppAction::Disconnect);
                        ui.close();
                    }
                    if menu_icon_row(
                        ui,
                        &toolbar_icons.reconnect,
                        toolbar_palette.icon_accent,
                        tr("重连"),
                        "",
                        can_reconnect,
                        false,
                        false,
                    ) {
                        app_action = Some(AppAction::Reconnect);
                        ui.close();
                    }
                    let log_label = if active_log_path.is_some() {
                        tr("停止日志")
                    } else {
                        tr("日志")
                    };
                    let log_color = if active_log_path.is_some() {
                        toolbar_palette.danger
                    } else {
                        toolbar_palette.icon_accent
                    };
                    if menu_icon_row(
                        ui,
                        &toolbar_icons.log,
                        log_color,
                        log_label,
                        "",
                        has_active,
                        false,
                        false,
                    ) {
                        app_action = Some(AppAction::ToggleSessionLog);
                        ui.close();
                    }
                    if menu_icon_row(
                        ui,
                        &toolbar_icons.forward,
                        toolbar_palette.icon_accent,
                        tr("状态"),
                        "",
                        has_active,
                        false,
                        false,
                    ) {
                        app_action = Some(AppAction::NetworkStatus);
                        ui.close();
                    }
                    let _ = ui.separator();
                    if menu_icon_row(
                        ui,
                        &toolbar_icons.font,
                        toolbar_palette.icon_accent,
                        tr("字体"),
                        "",
                        has_active,
                        false,
                        false,
                    ) {
                        app_action = Some(AppAction::FontSettings);
                        ui.close();
                    }
                    if menu_icon_row(
                        ui,
                        &toolbar_icons.encoding,
                        toolbar_palette.icon_accent,
                        tr("编码"),
                        "",
                        has_active,
                        false,
                        false,
                    ) {
                        app_action = Some(AppAction::EncodingSettings);
                        ui.close();
                    }
                    if menu_icon_row(
                        ui,
                        &toolbar_icons.palette,
                        toolbar_palette.icon_accent,
                        tr("配色"),
                        "",
                        has_active,
                        false,
                        false,
                    ) {
                        app_action = Some(AppAction::AppearanceSettings);
                        ui.close();
                    }
                });
                ui.menu_button(tr("设置"), |ui| {
                    menu_popup_style(ui);
                    // Keep the Settings dropdown the same width as the other
                    // menu-bar dropdowns (their rows use MENU_ITEM_WIDTH).
                    ui.set_min_width(MENU_ITEM_WIDTH);
                    let menu_size = egui::vec2(MENU_ITEM_WIDTH, MENU_ITEM_HEIGHT);
                    let theme_icon = egui::Image::from_texture(
                        egui::load::SizedTexture::new(
                            toolbar_icons.theme.id(),
                            egui::vec2(16.0, 16.0),
                        ),
                    )
                    .tint(toolbar_palette.icon_accent);
                    let theme_button = egui::Button::new((theme_icon, tr("主题")))
                        .min_size(menu_size)
                        .right_text(egui::containers::menu::SubMenuButton::arrow_atom(None));
                    egui::containers::menu::SubMenuButton::from_button(theme_button).ui(
                        ui,
                        |ui| {
                            menu_popup_style(ui);
                            let dark = self.app_theme == "dark";
                            if menu_row(ui, "", tr("深色"), "", true, dark, false) {
                                app_action = Some(AppAction::ThemeDark);
                                ui.close();
                            }
                            if menu_row(ui, "", tr("浅色"), "", true, !dark, false) {
                                app_action = Some(AppAction::ThemeLight);
                                ui.close();
                            }
                        },
                    );
                    let language_icon = egui::Image::from_texture(
                        egui::load::SizedTexture::new(
                            toolbar_icons.language.id(),
                            egui::vec2(16.0, 16.0),
                        ),
                    )
                    .tint(toolbar_palette.icon_accent);
                    let language_button = egui::Button::new((language_icon, tr("语言")))
                        .min_size(menu_size)
                        .right_text(egui::containers::menu::SubMenuButton::arrow_atom(None));
                    egui::containers::menu::SubMenuButton::from_button(language_button).ui(
                        ui,
                        |ui| {
                            menu_popup_style(ui);
                            ui.set_min_width(MENU_ITEM_WIDTH);
                            if menu_row(
                                ui,
                                "",
                                tr("简体中文"),
                                "",
                                true,
                                self.language == Language::ZhCn,
                                false,
                            ) {
                                app_action = Some(AppAction::LanguageZhCn);
                                ui.close();
                            }
                            if menu_row(
                                ui,
                                "",
                                tr("繁體中文"),
                                "",
                                true,
                                self.language == Language::ZhTw,
                                false,
                            ) {
                                app_action = Some(AppAction::LanguageZhTw);
                                ui.close();
                            }
                            if menu_row(
                                ui,
                                "",
                                "English",
                                "",
                                true,
                                self.language == Language::En,
                                false,
                            ) {
                                app_action = Some(AppAction::LanguageEn);
                                ui.close();
                            }
                        },
                    );
                    let default_icon = egui::Image::from_texture(
                        egui::load::SizedTexture::new(
                            toolbar_icons.font.id(),
                            egui::vec2(16.0, 16.0),
                        ),
                    )
                    .tint(toolbar_palette.icon_accent);
                    if ui
                        .add(
                            egui::Button::new((default_icon, tr("默认")))
                                .min_size(menu_size),
                        )
                        .clicked()
                    {
                        app_action = Some(AppAction::DefaultSettings);
                        ui.close();
                    }
                });
                ui.menu_button(tr("工具"), |ui| {
                    menu_popup_style(ui);
                    if menu_icon_row(
                        ui,
                        &toolbar_icons.sftp,
                        toolbar_palette.accent,
                        "SFTP",
                        "",
                        is_ssh_active,
                        false,
                        false,
                    ) {
                        app_action = Some(AppAction::Sftp);
                        ui.close();
                    }
                    if menu_icon_row(
                        ui,
                        &toolbar_icons.mcp,
                        toolbar_palette.blue,
                        "MCP",
                        "",
                        true,
                        false,
                        false,
                    ) {
                        app_action = Some(AppAction::Mcp);
                        ui.close();
                    }
                    if menu_icon_row(
                        ui,
                        &toolbar_icons.diagnostic,
                        toolbar_palette.blue,
                        tr("诊断"),
                        "",
                        true,
                        false,
                        false,
                    ) {
                        app_action = Some(AppAction::Diagnostics);
                        ui.close();
                    }
                });
                ui.menu_button(tr("帮助"), |ui| {
                    menu_popup_style(ui);
                    if menu_icon_row(
                        ui,
                        &toolbar_icons.about,
                        toolbar_palette.icon_accent,
                        tr("关于"),
                        "",
                        true,
                        false,
                        false,
                    ) {
                        app_action = Some(AppAction::About);
                        ui.close();
                    }
                    if menu_icon_row(
                        ui,
                        &toolbar_icons.log,
                        toolbar_palette.icon_accent,
                        tr("日志"),
                        "",
                        true,
                        false,
                        false,
                    ) {
                        app_action = Some(AppAction::AppLog);
                        ui.close();
                    }
                });
            });
        });

        let active_sftp = self.sftp.as_ref().is_some_and(|panel| {
            self.tabs
                .get(self.active)
                .is_some_and(|tab| tab.session_id == panel.session_id)
        });
        let is_recording = self
            .tabs
            .get(self.active)
            .map(|tab| tab.recording)
            .unwrap_or(false);
        egui::Panel::top("poc-toolbar")
            .frame(
                egui::Frame::side_top_panel(ui.style())
                    .inner_margin(egui::Margin::symmetric(8, 5))
                    .fill(toolbar_palette.panel_bg),
            )
            .show(ui, |ui| {
                let palette = &toolbar_palette;
                let icons = &toolbar_icons;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if toolbar_icon_button(
                        ui, palette, &icons.add, tr("新建"), true,
                        palette.text, palette.text, false, None, None,
                    ) {
                        app_action = Some(AppAction::New);
                    }
                    if toolbar_icon_button(
                        ui, palette, &icons.disconnect, tr("断开"), has_active,
                        palette.icon_accent, palette.icon_accent, false, None, None,
                    ) {
                        app_action = Some(AppAction::Disconnect);
                    }
                    if toolbar_icon_button(
                        ui, palette, &icons.reconnect, tr("重连"), can_reconnect,
                        palette.icon_accent, palette.accent, false, None, None,
                    ) {
                        app_action = Some(AppAction::Reconnect);
                    }
                    toolbar_divider(ui, palette.divider);
                    if toolbar_icon_button(
                        ui, palette, &icons.font, tr("会话字体设置"), has_active,
                        palette.text, palette.text, false, None, None,
                    ) {
                        app_action = Some(AppAction::FontSettings);
                    }
                    if toolbar_icon_button(
                        ui, palette, &icons.encoding, tr("输出编码（当前会话）"), has_active,
                        palette.icon_accent, palette.icon_accent, false, None, None,
                    ) {
                        app_action = Some(AppAction::EncodingSettings);
                    }
                    toolbar_divider(ui, palette.divider);
                    if toolbar_icon_button(
                        ui, palette, &icons.copy, tr("复制选中内容"), has_active,
                        palette.icon_accent, palette.icon_accent, false, None, None,
                    ) {
                        app_action = Some(AppAction::Copy);
                    }
                    if toolbar_icon_button(
                        ui, palette, &icons.paste, tr("粘贴"), has_active,
                        palette.icon_accent, palette.icon_accent, false, None, None,
                    ) {
                        app_action = Some(AppAction::Paste);
                    }
                    toolbar_divider(ui, palette.divider);
                    if toolbar_icon_button(
                        ui, palette, &icons.sftp, tr("连接 SFTP"), is_ssh_active,
                        palette.accent, palette.accent, active_sftp,
                        Some(palette.accent), Some(palette.bg_app),
                    ) {
                        app_action = Some(AppAction::Sftp);
                    }
                    if toolbar_icon_button(
                        ui, palette, &icons.mcp, tr("MCP 服务信息"), true,
                        palette.blue, palette.blue, false, None, None,
                    ) {
                        app_action = Some(AppAction::Mcp);
                    }
                    if toolbar_icon_button(
                        ui, palette, &icons.diagnostic, tr("诊断"), true,
                        palette.blue, palette.blue, false, None, None,
                    ) {
                        app_action = Some(AppAction::Diagnostics);
                    }
                    toolbar_divider(ui, palette.divider);
                    let log_tip = match &active_log_path {
                        Some(path) => tf("停止记录\n{path}", &[("path", path.clone())]),
                        None => tr("记录会话日志").to_string(),
                    };
                    let log_color = if is_recording {
                        palette.danger
                    } else {
                        palette.icon_accent
                    };
                    if toolbar_icon_button(
                        ui, palette, &icons.log, &log_tip, has_active,
                        log_color, log_color, false, None, None,
                    ) {
                        app_action = Some(AppAction::ToggleSessionLog);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if !self.status.is_empty() {
                            ui.colored_label(egui::Color32::from_rgb(255, 120, 120), &self.status);
                        }
                        if !self.zmodem_status.is_empty() {
                            ui.colored_label(egui::Color32::from_rgb(120, 200, 255), &self.zmodem_status);
                        }
                    });
                });
            });

        if let Some(action) = app_action {
            match action {
                AppAction::New => {
                    self.profile_form = Some(self.new_connect_form(None));
                }
                AppAction::Exit => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                AppAction::Copy => self.copy_selection(&ctx),
                AppAction::Paste => self.paste_clipboard(),
                AppAction::Disconnect => self.close_active_tab(),
                AppAction::Reconnect => self.reconnect_active(&ctx),
                AppAction::FontSettings => {
                    if let Some(index) = self.active_tab_index() {
                        let tab = &self.tabs[index];
                        self.font_dialog = Some(FontDialogState {
                            font_family: tab
                                .font_family
                                .clone()
                                .unwrap_or_else(|| self.defaults.font_family.clone()),
                            font_size: tab
                                .font_size
                                .unwrap_or(self.defaults.font_size)
                                .to_string(),
                        });
                    }
                }
                AppAction::EncodingSettings => {
                    if let Some(index) = self.active_tab_index() {
                        self.encoding_dialog = Some(self.tabs[index].encoding.clone());
                    }
                }
                AppAction::AppearanceSettings => {
                    if let Some(index) = self.active_tab_index() {
                        self.appearance_dialog = Some(
                            self.tabs[index]
                                .color_scheme
                                .clone()
                                .unwrap_or_else(|| self.defaults.color_scheme.clone()),
                        );
                    }
                }
                AppAction::DefaultSettings => {
                    self.defaults_dialog = Some(DefaultsDialogState {
                        font_family: self.defaults.font_family.clone(),
                        font_size: self.defaults.font_size.to_string(),
                        encoding: self.defaults.encoding.clone(),
                        color_scheme: self.defaults.color_scheme.clone(),
                        local_shell: self.defaults.local_shell.clone(),
                        local_shell_args: self.defaults.local_shell_args.clone(),
                        show_terminal_scrollbar: self.defaults.show_terminal_scrollbar,
                    });
                }
                AppAction::ThemeDark => {
                    self.app_theme = "dark".to_string();
                    ctx.set_visuals(egui::Visuals::dark());
                    self.save_settings();
                }
                AppAction::ThemeLight => {
                    self.app_theme = "light".to_string();
                    ctx.set_visuals(egui::Visuals::light());
                    self.save_settings();
                }
                AppAction::LanguageZhCn | AppAction::LanguageZhTw | AppAction::LanguageEn => {
                    self.language = match action {
                        AppAction::LanguageZhTw => Language::ZhTw,
                        AppAction::LanguageEn => Language::En,
                        _ => Language::ZhCn,
                    };
                    set_language(self.language);
                    self.status.clear();
                    self.save_settings();
                    ctx.request_repaint();
                }
                AppAction::Sftp => {
                    if is_ssh_active {
                        self.sidebar_tab = SidebarTab::Sftp;
                        self.sidebar_collapsed = false;
                        let active_sid =
                            self.tabs.get(self.active).map(|tab| tab.session_id.clone());
                        let needs_open = match (&self.sftp, active_sid) {
                            (Some(panel), Some(sid)) => panel.session_id != sid,
                            _ => true,
                        };
                        if needs_open {
                            self.open_sftp();
                        }
                    } else {
                        self.status = tr("当前会话不支持 SFTP（仅 SSH）").to_string();
                    }
                }
                AppAction::Mcp => self.mcp_dialog = true,
                AppAction::Diagnostics => {
                    if self.diagnostics.is_none() {
                        self.diagnostics = Some(diagnostics::DiagnosticsDialog::new());
                    }
                }
                AppAction::About => self.about_dialog = true,
                AppAction::AppLog => self.log_dialog = true,
                AppAction::ToggleSessionLog => self.toggle_session_log(),
                AppAction::NetworkStatus => self.network_dialog = true,
            }
        }
    }
}
