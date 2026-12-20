use super::*;

impl EguiEventSink {
    fn push(&self, event: CoreEvent) {
        if self.tx.send(event).is_ok() {
            self.ctx.request_repaint();
        }
    }
}

impl EventSink for EguiEventSink {
    fn sessions_changed(&self) {}

    fn profiles_changed(&self) {}

    fn session_output(&self, session_id: &str, data: &[u8]) {
        log::debug!("session_output {session_id}: {} bytes", data.len());
        self.push(CoreEvent::SessionOutput {
            session_id: session_id.to_string(),
            data: data.to_vec(),
        });
    }

    fn session_state(&self, session_id: &str, state: &str) {
        self.push(CoreEvent::SessionState {
            session_id: session_id.to_string(),
            state: state.to_string(),
        });
    }

    fn session_connected(&self, session_id: &str) {
        self.push(CoreEvent::SessionConnected {
            session_id: session_id.to_string(),
        });
    }

    fn session_error(&self, session_id: &str, message: &str) {
        log::warn!("session_error {session_id}: {message}");
        self.push(CoreEvent::SessionError {
            session_id: session_id.to_string(),
            message: message.to_string(),
        });
    }

    fn session_auth_failed(&self, session_id: &str, event: &AuthFailedEvent) {
        log::warn!("auth_failed {session_id}: {}", event.message);
        self.push(CoreEvent::AuthFailed {
            session_id: session_id.to_string(),
            profile_id: event.profile_id.clone(),
            message: event.message.clone(),
        });
    }

    fn host_key_prompt(&self, prompt: &HostKeyPrompt) {
        log::info!(
            "hostkey prompt {}:{} {} {}",
            prompt.host, prompt.port, prompt.key_type, prompt.fingerprint
        );
        self.push(CoreEvent::HostKeyPrompt(prompt.clone()));
    }

    fn zmodem_ask_dir(&self, session_id: &str) {
        log::info!("zmodem ask dir ({session_id})");
        self.push(CoreEvent::ZmodemAskDir {
            session_id: session_id.to_string(),
        });
    }

    fn zmodem_ask_files(&self, session_id: &str) {
        log::info!("zmodem ask files ({session_id})");
        self.push(CoreEvent::ZmodemAskFiles {
            session_id: session_id.to_string(),
        });
    }

    fn zmodem_request(&self, session_id: &str) {
        log::info!("zmodem request ({session_id})");
        self.push(CoreEvent::ZmodemRequest {
            session_id: session_id.to_string(),
        });
    }

    fn zmodem_progress(&self, session_id: &str, progress: &xtshell_core::zmodem::ZmodemProgress) {
        log::debug!(
            "zmodem progress {session_id}: {} {} {}/{}",
            progress.kind, progress.name, progress.done, progress.total
        );
        self.push(CoreEvent::ZmodemProgress {
            kind: progress.kind.clone(),
            name: progress.name.clone(),
            done: progress.done,
            total: progress.total,
        });
    }

    fn zmodem_conflict(&self, session_id: &str, conflict: &xtshell_core::zmodem::ZmodemConflict) {
        log::info!("zmodem conflict {session_id}: {} -> {}", conflict.name, conflict.dest);
        self.push(CoreEvent::ZmodemConflict {
            session_id: session_id.to_string(),
            temp: conflict.temp.clone(),
            name: conflict.name.clone(),
            dest: conflict.dest.clone(),
            size: conflict.size,
        });
    }

    fn sftp_progress(&self, session_id: &str, progress: &xtshell_core::sftp::SftpProgress) {
        log::debug!(
            "sftp progress {session_id}: {} {} {}/{}",
            progress.kind, progress.name, progress.done, progress.total
        );
        self.push(CoreEvent::SftpProgress {
            session_id: session_id.to_string(),
            kind: progress.kind.clone(),
            name: progress.name.clone(),
            done: progress.done,
            total: progress.total,
        });
    }

    fn network_status(&self, session_id: &str, status: &SessionNetworkStatus) {
        self.push(CoreEvent::NetworkStatus {
            session_id: session_id.to_string(),
            status: status.clone(),
        });
    }
}

