use super::*;
use super::theme::{
    dialog_button, dialog_compact_button, dialog_footer, network_state_color,
    network_state_label,
};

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
            egui::Window::new(tr("会话字体设置"))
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
                            ui.label(tr("字体族"));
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
                            ui.label(tr("字号"));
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
                    ui.label(tr("只对当前会话生效。"));
                    dialog_footer(ui, |ui| {
                        if dialog_button(ui, tr("保存"), true, can_save).clicked() {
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
            egui::Window::new(tr("输出编码"))
                .collapsible(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .resizable(false)
                .default_width(360.0)
                .open(&mut open)
                .show(ctx, |ui| {
                    if let Some(target) = &target {
                        ui.label(tf("作用于当前会话：{target}", &[("target", (target).to_string())]));
                        egui::Grid::new("poc-encoding-dialog-grid")
                            .num_columns(2)
                            .spacing([12.0, 12.0])
                            .show(ui, |ui| {
                                ui.label(tr("编码"));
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
                        ui.label(tr("当前没有激活会话"));
                    }
                    dialog_footer(ui, |ui| {
                        if dialog_button(ui, tr("确定"), true, target.is_some()).clicked() {
                            apply = true;
                        }
                        if dialog_button(ui, tr("取消"), false, true).clicked() {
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
            egui::Window::new(tr("会话配色"))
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
                            ui.label(tr("颜色"));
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
                                            tr(label),
                                        );
                                    }
                                });
                            ui.end_row();
                        });
                    ui.label(tr("只对当前终端生效，不影响窗口颜色。"));
                    dialog_footer(ui, |ui| {
                        if dialog_button(ui, tr("保存"), true, can_save).clicked() {
                            save = true;
                        }
                        if dialog_button(ui, tr("取消"), false, true).clicked() {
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
            egui::Window::new(tr("默认设置"))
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
                            ui.label(tr("字体"));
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
                            ui.label(tr("字号"));
                            ui.add(
                                egui::TextEdit::singleline(&mut dialog.font_size)
                                    .desired_width(80.0),
                            );
                            ui.end_row();
                            ui.label(tr("编码"));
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
                            ui.label(tr("外观"));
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
                                            tr(label),
                                        );
                                    }
                                });
                            ui.end_row();
                            ui.label(tr("终端滚动条"));
                            ui.checkbox(
                                &mut dialog.show_terminal_scrollbar,
                                tr("显示滚动条"),
                            );
                            ui.end_row();
                            ui.label("Shell");
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut dialog.local_shell)
                                        .hint_text(tr("留空使用系统默认")),
                                );
                                if dialog_compact_button(ui, tr("浏览…"), true).clicked() {
                                    if let Some(path) = rfd::FileDialog::new().pick_file() {
                                        dialog.local_shell =
                                            path.to_string_lossy().into_owned();
                                    }
                                }
                                if dialog_compact_button(ui, tr("清除"), true).clicked() {
                                    dialog.local_shell.clear();
                                }
                            });
                            ui.end_row();
                            ui.label(tr("参数"));
                            let args_enabled = !dialog.local_shell.trim().is_empty();
                            ui.add_enabled(
                                args_enabled,
                                egui::TextEdit::singleline(&mut dialog.local_shell_args)
                                    .hint_text(tr("如 -NoLogo")),
                            );
                            ui.end_row();
                        });
                    dialog_footer(ui, |ui| {
                        if dialog_button(ui, tr("保存"), true, true).clicked() {
                            save = true;
                        }
                        if dialog_button(ui, tr("取消"), false, true).clicked() {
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
            egui::Window::new(tr("关于"))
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
                            ui.label(tr("版本"));
                            ui.label(concat!(env!("CARGO_PKG_VERSION"), " (egui)"));
                            ui.end_row();
                            ui.label(tr("作者"));
                            ui.label("rayner");
                            ui.end_row();
                            ui.label(tr("邮箱"));
                            ui.label("rayner.luo@qq.com");
                            ui.end_row();
                            ui.label(tr("项目"));
                            ui.hyperlink_to(
                                "https://github.com/rayner-luo/xtshell",
                                "https://github.com/rayner-luo/xtshell",
                            );
                            ui.end_row();
                        });
                    dialog_footer(ui, |ui| {
                        if dialog_button(ui, tr("关闭"), true, true).clicked() {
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
            let mcp_url = format!("http://127.0.0.1:{}/mcp", self.mcp_port.load(Ordering::SeqCst));
            let mcp_config = format!(
                r#"{{"xtshell":{{"type":"http","url":"{mcp_url}"}}}}"#
            );
            let mcp_ready = self.mcp_ready.load(Ordering::SeqCst);
            egui::Window::new(tr("MCP 服务"))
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
                            ui.label(tr("名称"));
                            ui.label("xtshell-mcp");
                            ui.end_row();
                            ui.label(tr("类型"));
                            ui.label("Streamable HTTP");
                            ui.end_row();
                            ui.label("URL");
                            ui.label(&mcp_url);
                            ui.end_row();
                            ui.label(tr("状态"));
                            if mcp_ready {
                                ui.colored_label(
                                    egui::Color32::from_rgb(80, 170, 100),
                                    tr("监听中"),
                                );
                            } else {
                                ui.colored_label(
                                    egui::Color32::from_rgb(200, 120, 60),
                                    tr("未启动（端口可能被占用，见应用日志）"),
                                );
                            }
                            ui.end_row();
                        });
                    ui.label(tr("外部 agent 可通过此地址连接本地 MCP 服务"));
                    dialog_footer(ui, |ui| {
                        if dialog_button(ui, tr("关闭"), true, true).clicked() {
                            should_close = true;
                        }
                        if dialog_button(ui, tr("复制配置"), false, true).clicked() {
                            ctx.copy_text(mcp_config.clone());
                            self.status = tr("已复制 MCP 配置").to_string();
                        }
                        if dialog_button(ui, tr("复制 URL"), false, true).clicked() {
                            ctx.copy_text(mcp_url.clone());
                            self.status = tr("已复制 MCP URL").to_string();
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
            egui::Window::new(tr("启动日志"))
                .collapsible(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .resizable(true)
                .default_width(760.0)
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.label(
                        path.map(|path| path.to_string_lossy().into_owned())
                            .unwrap_or_else(|| tr("（日志文件未初始化）").to_string()),
                    );
                    ui.separator();
                    egui::ScrollArea::vertical()
                        .id_salt("poc-app-log")
                        .max_height(300.0)
                        .show(ui, |ui| {
                            if lines.is_empty() {
                                ui.label(tr("暂无日志"));
                            }
                            for line in &lines {
                                ui.label(line);
                            }
                        });
                    dialog_footer(ui, |ui| {
                        if dialog_button(ui, tr("关闭"), true, true).clicked() {
                            should_close = true;
                        }
                        if dialog_button(ui, tr("清空"), false, true).clicked() {
                            xtshell_core::applog::clear();
                        }
                        if dialog_button(ui, tr("刷新"), false, true).clicked() {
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
            let changed = prompt.changed;
            egui::Window::new(if changed {
                tr("SSH 主机密钥已变更")
            } else {
                tr("确认 SSH 主机密钥")
            })
            .collapsible(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .resizable(false)
            .default_width(460.0)
            .open(&mut open)
            .show(ctx, |ui| {
                if changed {
                    ui.label(tf(
                        "主机 {}:{} 返回的密钥与已保存的不同。",
                        &[("", (prompt.host).to_string()), ("", (prompt.port).to_string())],
                    ));
                    if let Some(previous) = prompt.previous_fingerprint.as_deref() {
                        ui.label(tf("已保存的指纹：{}", &[("", previous.to_string())]));
                    }
                    ui.label(tf(
                        "新密钥指纹：{}",
                        &[("", format!("{}  {}", prompt.key_type, prompt.fingerprint))],
                    ));
                    ui.colored_label(
                        egui::Color32::from_rgb(255, 170, 80),
                        tr("可能存在中间人攻击。仅在确认设备已更换或设备密钥已更新时，才应覆盖已保存的密钥。"),
                    );
                } else {
                    ui.label(tf("首次连接到 {}:{}", &[("", (prompt.host).to_string()), ("", (prompt.port).to_string())]));
                    ui.label(format!("{}  {}", prompt.key_type, prompt.fingerprint));
                    ui.label(tr("接受后将写入 known_hosts 文件。"));
                }
                dialog_footer(ui, |ui| {
                    if dialog_button(
                        ui,
                        if changed { tr("覆盖并继续连接") } else { tr("接受") },
                        true,
                        true,
                    )
                    .clicked()
                    {
                        decision = Some(true);
                    }
                    if dialog_button(ui, tr("拒绝"), false, true).clicked() {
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
                if accept {
                    // The confirmation window owned keyboard focus; hand it back to
                    // the terminal as soon as the user confirms the key.
                    self.focus_terminal = true;
                }
                ctx.request_repaint();
            }
        }
    }

    pub(super) fn show_auth_retry(&mut self, ctx: &egui::Context) {
        if let Some(mut retry) = self.auth_retry.take() {
            let mut open = true;
            let mut submit = false;
            let mut cancel = false;
            egui::Window::new(tr("SSH 认证失败"))
                .collapsible(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .resizable(false)
                .default_width(380.0)
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.label(tf("档案「{}」认证失败。", &[("", (retry.name).to_string())]));
                    if !retry.error.is_empty() {
                        ui.colored_label(egui::Color32::from_rgb(255, 170, 80), &retry.error);
                    }
                    ui.horizontal(|ui| {
                        ui.label(tr("新密码"));
                        ui.add(
                            egui::TextEdit::singleline(&mut retry.password).password(true),
                        );
                    });
                    ui.checkbox(&mut retry.remember_password, tr("记住密码"));
                    dialog_footer(ui, |ui| {
                        if dialog_button(ui, tr("重试"), true, true).clicked() {
                            submit = true;
                        }
                        if dialog_button(ui, tr("取消"), false, true).clicked() {
                            cancel = true;
                        }
                    });
                });
            if submit {
                if retry.password.is_empty() {
                    retry.error = tr("请输入密码").to_string();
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
                            if retry.remember_password {
                                self.pending_password_saves.insert(
                                    session_id.clone(),
                                    PendingPasswordSave {
                                        profile_id: retry.profile_id.clone(),
                                        password: retry.password.clone(),
                                    },
                                );
                            } else {
                                self.pending_password_saves.remove(&session_id);
                            }
                            let old_index = self
                                .tabs
                                .iter()
                                .position(|tab| tab.session_id == retry.session_id);
                            let new_index = if let Some(index) = old_index {
                                let title = self.tabs[index].title.clone();
                                let protocol = self.tabs[index].protocol.clone();
                                self.replace_tab_session(ctx, index, session_id, title, &protocol);
                                index
                            } else {
                                let title = tf("SSH 档案 {}", &[("", (retry.name).to_string())]);
                                self.push_tab(ctx, session_id, title, "ssh");
                                self.tabs.len().saturating_sub(1)
                            };
                            if let Some(view) = self.profile_view_by_id(&retry.profile_id) {
                                if let Some(tab) = self.tabs.get_mut(new_index) {
                                    tab.profile_id = Some(retry.profile_id.clone());
                                    tab.apply_profile_view(&view);
                                }
                            }
                            self.status.clear();
                            ctx.request_repaint();
                        }
                        Err(err) => {
                            retry.error = tf("重试失败: {err}", &[("err", (err).to_string())]);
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
        egui::Window::new(tr("转发/SOCKS5 状态"))
            .collapsible(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .resizable(true)
            .default_width(520.0)
            .open(&mut open)
            .show(ctx, |ui| {
                if let Some(title) = &title {
                    ui.label(tf("当前会话：{title}", &[("title", (title).to_string())]));
                    if closed {
                        ui.colored_label(
                            network_state_color(NetworkState::Stopped),
                            tr("会话已断开，转发与 SOCKS5 已停止"),
                        );
                    }
                    ui.separator();
                    if protocol != "ssh" {
                        ui.label(tr("仅 SSH 会话支持本地端口转发与 SOCKS5 动态代理"));
                    } else if let Some(status) = &status {
                        ui.strong(tr("SOCKS5 动态代理"));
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
                            ui.weak(tr("未配置或未启用"));
                        }
                        ui.add_space(6.0);
                        ui.separator();
                        ui.strong(tr("本地端口转发"));
                        if status.forwards.is_empty() {
                            ui.weak(tr("未配置"));
                        } else {
                            egui::Grid::new("xtshell-network-forward-grid")
                                .num_columns(3)
                                .spacing([12.0, 10.0])
                                .show(ui, |ui| {
                                    ui.strong(tr("状态"));
                                    ui.strong(tr("本地监听"));
                                    ui.strong(tr("远端目标"));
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
                        ui.label(tr("会话已断开"));
                    } else if protocol == "ssh" {
                        ui.label(tr("尚未收到转发/SOCKS5 状态（未配置或仍在连接）"));
                    }
                } else {
                    ui.label(tr("没有活动会话"));
                }
                dialog_footer(ui, |ui| {
                    if dialog_button(ui, tr("关闭"), true, true).clicked() {
                        should_close = true;
                    }
                });
            });
        if !open || should_close {
            self.network_dialog = false;
        }
    }
}
