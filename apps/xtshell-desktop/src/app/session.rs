use super::*;
use super::theme::{dialog_button, dialog_footer};

impl XtShellApp {
    pub(super) fn new_tab(
        &mut self,
        ctx: &egui::Context,
        session_id: String,
        title: String,
        protocol: &str,
    ) -> Tab {
        let ui_id = self.next_ui_id;
        self.next_ui_id += 1;
        let (term_input_tx, term_input_rx) = mpsc::channel::<Vec<u8>>();
        let (event_tx, event_rx) = mpsc::channel::<PtyEvent>();
        let backend = TerminalBackend::new(ui_id, ctx.clone(), term_input_tx, event_tx);
        let encoding = self.defaults.encoding.clone();
        let decoder = decoder_for_encoding(&encoding);
        Tab {
            session_id,
            protocol: protocol.to_string(),
            title,
            profile_id: None,
            encoding,
            font_family: None,
            font_size: None,
            color_scheme: None,
            decoder,
            connected: false,
            closed: false,
            recording: false,
            log_path: None,
            backend,
            input_rx: term_input_rx,
            event_rx,
            size: (80, 24),
            resize_retry: false,
            status: None,
            network_status: None,
            rdp: None,
        }
    }

    pub(super) fn push_tab(
        &mut self,
        ctx: &egui::Context,
        session_id: String,
        title: String,
        protocol: &str,
    ) {
        let tab = self.new_tab(ctx, session_id, title, protocol);
        self.tabs.push(tab);
        self.active = self.tabs.len() - 1;
        self.focus_terminal = true;
    }

    /// Replace a failed-auth tab with a fresh terminal in the same position.
    /// The old session is closed through the normal close path; appearance and
    /// profile metadata from the old tab are carried over.
    pub(super) fn replace_tab_session(
        &mut self,
        ctx: &egui::Context,
        index: usize,
        session_id: String,
        title: String,
        protocol: &str,
    ) {
        let Some(old) = self.tabs.get(index) else {
            return;
        };
        let encoding = old.encoding.clone();
        let font_family = old.font_family.clone();
        let font_size = old.font_size;
        let color_scheme = old.color_scheme.clone();
        let profile_id = old.profile_id.clone();
        self.close_tab(index);
        let insert_at = index.min(self.tabs.len());
        let mut tab = self.new_tab(ctx, session_id, title, protocol);
        tab.set_encoding(&encoding);
        tab.font_family = font_family;
        tab.font_size = font_size;
        tab.color_scheme = color_scheme;
        tab.profile_id = profile_id;
        self.tabs.insert(insert_at, tab);
        self.active = insert_at;
        self.focus_terminal = true;
    }

    pub(super) fn add_local_tab(&mut self, ctx: &egui::Context) {
        self.local_count += 1;
        let title = tf("本地 Shell {}", &[("", (self.local_count).to_string())]);
        let shell = if self.defaults.local_shell.trim().is_empty() {
            None
        } else {
            Some(self.defaults.local_shell.clone())
        };
        let shell_args = shell
            .as_ref()
            .and_then(|_| {
                if self.defaults.local_shell_args.trim().is_empty() {
                    None
                } else {
                    Some(self.defaults.local_shell_args.clone())
                }
            });
        let config = SessionConfig {
            protocol: "local".to_string(),
            shell,
            shell_args,
            ..Default::default()
        };
        let session_id = self.rt.block_on(xtshell_core::connector::create_session(
            self.core.clone(),
            self.mgr.clone(),
            config,
        ));
        log::info!("created local session {session_id}");
        self.push_tab(ctx, session_id, title, "local");
        self.status.clear();
    }

