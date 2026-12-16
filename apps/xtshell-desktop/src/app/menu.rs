use super::*;

pub(super) const MENU_ITEM_WIDTH: f32 = 232.0;
pub(super) const CONTEXT_MENU_WIDTH: f32 = 196.0;
const MENU_ITEM_HEIGHT: f32 = 26.0;
const MENU_SHORTCUT_WIDTH: f32 = 46.0;

pub(super) fn menu_popup_style(ui: &mut egui::Ui) {
    ui.spacing_mut().item_spacing = egui::vec2(0.0, 2.0);
}

#[allow(clippy::too_many_arguments)]
fn menu_row_sized(
    ui: &mut egui::Ui,
    width: f32,
    icon: &str,
    label: &str,
    shortcut: &str,
    enabled: bool,
    checked: bool,
    danger: bool,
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
    let glyph = if checked { "✓" } else { icon };
    row.add_sized(
        egui::vec2(18.0, 18.0),
        egui::Label::new(egui::RichText::new(glyph).color(icon_color))
            .halign(egui::Align::Center),
    );
    row.label(egui::RichText::new(label).color(text_color));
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
    if enabled {
        ui.interact(
            rect,
            ui.scope_id().with(("xtshell-menu-row", label, icon)),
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
        ui, MENU_ITEM_WIDTH, icon, label, shortcut, enabled, checked, danger,
    )
}

/// Fixed-width context-menu row with the same icon and shortcut columns as the menu bar.
pub(super) fn context_menu_row(ui: &mut egui::Ui, icon: &str, label: &str, danger: bool) -> bool {
    menu_row_sized(ui, CONTEXT_MENU_WIDTH, icon, label, "", true, false, danger)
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

        if ui.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, egui::Key::N)) {
            app_action = Some(AppAction::New);
        }

        egui::Panel::top("poc-menu").show(ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.menu_button("文件", |ui| {
                    menu_popup_style(ui);
                    if menu_row(ui, "➕", "新建", "Ctrl+N", true, false, false) {
                        app_action = Some(AppAction::New);
                        ui.close();
                    }
                    let _ = ui.separator();
                    if menu_row(ui, "🚪", "退出", "", true, false, false) {
                        app_action = Some(AppAction::Exit);
                        ui.close();
                    }
                });
                ui.menu_button("编辑", |ui| {
                    menu_popup_style(ui);
                    if menu_row(ui, "📋", "复制", "", has_active, false, false) {
                        app_action = Some(AppAction::Copy);
                        ui.close();
                    }
                    if menu_row(ui, "📥", "粘贴", "", has_active, false, false) {
                        app_action = Some(AppAction::Paste);
                        ui.close();
                    }
                });
                ui.menu_button("会话", |ui| {
                    menu_popup_style(ui);
                    if menu_row(ui, "🔌", "断开", "", has_active, false, false) {
                        app_action = Some(AppAction::Disconnect);
                        ui.close();
                    }
                    if menu_row(ui, "🔄", "重连", "", can_reconnect, false, false) {
                        app_action = Some(AppAction::Reconnect);
                        ui.close();
                    }
                    let log_label = if active_log_path.is_some() {
                        "停止日志"
                    } else {
                        "日志"
                    };
                    if menu_row(ui, "📝", log_label, "", has_active, false, false) {
                        app_action = Some(AppAction::ToggleSessionLog);
                        ui.close();
                    }
                    if menu_row(ui, "⇄", "转发状态", "", has_active, false, false) {
                        app_action = Some(AppAction::NetworkStatus);
                        ui.close();
                    }
                    let _ = ui.separator();
                    if menu_row(ui, "A", "字体", "", has_active, false, false) {
                        app_action = Some(AppAction::FontSettings);
                        ui.close();
                    }
                    if menu_row(ui, "码", "编码", "", has_active, false, false) {
                        app_action = Some(AppAction::EncodingSettings);
                        ui.close();
                    }
                    if menu_row(ui, "🎨", "配色", "", has_active, false, false) {
                        app_action = Some(AppAction::AppearanceSettings);
                        ui.close();
                    }
                });
                ui.menu_button("设置", |ui| {
                    menu_popup_style(ui);
                    ui.menu_button(egui::RichText::new("🌓  主题"), |ui| {
                        menu_popup_style(ui);
                        let dark = self.app_theme == "dark";
                        if menu_row(ui, "", "深色", "", true, dark, false) {
                            app_action = Some(AppAction::ThemeDark);
                            ui.close();
                        }
                        if menu_row(ui, "", "浅色", "", true, !dark, false) {
                            app_action = Some(AppAction::ThemeLight);
                            ui.close();
                        }
                    });
                    if menu_row(ui, "⚙", "默认设置", "", true, false, false) {
                        app_action = Some(AppAction::DefaultSettings);
                        ui.close();
                    }
                });
                ui.menu_button("工具", |ui| {
                    menu_popup_style(ui);
                    if menu_row(ui, "📁", "SFTP", "", is_ssh_active, false, false) {
                        app_action = Some(AppAction::Sftp);
                        ui.close();
                    }
                    if menu_row(ui, "🧩", "MCP", "", true, false, false) {
                        app_action = Some(AppAction::Mcp);
                        ui.close();
                    }
                });
                ui.menu_button("帮助", |ui| {
                    menu_popup_style(ui);
                    if menu_row(ui, "ℹ", "关于", "", true, false, false) {
                        app_action = Some(AppAction::About);
                        ui.close();
                    }
                    if menu_row(ui, "📝", "日志", "", true, false, false) {
                        app_action = Some(AppAction::AppLog);
                        ui.close();
                    }
                });
            });
        });

        egui::Panel::top("poc-toolbar").show(ui, |ui| {
            ui.horizontal(|ui| {
                let icon = |ui: &mut egui::Ui,
                            glyph: &str,
                            tip: &str,
                            enabled: bool|
                 -> bool {
                    ui.add_enabled(
                        enabled,
                        egui::Button::new(egui::RichText::new(glyph).size(15.0))
                            .min_size(egui::vec2(30.0, 28.0)),
                    )
                    .on_hover_text(tip)
                    .clicked()
                };
                if icon(ui, "➕", "新建", true) {
                    app_action = Some(AppAction::New);
                }
                if icon(ui, "🔌", "断开", has_active) {
                    app_action = Some(AppAction::Disconnect);
                }
                if icon(ui, "🔄", "重连", can_reconnect) {
                    app_action = Some(AppAction::Reconnect);
                }
                ui.separator();
                if icon(ui, "A", "会话字体设置", has_active) {
                    app_action = Some(AppAction::FontSettings);
                }
                if icon(ui, "码", "输出编码（当前会话）", has_active) {
                    app_action = Some(AppAction::EncodingSettings);
                }
                ui.separator();
                if icon(ui, "📋", "复制选中内容", has_active) {
                    app_action = Some(AppAction::Copy);
                }
                if icon(ui, "📥", "粘贴", has_active) {
                    app_action = Some(AppAction::Paste);
                }
                ui.separator();
                if icon(ui, "📁", "连接 SFTP", is_ssh_active) {
                    app_action = Some(AppAction::Sftp);
                }
                if icon(ui, "🧩", "MCP 服务信息", true) {
                    app_action = Some(AppAction::Mcp);
                }
                ui.separator();
                let log_tip = match &active_log_path {
                    Some(path) => format!("停止记录\n{path}"),
                    None => "记录会话日志".to_string(),
                };
                if icon(ui, "📝", &log_tip, has_active) {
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
                        self.status = "当前会话不支持 SFTP（仅 SSH）".to_string();
                    }
                }
                AppAction::Mcp => self.mcp_dialog = true,
                AppAction::About => self.about_dialog = true,
                AppAction::AppLog => self.log_dialog = true,
                AppAction::ToggleSessionLog => self.toggle_session_log(),
                AppAction::NetworkStatus => self.network_dialog = true,
            }
        }
    }
}
