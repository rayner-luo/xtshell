use super::*;
use super::theme::{dialog_footer, network_state_color, network_state_label};

impl XtShellApp {
    pub(super) fn show_settings_dialogs(&mut self, ctx: &egui::Context) {
        let active_profile_id = self
            .tabs
            .get(self.active)
            .and_then(|tab| tab.profile_id.clone());
        if let Some(mut dialog) = self.font_dialog.take() {
            let mut open = true;
            let mut save = false;
            let can_save = active_profile_id.is_some();
            egui::Window::new("会话字体设置")
                .collapsible(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .resizable(false)
                .default_width(380.0)
                .open(&mut open)
                .show(ctx, |ui| {
                    egui::Grid::new("poc-font-dialog-grid")
                        .num_columns(2)
                        .spacing([12.0, 12.0])
                        .show(ui, |ui| {
                            ui.label("字体族");
                            egui::ComboBox::from_id_salt("poc-font-dialog-family")
                                .selected_text(option_label(
                                    FONT_OPTIONS.as_slice(),
                                    &dialog.font_family,
                                ))
                                .width(220.0)
                                .show_ui(ui, |ui| {
                                    for (value, label) in FONT_OPTIONS {
                                        ui.selectable_value(
                                            &mut dialog.font_family,
                                            value.to_string(),
                                            label,
                                        );
                                    }
                                });
                            ui.end_row();
                            ui.label("字号");
                            ui.add(
                                egui::TextEdit::singleline(&mut dialog.font_size)
                                    .desired_width(80.0),
                            );
                            ui.end_row();
                        });
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        ui.label(
                            egui::RichText::new("rayner@debian:~$ hostname && uname -a")
                                .monospace(),
                        );
                    });
                    ui.label("只对当前会话生效。");
                    dialog_footer(ui, |ui| {
                        if ui
                            .add_enabled(
                                can_save,
                                egui::Button::new("保存")
                                    .fill(ui.visuals().selection.bg_fill),
                            )
                            .clicked()
                        {
                            save = true;
                        }
                    });
                });
            if save {
                let size = dialog
                    .font_size
                    .trim()
                    .parse::<u16>()
                    .unwrap_or(self.defaults.font_size)
                    .clamp(8, 32);
                if let Err(err) = self.apply_font_dialog(&dialog.font_family, size) {
                    self.status = err;
                }
            } else if open {
                self.font_dialog = Some(dialog);
            }
        }