    pub(super) fn submit_connect_form(&mut self, ctx: &egui::Context, form: ProfileForm) {
        let req = match form.to_request() {
            Ok(req) => req,
            Err(err) => {
                let mut form = form;
                form.error = err;
                self.profile_form = Some(form);
                return;
            }
        };
        let title = match req.protocol.as_str() {
            "ssh" => format!(
                "SSH {}@{}",
                req.username.clone().unwrap_or_default(),
                req.host.clone().unwrap_or_default()
            ),
            "telnet" => match req.username.as_deref() {
                Some(user) if !user.is_empty() => format!(
                    "Telnet {}@{}",
                    user,
                    req.host.clone().unwrap_or_default()
                ),
                _ => format!("Telnet {}", req.host.clone().unwrap_or_default()),
            },
            "rdp" => match req.username.as_deref() {
                Some(user) if !user.is_empty() => format!(
                    "RDP {}@{}",
                    user,
                    req.host.clone().unwrap_or_default()
                ),
                _ => format!("RDP {}", req.host.clone().unwrap_or_default()),
            },
            "serial" => format!(
                "Serial {}",
                req.serial_port.clone().unwrap_or_default()
            ),
            "local" => req
                .shell
                .as_deref()
                .map(|shell| {
                    std::path::Path::new(shell)
                        .file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or_else(|| shell.to_string())
                })
                .unwrap_or_else(|| tr("本地 Shell").to_string()),
            other => other.to_string(),
        };
        let profiles = self.profiles.clone();
        let req_for_save = req.clone();
        let saved_id = match self
            .rt
            .block_on(async move { profiles.lock().await.upsert_session(req_for_save) })
        {
            Ok(id) => id,
            Err(err) => {
                let mut form = form;
                form.error = tf("保存档案失败: {err}", &[("err", (err).to_string())]);
                self.profile_form = Some(form);
                return;
            }
        };
        if req.protocol == "rdp" {
            let options = xtshell_rdp::RdpConnectOptions {
                host: req.host.clone().unwrap_or_default(),
                port: req.port.unwrap_or(3389),
                username: req.username.clone().unwrap_or_default(),
                password: req.password.clone().unwrap_or_default(),
                domain: None,
                width: req.rdp_width.unwrap_or(1280),
                height: req.rdp_height.unwrap_or(800),
                clipboard: req.rdp_clipboard,
                drives: req.rdp_drives.clone(),
                printers: req.rdp_printers,
            };
            self.open_rdp_tab(ctx, options, title, Some(saved_id));
            return;
        }
        let config = SessionConfig {
            protocol: req.protocol.clone(),
            host: req.host.clone(),
            port: req.port,
            username: req.username.clone(),
            password: req.password.clone(),
            private_key: req.private_key.clone(),
            private_key_passphrase: req.private_key_passphrase.clone(),
            serial_port: req.serial_port.clone(),
            baud_rate: req.baud_rate,
            data_bits: req.data_bits,
            stop_bits: req.stop_bits,
            parity: req.parity.clone(),
            shell: req.shell.clone(),
            shell_args: req.shell_args.clone(),
            forwards: req.forwards.clone(),
            socks5: req.socks5.clone(),
            x11_forwarding: req.x11_forwarding,
            ..Default::default()
        };
        let session_id = self.rt.block_on(xtshell_core::connector::create_session(
            self.core.clone(),
            self.mgr.clone(),
            config,
        ));
        log::info!("created {} session {session_id}", req.protocol);
        self.push_tab(ctx, session_id, title, &req.protocol);
        if let Some(tab) = self.tabs.last_mut() {
            if let Some(encoding) = req.encoding.as_deref() {
                tab.set_encoding(encoding);
            }
            if let Some(appearance) = req.terminal_appearance.as_ref() {
                tab.font_family = appearance.font_family.clone();
                tab.font_size = appearance.font_size;
                tab.color_scheme = appearance.color_scheme.clone();
            }
        }
        self.status.clear();
    }

    pub(super) fn add_profile_tab(&mut self, ctx: &egui::Context, profile_id: String, title: String) {
        let profile_id_for_tab = profile_id.clone();
        let profile_view = self.profile_view_by_id(&profile_id);
        let protocol = profile_view
            .as_ref()
            .map(|profile| profile.protocol.clone())
            .unwrap_or_default();
        if protocol == "rdp" {
            let config = self.rt.block_on(async {
                self.profiles
                    .lock()
                    .await
                    .build_session_config(&profile_id)
            });
            match config {
                Ok(config) => {
                    let options = Self::rdp_options_from_config(&config);
                    self.open_rdp_tab(
                        ctx,
                        options,
                        title,
                        Some(profile_id_for_tab),
                    );
                }
                Err(err) => {
                    self.status = tf("启动档案失败: {err}", &[("err", (err).to_string())]);
                    log::error!("{}", self.status);
                }
            }
            return;
        }
        let result = self.rt.block_on(xtshell_core::connector::launch_from_profile(
            self.core.clone(),
            self.profiles.clone(),
            self.mgr.clone(),
            profile_id,
            None,
            None,
            None,
        ));
        match result {
            Ok(session_id) => {
                log::info!("launched profile session {session_id} ({title})");
                self.push_tab(ctx, session_id, title, &protocol);
                if let Some(view) = profile_view.as_ref() {
                    if let Some(tab) = self.tabs.last_mut() {
                        tab.profile_id = Some(profile_id_for_tab);
                        tab.apply_profile_view(view);
                    }
                }
                self.status.clear();
            }
            Err(err) => {
                self.status = tf("启动档案失败: {err}", &[("err", (err).to_string())]);
                log::error!("{}", self.status);
            }
        }
    }