impl XtShellApp {
    pub(super) fn drain_events(&mut self) {
        let req_tx = self.req_tx.clone();
        while let Ok(event) = self.event_rx.try_recv() {
            match event {
                CoreEvent::SessionOutput { session_id, data } => {
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.session_id == session_id) {
                        if !tab.closed {
                            tab.connected = true;
                        }
                        let decoded = tab.decode_output(&data);
                        tab.backend.feed(&decoded);
                        if tab.resize_retry {
                            tab.resize_retry = false;
                            let _ = req_tx.send(UiRequest::Resize {
                                session_id: tab.session_id.clone(),
                                cols: tab.size.0 as u32,
                                rows: tab.size.1 as u32,
                            });
                        }
                    }
                }
                CoreEvent::SessionState { session_id, state } => {
                    if state == "closed" {
                        self.pending_password_saves.remove(&session_id);
                        if let Some(tab) = self.tabs.iter_mut().find(|t| t.session_id == session_id) {
                            tab.closed = true;
                            tab.connected = false;
                            tab.status = Some(tr("连接已断开").to_string());
                            if let Some(network) = tab.network_status.as_mut() {
                                network.mark_stopped();
                            }
                        }
                    }
                }
                CoreEvent::SessionError { session_id, message } => {
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.session_id == session_id) {
                        tab.backend.feed(format!("\r\n{message}\r\n").as_bytes());
                        tab.status = Some(message);
                    } else {
                        log::warn!("session error for unknown tab {session_id}: {message}");
                    }
                }
                CoreEvent::AuthFailed {
                    session_id,
                    profile_id,
                    message,
                } => {
                    self.pending_password_saves.remove(&session_id);
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.session_id == session_id) {
                        tab.status = Some(tf("认证失败: {message}", &[("message", (message).to_string())]));
                        tab.closed = true;
                        tab.connected = false;
                    }
                    if !profile_id.is_empty() {
                        let name = self.profile_name_by_id(&profile_id);
                        let remember_password = self
                            .profile_view_by_id(&profile_id)
                            .map(|profile| profile.has_password)
                            .unwrap_or(false);
                        self.auth_retry = Some(AuthRetry {
                            session_id,
                            profile_id,
                            name,
                            password: String::new(),
                            error: message,
                            remember_password,
                        });
                    }
                }
                CoreEvent::SessionConnected { session_id } => {
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.session_id == session_id) {
                        tab.connected = true;
                    }
                    if let Some(pending) = self.pending_password_saves.remove(&session_id) {
                        let profiles = self.profiles.clone();
                        let profile_id = pending.profile_id;
                        let password = pending.password;
                        let profile_id_for_log = profile_id.clone();
                        let result = self.rt.block_on(async move {
                            profiles
                                .lock()
                                .await
                                .set_profile_secret(&profile_id, Some(password), None, None)
                        });
                        match result {
                            Ok(()) => log::info!(
                                "saved new password for profile {profile_id_for_log}"
                            ),
                            Err(err) => log::warn!(
                                "failed to save new password for profile {profile_id_for_log}: {err}"
                            ),
                        }
                    }
                }
                CoreEvent::HostKeyPrompt(prompt) => {
                    if std::env::var("XTSHELL_AUTO_ACCEPT_HOSTKEY").is_ok() {
                        let resolved = self.core.host_key_gate.resolve(&prompt.session_id, true);
                        log::info!(
                            "auto-accept host key {}:{} -> resolved={resolved}",
                            prompt.host, prompt.port
                        );
                        if resolved {
                            self.focus_terminal = true;
                        }
                    } else {
                        self.hostkey_prompts.push(prompt);
                    }
                }
                CoreEvent::SftpEntries { session_id, path, entries, error } => {
                    if let Some(panel) = self.sftp.as_mut() {
                        if panel.session_id == session_id {
                            if panel.path != path {
                                panel.selected = None;
                            }
                            panel.path = path;
                            panel.path_input = panel.path.clone();
                            if let Some(error) = error {
                                panel.entries.clear();
                                panel.selected = None;
                                panel.status = tf("SFTP 错误: {error}", &[("error", (error).to_string())]);
                            } else {
                                panel.entries = entries;
                                if panel.selected.as_ref().is_some_and(|selected| {
                                    !panel.entries.iter().any(|entry| &entry.name == selected)
                                }) {
                                    panel.selected = None;
                                }
                                panel.status.clear();
                            }
                        }
                    }
                }
                CoreEvent::SftpNotice { session_id, message } => {
                    if let Some(panel) = self.sftp.as_mut() {
                        if panel.session_id == session_id {
                            panel.status = message;
                        }
                    }
                }
                CoreEvent::SftpProgress { session_id, kind, name, done, total } => {
                    if let Some(panel) = self.sftp.as_mut() {
                        if panel.session_id == session_id {
                            panel.progress = format!("{kind}: {name} {done}/{total}");
                        }
                    }
                }
                CoreEvent::ZmodemAskDir { session_id } => {
                    // Remote sz: choose the save Directory directly with the native picker.
                    self.choose_zmodem_receive_dir(session_id);
                }
                CoreEvent::ZmodemAskFiles { session_id } => {
                    // Remote rz: choose local files directly with the native picker.
                    self.choose_zmodem_send_files(session_id);
                }
                CoreEvent::ZmodemRequest { session_id } => {
                    self.zmodem_prompts.push(ZmodemPrompt::Request { session_id });
                }
                CoreEvent::ZmodemProgress { kind, name, done, total } => {
                    self.zmodem_status = format!("ZMODEM {kind}: {name} {done}/{total}");
                }
                CoreEvent::ZmodemConflict { session_id, temp, name, dest, size } => {
                    self.zmodem_status = tf("ZMODEM 冲突: {name}", &[("name", (name).to_string())]);
                    self.zmodem_prompts.push(ZmodemPrompt::Conflict {
                        session_id,
                        temp,
                        name,
                        dest,
                        size,
                    });
                }
                CoreEvent::ZmodemNotice { message } => {
                    self.zmodem_status = message;
                }
                CoreEvent::NetworkStatus { session_id, status } => {
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.session_id == session_id) {
                        if !tab.closed {
                            tab.network_status = Some(status);
                        }
                    }
                }
            }
        }
    }
}