        if let Some(mut selected) = self.encoding_dialog.take() {
            let mut open = true;
            let mut apply = false;
            let mut cancel = false;
            let target = self.tabs.get(self.active).map(|tab| tab.title.clone());
            egui::Window::new("输出编码")
                .collapsible(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .resizable(false)
                .default_width(360.0)
                .open(&mut open)
                .show(ctx, |ui| {
                    if let Some(target) = &target {
                        ui.label(format!("作用于当前会话：{target}"));
                        egui::Grid::new("poc-encoding-dialog-grid")
                            .num_columns(2)
                            .spacing([12.0, 12.0])
                            .show(ui, |ui| {
                                ui.label("编码");
                                egui::ComboBox::from_id_salt("poc-encoding-dialog")
                                    .selected_text(option_label(
                                        ENCODING_OPTIONS.as_slice(),
                                        &selected,
                                    ))
                                    .width(140.0)
                                    .show_ui(ui, |ui| {
                                        for (value, label) in ENCODING_OPTIONS {
                                            ui.selectable_value(
                                                &mut selected,
                                                value.to_string(),
                                                label,
                                            );
                                        }
                                    });
                                ui.end_row();
                            });
                    } else {
                        ui.label("当前没有激活会话");
                    }
                    dialog_footer(ui, |ui| {
                        if ui
                            .add_enabled(
                                target.is_some(),
                                egui::Button::new("确定")
                                    .fill(ui.visuals().selection.bg_fill),
                            )
                            .clicked()
                        {
                            apply = true;
                        }
                        if ui.button("取消").clicked() {
                            cancel = true;
                        }
                    });
                });
            if apply {
                if let Err(err) = self.apply_encoding_dialog(&selected) {
                    self.status = err;
                }
            } else if open && !cancel {
                self.encoding_dialog = Some(selected);
            }
        }

        if let Some(mut selected) = self.appearance_dialog.take() {
            let mut open = true;
            let mut save = false;
            let mut cancel = false;
            let can_save = active_profile_id.is_some();
            egui::Window::new("会话配色")
                .collapsible(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .resizable(false)
                .default_width(340.0)
                .open(&mut open)
                .show(ctx, |ui| {
                    egui::Grid::new("poc-appearance-dialog-grid")
                        .num_columns(2)
                        .spacing([12.0, 12.0])
                        .show(ui, |ui| {
                            ui.label("颜色");
                            egui::ComboBox::from_id_salt("poc-appearance-dialog")
                                .selected_text(option_label(
                                    COLOR_SCHEME_OPTIONS.as_slice(),
                                    &selected,
                                ))
                                .width(180.0)
                                .show_ui(ui, |ui| {
                                    for (value, label) in COLOR_SCHEME_OPTIONS {
                                        ui.selectable_value(
                                            &mut selected,
                                            value.to_string(),
                                            label,
                                        );
                                    }
                                });
                            ui.end_row();
                        });
                    ui.label("只对当前终端生效，不影响窗口颜色。");
                    dialog_footer(ui, |ui| {
                        if ui
                            .add_enabled(
                                can_save,
                                egui::Button::new("保存")
                                    .fill(ui.visuals().selection.bg_fill),
                            )
                            .clicked()
                        {
                            save = true;
                        }
                        if ui.button("取消").clicked() {
                            cancel = true;
                        }
                    });
                });
            if save {
                if let Err(err) = self.apply_appearance_dialog(&selected) {
                    self.status = err;
                }
            } else if open && !cancel {
                self.appearance_dialog = Some(selected);
            }
        }

        if let Some(mut dialog) = self.defaults_dialog.take() {
            let mut open = true;
            let mut save = false;
            let mut cancel = false;
            egui::Window::new("默认设置")
                .collapsible(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .resizable(false)
                .default_width(460.0)
                .open(&mut open)
                .show(ctx, |ui| {
                    egui::Grid::new("poc-defaults-dialog-grid")
                        .num_columns(2)
                        .spacing([12.0, 12.0])
                        .show(ui, |ui| {
                            ui.label("字体");
                            egui::ComboBox::from_id_salt("poc-defaults-font")
                                .selected_text(option_label(
                                    FONT_OPTIONS.as_slice(),
                                    &dialog.font_family,
                                ))
                                .width(220.0)
                                .show_ui(ui, |ui| {
                                    for (value, label) in FONT_OPTIONS {
                                        ui.selectable_value(
                                            &mut dialog.font_family,
                                            value.to_string(),
                                            label,
                                        );
                                    }
                                });
                            ui.end_row();
                            ui.label("字号");
                            ui.add(
                                egui::TextEdit::singleline(&mut dialog.font_size)
                                    .desired_width(80.0),
                            );
                            ui.end_row();
                            ui.label("编码");
                            egui::ComboBox::from_id_salt("poc-defaults-encoding")
                                .selected_text(option_label(
                                    ENCODING_OPTIONS.as_slice(),
                                    &dialog.encoding,
                                ))
                                .width(140.0)
                                .show_ui(ui, |ui| {
                                    for (value, label) in ENCODING_OPTIONS {
                                        ui.selectable_value(
                                            &mut dialog.encoding,
                                            value.to_string(),
                                            label,
                                        );
                                    }
                                });
                            ui.end_row();
                            ui.label("外观");
                            egui::ComboBox::from_id_salt("poc-defaults-color")
                                .selected_text(option_label(
                                    COLOR_SCHEME_OPTIONS.as_slice(),
                                    &dialog.color_scheme,
                                ))
                                .width(180.0)
                                .show_ui(ui, |ui| {
                                    for (value, label) in COLOR_SCHEME_OPTIONS {
                                        ui.selectable_value(
                                            &mut dialog.color_scheme,
                                            value.to_string(),
                                            label,
                                        );
                                    }
                                });
                            ui.end_row();
                            ui.label("Shell");
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut dialog.local_shell)
                                        .hint_text("留空使用系统默认"),
                                );
                                if ui.button("浏览…").clicked() {
                                    if let Some(path) = rfd::FileDialog::new().pick_file() {
                                        dialog.local_shell =
                                            path.to_string_lossy().into_owned();
                                    }
                                }
                                if ui.button("清除").clicked() {
                                    dialog.local_shell.clear();
                                }
                            });
                            ui.end_row();
                            ui.label("参数");
                            let args_enabled = !dialog.local_shell.trim().is_empty();
                            ui.add_enabled(
                                args_enabled,
                                egui::TextEdit::singleline(&mut dialog.local_shell_args)
                                    .hint_text("如 -NoLogo"),
                            );
                            ui.end_row();
                        });
                    dialog_footer(ui, |ui| {
                        if ui
                            .add(
                                egui::Button::new("保存")
                                    .fill(ui.visuals().selection.bg_fill),
                            )
                            .clicked()
                        {
                            save = true;
                        }
                        if ui.button("取消").clicked() {
                            cancel = true;
                        }
                    });
                });
            if save {
                if let Err(err) = self.apply_defaults_dialog(&dialog) {
                    self.status = err;
                }
            } else if open && !cancel {
                self.defaults_dialog = Some(dialog);
            }
        }

        if self.about_dialog {
            let mut open = true;
            let mut should_close = false;
            egui::Window::new("关于")
                .collapsible(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .resizable(false)
                .default_width(420.0)
                .open(&mut open)
                .show(ctx, |ui| {
                    egui::Grid::new("poc-about-grid")
                        .num_columns(2)
                        .spacing([12.0, 10.0])
                        .show(ui, |ui| {
                            ui.label("版本");
                            ui.label(concat!(env!("CARGO_PKG_VERSION"), " (egui)"));
                            ui.end_row();
                            ui.label("作者");
                            ui.label("rayner");
                            ui.end_row();
                            ui.label("邮箱");
                            ui.label("rayner.luo@qq.com");
                            ui.end_row();
                            ui.label("项目");
                            ui.hyperlink_to(
                                "https://github.com/rayner-luo/xtshell",
                                "https://github.com/rayner-luo/xtshell",
                            );
                            ui.end_row();
                        });
                    dialog_footer(ui, |ui| {
                        if ui
                            .add(
                                egui::Button::new("关闭")
                                    .fill(ui.visuals().selection.bg_fill),
                            )
                            .clicked()
                        {
                            should_close = true;
                        }
                    });
                });
            if !open || should_close {
                self.about_dialog = false;
            }
        }

        if self.mcp_dialog {
            let mut open = true;
            let mut should_close = false;
            let mcp_url = format!("http://127.0.0.1:{}/mcp", self.mcp_port);
            let mcp_config = format!(
                r#"{{"xtshell":{{"type":"http","url":"{mcp_url}"}}}}"#
            );
            let mcp_ready = self.mcp_ready.load(Ordering::SeqCst);
            egui::Window::new("MCP 服务")
                .collapsible(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .resizable(false)
                .default_width(460.0)
                .open(&mut open)
                .show(ctx, |ui| {
                    egui::Grid::new("poc-mcp-grid")
                        .num_columns(2)
                        .spacing([12.0, 10.0])
                        .show(ui, |ui| {
                            ui.label("名称");
                            ui.label("xtshell-mcp");
                            ui.end_row();
                            ui.label("类型");
                            ui.label("Streamable HTTP");
                            ui.end_row();
                            ui.label("URL");
                            ui.label(&mcp_url);
                            ui.end_row();
                            ui.label("状态");
                            if mcp_ready {
                                ui.colored_label(
                                    egui::Color32::from_rgb(80, 170, 100),
                                    "监听中",
                                );
                            } else {
                                ui.colored_label(
                                    egui::Color32::from_rgb(200, 120, 60),
                                    "未启动（端口可能被占用，见应用日志）",
                                );
                            }
                            ui.end_row();
                        });
                    ui.label("外部 agent 可通过此地址连接本地 MCP 服务");
                    dialog_footer(ui, |ui| {
                        if ui
                            .add(
                                egui::Button::new("关闭")
                                    .fill(ui.visuals().selection.bg_fill),
                            )
                            .clicked()
                        {
                            should_close = true;
                        }
                        if ui.button("复制配置").clicked() {
                            ctx.copy_text(mcp_config.clone());
                            self.status = "已复制 MCP 配置".to_string();
                        }
                        if ui.button("复制 URL").clicked() {
                            ctx.copy_text(mcp_url.clone());
                            self.status = "已复制 MCP URL".to_string();
                        }
                    });
                });
            if !open || should_close {
                self.mcp_dialog = false;
            }
        }

        if self.log_dialog {
            let mut open = true;
            let mut should_close = false;
            let path = xtshell_core::applog::path();
            let lines = xtshell_core::applog::tail(200);
            egui::Window::new("启动日志")
                .collapsible(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .resizable(true)
                .default_width(760.0)
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.label(
                        path.map(|path| path.to_string_lossy().into_owned())
                            .unwrap_or_else(|| "（日志文件未初始化）".to_string()),
                    );
                    ui.separator();
                    egui::ScrollArea::vertical()
                        .id_salt("poc-app-log")
                        .max_height(300.0)
                        .show(ui, |ui| {
                            if lines.is_empty() {
                                ui.label("暂无日志");
                            }
                            for line in &lines {
                                ui.label(line);
                            }
                        });
                    dialog_footer(ui, |ui| {
                        if ui
                            .add(
                                egui::Button::new("关闭")
                                    .fill(ui.visuals().selection.bg_fill),
                            )
                            .clicked()
                        {
                            should_close = true;
                        }
                        if ui.button("清空").clicked() {
                            xtshell_core::applog::clear();
                        }
                        if ui.button("刷新").clicked() {
                            ctx.request_repaint();
                        }
                    });
                });
            if !open || should_close {
                self.log_dialog = false;
            }
        }
    }

    pub(super) fn show_hostkey_prompt(&mut self, ctx: &egui::Context) {
        if let Some(prompt) = self.hostkey_prompts.first().cloned() {
            let mut open = true;
            let mut decision: Option<bool> = None;
            egui::Window::new("确认 SSH 主机密钥")
                .collapsible(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .resizable(false)
                .default_width(460.0)
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.label(format!("首次连接到 {}:{}", prompt.host, prompt.port));
                    ui.label(format!("{}  {}", prompt.key_type, prompt.fingerprint));
                    ui.label("接受后将写入 known_hosts 文件。");
                    dialog_footer(ui, |ui| {
                        if ui.button("接受").clicked() {
                            decision = Some(true);
                        }
                        if ui.button("拒绝").clicked() {
                            decision = Some(false);
                        }
                    });
                });
            if !open && decision.is_none() {
                decision = Some(false);
            }
            if let Some(accept) = decision {
                let resolved = self.core.host_key_gate.resolve(&prompt.session_id, accept);
                log::info!("host key decision accept={accept} resolved={resolved}");
                self.hostkey_prompts.remove(0);
            }
        }
    }

    pub(super) fn show_auth_retry(&mut self, ctx: &egui::Context) {
        if let Some(mut retry) = self.auth_retry.take() {
            let mut open = true;
            let mut submit = false;
            let mut cancel = false;
            egui::Window::new("SSH 认证失败")
                .collapsible(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .resizable(false)
                .default_width(380.0)
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.label(format!("档案「{}」认证失败。", retry.name));
                    if !retry.error.is_empty() {
                        ui.colored_label(egui::Color32::from_rgb(255, 170, 80), &retry.error);
                    }
                    ui.horizontal(|ui| {
                        ui.label("新密码");
                        ui.add(
                            egui::TextEdit::singleline(&mut retry.password).password(true),
                        );
                    });
                    dialog_footer(ui, |ui| {
                        if ui.button("重试").clicked() {
                            submit = true;
                        }
                        if ui.button("取消").clicked() {
                            cancel = true;
                        }
                    });
                });
            if submit {
                if retry.password.is_empty() {
                    retry.error = "请输入密码".to_string();
                    self.auth_retry = Some(retry);
                } else {
                    let result = self.rt.block_on(xtshell_core::connector::launch_from_profile(
                        self.core.clone(),
                        self.profiles.clone(),
                        self.mgr.clone(),
                        retry.profile_id.clone(),
                        Some(retry.password.clone()),
                        None,
                        None,
                    ));
                    match result {
                        Ok(session_id) => {
                            let title = format!("SSH 档案 {}", retry.name);
                            self.push_tab(ctx, session_id, title, "ssh");
                            if let Some(view) = self.profile_view_by_id(&retry.profile_id) {
                                if let Some(tab) = self.tabs.last_mut() {
                                    tab.profile_id = Some(retry.profile_id.clone());
                                    tab.apply_profile_view(&view);
                                }
                            }
                            self.status.clear();
                        }
                        Err(err) => {
                            retry.error = format!("重试失败: {err}");
                            retry.password.clear();
                            self.auth_retry = Some(retry);
                        }
                    }
                }
            } else if open && !cancel {
                self.auth_retry = Some(retry);
            }
        }
    }
}
impl XtShellApp {
    pub(super) fn show_network_dialog(&mut self, ctx: &egui::Context) {
        if !self.network_dialog {
            return;
        }
        let mut open = true;
        let mut should_close = false;
        let active = self.tabs.get(self.active);
        let title = active.map(|tab| tab.title.clone());
        let protocol = active.map(|tab| tab.protocol.clone()).unwrap_or_default();
        let closed = active.map(|tab| tab.closed).unwrap_or(false);
        let status = active.and_then(|tab| tab.network_status.clone());
        egui::Window::new("转发/SOCKS5 状态")
            .collapsible(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .resizable(true)
            .default_width(520.0)
            .open(&mut open)
            .show(ctx, |ui| {
                if let Some(title) = &title {
                    ui.label(format!("当前会话：{title}"));
                    if closed {
                        ui.colored_label(
                            network_state_color(NetworkState::Stopped),
                            "会话已断开，转发与 SOCKS5 已停止",
                        );
                    }
                    ui.separator();
                    if protocol != "ssh" {
                        ui.label("仅 SSH 会话支持本地端口转发与 SOCKS5 动态代理");
                    } else if let Some(status) = &status {
                        ui.strong("SOCKS5 动态代理");
                        if let Some(socks5) = &status.socks5 {
                            ui.horizontal(|ui| {
                                ui.colored_label(
                                    network_state_color(socks5.state),
                                    network_state_label(socks5.state),
                                );
                                ui.monospace(&socks5.listen);
                            });
                            if let Some(message) = &socks5.message {
                                ui.colored_label(egui::Color32::from_rgb(220, 90, 90), message);
                            }
                        } else {
                            ui.weak("未配置或未启用");
                        }
                        ui.add_space(6.0);
                        ui.separator();
                        ui.strong("本地端口转发");
                        if status.forwards.is_empty() {
                            ui.weak("未配置");
                        } else {
                            egui::Grid::new("xtshell-network-forward-grid")
                                .num_columns(3)
                                .spacing([12.0, 10.0])
                                .show(ui, |ui| {
                                    ui.strong("状态");
                                    ui.strong("本地监听");
                                    ui.strong("远端目标");
                                    ui.end_row();
                                    for forward in &status.forwards {
                                        ui.colored_label(
                                            network_state_color(forward.state),
                                            network_state_label(forward.state),
                                        );
                                        ui.monospace(&forward.local);
                                        ui.monospace(&forward.remote);
                                        ui.end_row();
                                        if let Some(message) = &forward.message {
                                            ui.label("");
                                            ui.colored_label(
                                                egui::Color32::from_rgb(220, 90, 90),
                                                message,
                                            );
                                            ui.end_row();
                                        }
                                    }
                                });
                        }
                    } else if closed {
                        ui.label("会话已断开");
                    } else if protocol == "ssh" {
                        ui.label("尚未收到转发/SOCKS5 状态（未配置或仍在连接）");
                    }
                } else {
                    ui.label("没有活动会话");
                }
                dialog_footer(ui, |ui| {
                    if ui
                        .add(
                            egui::Button::new("关闭")
                                .fill(ui.visuals().selection.bg_fill),
                        )
                        .clicked()
                    {
                        should_close = true;
                    }
                });
            });
        if !open || should_close {
            self.network_dialog = false;
        }
    }
}