    pub(super) fn profile_view_by_id(&self, id: &str) -> Option<ProfileSessionView> {
        let profiles = self.profiles.clone();
        let wanted = id.to_string();
        self.rt.block_on(async move {
            profiles
                .lock()
                .await
                .tree()
                .sessions
                .into_iter()
                .find(|profile| profile.id == wanted)
        })
    }

    pub(super) fn profile_name_by_id(&self, id: &str) -> String {
        let profiles = self.profiles.clone();
        let wanted = id.to_string();
        let fallback = id.to_string();
        self.rt.block_on(async move {
            let tree = profiles.lock().await.tree();
            tree.sessions
                .into_iter()
                .find(|p| p.id == wanted)
                .map(|p| p.name)
                .unwrap_or(fallback)
        })
    }

    pub(super) fn save_profile_form(&mut self, form: ProfileForm) {
        let req = match form.to_request() {
            Ok(req) => req,
            Err(err) => {
                let mut form = form;
                form.error = err;
                self.profile_form = Some(form);
                return;
            }
        };
        let profiles = self.profiles.clone();
        let folder = req.folder.clone();
        let result = self.rt.block_on(async move {
            profiles.lock().await.upsert_session(req)
        });
        match result {
            Ok(id) => {
                log::info!("profile saved: {id}");
                self.status = tr("配置文件已保存").to_string();
                self.profile_form = None;
                if let Some(folder) = folder {
                    self.expanded_folders.insert(folder);
                }
            }
            Err(err) => {
                let mut form = form;
                form.error = tf("保存失败: {err}", &[("err", (err).to_string())]);
                self.profile_form = Some(form);
            }
        }
    }

    pub(super) fn delete_profile_by_id(&mut self, id: String) {
        let profiles = self.profiles.clone();
        let wanted = id.clone();
        let result = self
            .rt
            .block_on(async move { profiles.lock().await.delete_session(&wanted) });
        match result {
            Ok(()) => {
                self.status = tr("档案已删除").to_string();
            }
            Err(err) => {
                self.status = tf("删除档案失败: {err}", &[("err", (err).to_string())]);
            }
        }
    }

    pub(super) fn close_active_tab(&mut self) {
        if self.tabs.is_empty() {
            return;
        }
        let index = self.active.min(self.tabs.len() - 1);
        self.close_tab(index);
    }

    pub(super) fn clone_tab(&mut self, ctx: &egui::Context, index: usize) {
        let Some(source) = self.tabs.get(index) else {
            return;
        };
        let source_session_id = source.session_id.clone();
        let title = source.title.clone();
        let protocol = source.protocol.clone();
        let profile_id = source.profile_id.clone();
        let encoding = source.encoding.clone();
        let font_family = source.font_family.clone();
        let font_size = source.font_size;
        let color_scheme = source.color_scheme.clone();
        let rdp_options = source.rdp.as_ref().map(|rdp| rdp.options().clone());
        if let Some(options) = rdp_options {
            self.open_rdp_tab(ctx, options, title, profile_id);
            return;
        }
        let config = self.rt.block_on(async {
            let mgr = self.mgr.clone();
            let guard = mgr.lock().await;
            guard.get(&source_session_id).map(|session| session.config.clone())
        });
        let config = match config {
            Ok(config) => config,
            Err(err) => {
                self.status = tf(
                    "克隆会话失败: {err}",
                    &[("err", (err).to_string())],
                );
                return;
            }
        };
        let new_session_id = self.rt.block_on(xtshell_core::connector::create_session(
            self.core.clone(),
            self.mgr.clone(),
            config,
        ));
        log::info!("cloned session {source_session_id} -> {new_session_id}");
        self.push_tab(ctx, new_session_id, title, &protocol);
        if let Some(tab) = self.tabs.last_mut() {
            tab.profile_id = profile_id;
            tab.set_encoding(&encoding);
            tab.font_family = font_family;
            tab.font_size = font_size;
            tab.color_scheme = color_scheme;
        }
        self.status.clear();
    }

