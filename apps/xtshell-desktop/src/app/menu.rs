use super::*;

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
                    if ui.button("新建").clicked() {
                        app_action = Some(AppAction::New);
                        ui.close();
                    }
                    let _ = ui.separator();
                    if ui.button("退出").clicked() {
                        app_action = Some(AppAction::Exit);
                        ui.close();
                    }
                });
                ui.menu_button("编辑", |ui| {
                    if ui
                        .add_enabled(has_active, egui::Button::new("复制"))
                        .clicked()
                    {
                        app_action = Some(AppAction::Copy);
                        ui.close();
                    }
                    if ui
                        .add_enabled(has_active, egui::Button::new("粘贴"))
                        .clicked()
                    {
                        app_action = Some(AppAction::Paste);
                        ui.close();
                    }
                });
                ui.menu_button("会话", |ui| {
                    if ui
                        .add_enabled(has_active, egui::Button::new("断开"))
                        .clicked()
                    {
                        app_action = Some(AppAction::Disconnect);
                        ui.close();
                    }
                    if ui
                        .add_enabled(can_reconnect, egui::Button::new("重连"))
                        .clicked()
                    {
                        app_action = Some(AppAction::Reconnect);
                        ui.close();
                    }
                    let log_label = if active_log_path.is_some() {
                        "停止日志"
                    } else {
                        "日志"
                    };
                    if ui
                        .add_enabled(has_active, egui::Button::new(log_label))
                        .clicked()
                    {
                        app_action = Some(AppAction::ToggleSessionLog);
                        ui.close();
                    }
                    if ui
                        .add_enabled(has_active, egui::Button::new("转发状态"))
                        .clicked()
                    {
                        app_action = Some(AppAction::NetworkStatus);
                        ui.close();
                    }
                    let _ = ui.separator();
                    if ui
                        .add_enabled(has_active, egui::Button::new("字体"))
                        .clicked()
                    {
                        app_action = Some(AppAction::FontSettings);
                        ui.close();
                    }
                    if ui
                        .add_enabled(has_active, egui::Button::new("编码"))
                        .clicked()
                    {
                        app_action = Some(AppAction::EncodingSettings);
                        ui.close();
                    }
                    if ui
                        .add_enabled(has_active, egui::Button::new("配色"))
                        .clicked()
                    {
                        app_action = Some(AppAction::AppearanceSettings);
                        ui.close();
                    }
                });
                ui.menu_button("设置", |ui| {
                    ui.menu_button("主题", |ui| {
                        let dark = self.app_theme == "dark";
                        if ui.radio(dark, "深色").clicked() {
                            app_action = Some(AppAction::ThemeDark);
                            ui.close();
                        }
                        if ui.radio(!dark, "浅色").clicked() {
                            app_action = Some(AppAction::ThemeLight);
                            ui.close();
                        }
                    });
                    if ui.button("默认设置").clicked() {
                        app_action = Some(AppAction::DefaultSettings);
                        ui.close();
                    }
                });
                ui.menu_button("工具", |ui| {
                    if ui
                        .add_enabled(is_ssh_active, egui::Button::new("SFTP"))
                        .clicked()
                    {
                        app_action = Some(AppAction::Sftp);
                        ui.close();
                    }
                    if ui.button("MCP").clicked() {
                        app_action = Some(AppAction::Mcp);
                        ui.close();
                    }
                });
                ui.menu_button("帮助", |ui| {
                    if ui.button("关于").clicked() {
                        app_action = Some(AppAction::About);
                        ui.close();
                    }
                    if ui.button("日志").clicked() {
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