    pub(super) fn show_tab_rename_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut state) = self.tab_rename.take() else {
            return;
        };
        let mut open = true;
        let mut confirm = false;
        let mut cancel = false;
        egui::Window::new(tr("重命名会话"))
            .collapsible(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .resizable(false)
            .default_width(340.0)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.label(tr("会话名称"));
                let response = ui.add(egui::TextEdit::singleline(&mut state.value));
                if state.focus_pending {
                    response.request_focus();
                    state.focus_pending = false;
                }
                if !state.error.is_empty() {
                    ui.colored_label(
                        egui::Color32::from_rgb(255, 120, 120),
                        &state.error,
                    );
                }
                let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
                if enter {
                    confirm = true;
                }
                if escape {
                    cancel = true;
                }
                dialog_footer(ui, |ui| {
                    if dialog_button(ui, tr("确定"), true, true).clicked() {
                        confirm = true;
                    }
                    if dialog_button(ui, tr("取消"), false, true).clicked() {
                        cancel = true;
                    }
                });
            });
        if confirm {
            let value = state.value.trim().to_string();
            if value.is_empty() {
                state.error = tr("名称不能为空").to_string();
                state.focus_pending = true;
                self.tab_rename = Some(state);
            } else if let Some(tab) = self
                .tabs
                .iter_mut()
                .find(|tab| tab.session_id == state.session_id)
            {
                tab.title = value;
            }
        } else if open && !cancel {
            self.tab_rename = Some(state);
        }
    }

    pub(super) fn close_tab(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        let tab = self.tabs.remove(index);
        self.pending_password_saves.remove(&tab.session_id);
        if self
            .tab_rename
            .as_ref()
            .is_some_and(|state| state.session_id == tab.session_id)
        {
            self.tab_rename = None;
        }
        if index < self.active {
            self.active -= 1;
        } else if self.active >= self.tabs.len() {
            self.active = self.tabs.len().saturating_sub(1);
        }
        self.hostkey_prompts.retain(|p| p.session_id != tab.session_id);
        if let Some(rdp) = tab.rdp.as_ref() {
            rdp.close();
            log::info!("closed RDP tab {}", tab.session_id);
            return;
        }
        let mgr = self.mgr.clone();
        let gate = self.core.host_key_gate.clone();
        let session_id = tab.session_id.clone();
        xtshell_core::applog::info(&format!("关闭会话标签: {session_id}"));
        self.rt.spawn(async move {
            gate.cancel(&session_id);
            let stream = {
                let mut guard = mgr.lock().await;
                guard.take_for_close(&session_id)
            };
            xtshell_core::applog::info(&format!("会话已从管理器移除: {session_id}"));
            match stream {
                Ok(Some(stream)) => {
                    if let Err(err) = stream.lock().await.close().await {
                        log::debug!("close {session_id}: {err}");
                    }
                    xtshell_core::applog::info(&format!("会话流已关闭: {session_id}"));
                }
                Ok(None) => {}
                Err(err) => log::debug!("take_for_close {session_id}: {err}"),
            }
        });
    }

    pub(super) fn reconnect_active(&mut self, ctx: &egui::Context) {
        let Some(tab) = self.tabs.get(self.active) else {
            self.status = tr("没有活动会话").to_string();
            return;
        };
        if !tab.closed {
            self.status = tr("当前会话未断开").to_string();
            return;
        }
        if tab.rdp.is_some() {
            let options = tab.rdp.as_ref().unwrap().options().clone();
            let title = tab.title.clone();
            let profile_id = tab.profile_id.clone();
            let active_index = self.active.min(self.tabs.len() - 1);
            self.tabs.remove(active_index);
            if active_index < self.active {
                self.active -= 1;
            } else if self.active >= self.tabs.len() {
                self.active = self.tabs.len().saturating_sub(1);
            }
            self.open_rdp_tab(ctx, options, title, profile_id);
            return;
        }
        let active_index = self.active.min(self.tabs.len() - 1);
        let old_session_id = tab.session_id.clone();
        let lookup_session_id = old_session_id.clone();
        let title = tab.title.clone();
        let protocol = tab.protocol.clone();
        let profile_id = tab.profile_id.clone();
        let encoding = tab.encoding.clone();
        let font_family = tab.font_family.clone();
        let font_size = tab.font_size;
        let color_scheme = tab.color_scheme.clone();
        let mgr = self.mgr.clone();
        let config = self.rt.block_on(async move {
            for _ in 0..20 {
                let result = mgr.lock().await.take_closed(&lookup_session_id);
                if result.is_ok() {
                    return result;
                }
                tokio::time::sleep(std::time::Duration::from_millis(25)).await;
            }
            mgr.lock().await.take_closed(&lookup_session_id)
        });
        let config = match config {
            Ok(config) => config,
            Err(err) => {
                self.status = tf("重连失败: {err}", &[("err", (err).to_string())]);
                return;
            }
        };
        let new_session_id = self.rt.block_on(xtshell_core::connector::create_session(
            self.core.clone(),
            self.mgr.clone(),
            config,
        ));
        log::info!("reconnected session {old_session_id} -> {new_session_id}");
        self.tabs.remove(active_index);
        if active_index < self.active {
            self.active -= 1;
        } else if self.active >= self.tabs.len() {
            self.active = self.tabs.len().saturating_sub(1);
        }
        self.push_tab(ctx, new_session_id, title, &protocol);
        if let Some(tab) = self.tabs.last_mut() {
            tab.profile_id = profile_id;
            tab.set_encoding(&encoding);
            tab.font_family = font_family;
            tab.font_size = font_size;
            tab.color_scheme = color_scheme;
        }
        self.status.clear();
    }

    pub(super) fn toggle_session_log(&mut self) {
        let Some(tab) = self.tabs.get(self.active) else {
            self.status = tr("没有活动会话").to_string();
            return;
        };
        let session_id = tab.session_id.clone();
        if tab.recording {
            let mgr = self.mgr.clone();
            let task_session_id = session_id.clone();
            let result = self.rt.block_on(async move {
                let mut guard = mgr.lock().await;
                guard.stop_log(&task_session_id)
            });
            match result {
                Ok(path) => {
                    if let Some(tab) = self
                        .tabs
                        .iter_mut()
                        .find(|tab| tab.session_id == session_id)
                    {
                        tab.recording = false;
                        tab.log_path = None;
                    }
                    self.status = tf("会话日志已保存: {path}", &[("path", (path).to_string())]);
                }
                Err(err) => self.status = tf("停止日志失败: {err}", &[("err", (err).to_string())]),
            }
            return;
        }
        let default_name = format!("{}.txt", chrono::Local::now().format("%Y%m%d%H%M%S"));
        let Some(path) = rfd::FileDialog::new()
            .set_title(tr("保存会话日志"))
            .set_file_name(&default_name)
            .add_filter(tr("文本日志"), &["txt", "log"])
            .save_file()
        else {
            return;
        };
        let path_string = path.to_string_lossy().into_owned();
        let mgr = self.mgr.clone();
        let path_for_task = path_string.clone();
        let task_session_id = session_id.clone();
        let result = self.rt.block_on(async move {
            let mut guard = mgr.lock().await;
            guard.start_log(&task_session_id, &path_for_task)
        });
        match result {
            Ok(saved) => {
                if let Some(tab) = self
                    .tabs
                    .iter_mut()
                    .find(|tab| tab.session_id == session_id)
                {
                    tab.recording = true;
                    tab.log_path = Some(saved.clone());
                }
                self.status = tf("记录会话日志: {saved}", &[("saved", (saved).to_string())]);
            }
            Err(err) => self.status = tf("开始记录日志失败: {err}", &[("err", (err).to_string())]),
        }
    }

    pub(super) fn copy_selection(&mut self, ctx: &egui::Context) {
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        let text = tab.backend.selectable_content();
        if text.is_empty() {
            self.status = tr("没有选中内容").to_string();
            return;
        }
        ctx.copy_text(text);
        self.status.clear();
    }

    pub(super) fn paste_clipboard(&mut self) {
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        let result = (|| -> Result<String, String> {
            let mut clipboard = arboard::Clipboard::new().map_err(|err| err.to_string())?;
            clipboard.get_text().map_err(|err| err.to_string())
        })();
        match result {
            Ok(text) => {
                if !text.is_empty() {
                    let _ = self.req_tx.send(UiRequest::Input {
                        session_id: tab.session_id.clone(),
                        data: text.into_bytes(),
                    });
                    self.status.clear();
                }
            }
            Err(err) => self.status = tf("读取剪贴板失败: {err}", &[("err", (err).to_string())]),
        }
    }
}
