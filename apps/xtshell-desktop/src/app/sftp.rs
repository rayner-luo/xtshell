use super::*;
use super::menu::{context_menu_row, menu_popup_style};

impl XtShellApp {
    pub(super) fn open_sftp(&mut self) {
        let Some(tab) = self.tabs.get(self.active) else {
            self.status = tr("没有活动会话").to_string();
            return;
        };
        let session_id = tab.session_id.clone();
        let path = "/".to_string();
        self.sftp = Some(SftpPanel::new(session_id.clone(), path.clone()));
        self.spawn_sftp_job(SftpJob::Connect { session_id, path });
    }
    pub(super) fn spawn_sftp_job(&self, job: SftpJob) {
        let sftp = self.core.sftp.clone();
        let events = self.core.events.clone();
        let tx = self.event_tx.clone();
        let ctx = self.ctx.clone();
        self.rt.spawn(async move {
            match job {
                SftpJob::Connect { session_id, path } => {
                    let result =
                        xtshell_core::sftp::connect(&sftp, &session_id, Some(path.clone())).await;
                    let event = match result {
                        Ok((path, entries)) => CoreEvent::SftpEntries {
                            session_id,
                            path,
                            entries,
                            error: None,
                        },
                        Err(err) => CoreEvent::SftpEntries {
                            session_id,
                            path,
                            entries: Vec::new(),
                            error: Some(err.to_string()),
                        },
                    };
                    let _ = tx.send(event);
                }
                SftpJob::List { session_id, path } => {
                    let result = xtshell_core::sftp::list(&sftp, &session_id, &path).await;
                    let event = match result {
                        Ok(entries) => CoreEvent::SftpEntries {
                            session_id,
                            path,
                            entries,
                            error: None,
                        },
                        Err(err) => CoreEvent::SftpEntries {
                            session_id,
                            path,
                            entries: Vec::new(),
                            error: Some(err.to_string()),
                        },
                    };
                    let _ = tx.send(event);
                }
                SftpJob::Mkdir { session_id, dir, refresh_path } => {
                    match xtshell_core::sftp::mkdir(&sftp, &session_id, &dir).await {
                        Ok(()) => {
                            let _ = tx.send(CoreEvent::SftpNotice {
                                session_id: session_id.clone(),
                                message: tf("已创建目录 {dir}", &[("dir", (dir).to_string())]),
                            });
                            if !refresh_path.is_empty() {
                                match xtshell_core::sftp::list(&sftp, &session_id, &refresh_path).await {
                                    Ok(entries) => {
                                        let _ = tx.send(CoreEvent::SftpEntries {
                                            session_id,
                                            path: refresh_path,
                                            entries,
                                            error: None,
                                        });
                                    }
                                    Err(err) => {
                                        let _ = tx.send(CoreEvent::SftpNotice {
                                            session_id,
                                            message: tf("刷新失败: {err}", &[("err", (err).to_string())]),
                                        });
                                    }
                                }
                            }
                        }
                        Err(err) => {
                            let _ = tx.send(CoreEvent::SftpNotice {
                                session_id,
                                message: tf("新建目录失败: {err}", &[("err", (err).to_string())]),
                            });
                        }
                    }
                }
                SftpJob::Rename { session_id, old, new, refresh_path } => {
                    match xtshell_core::sftp::rename(&sftp, &session_id, &old, &new).await {
                        Ok(()) => {
                            let _ = tx.send(CoreEvent::SftpNotice {
                                session_id: session_id.clone(),
                                message: tf("已重命名 {old} -> {new}", &[("old", (old).to_string()), ("new", (new).to_string())]),
                            });
                            if !refresh_path.is_empty() {
                                match xtshell_core::sftp::list(&sftp, &session_id, &refresh_path).await {
                                    Ok(entries) => {
                                        let _ = tx.send(CoreEvent::SftpEntries {
                                            session_id,
                                            path: refresh_path,
                                            entries,
                                            error: None,
                                        });
                                    }
                                    Err(err) => {
                                        let _ = tx.send(CoreEvent::SftpNotice {
                                            session_id,
                                            message: tf("刷新失败: {err}", &[("err", (err).to_string())]),
                                        });
                                    }
                                }
                            }
                        }
                        Err(err) => {
                            let _ = tx.send(CoreEvent::SftpNotice {
                                session_id,
                                message: tf("重命名失败: {err}", &[("err", (err).to_string())]),
                            });
                        }
                    }
                }
                SftpJob::Remove { session_id, remote, is_dir, refresh_path } => {
                    match xtshell_core::sftp::remove(&sftp, &session_id, &remote, is_dir).await {
                        Ok(()) => {
                            let _ = tx.send(CoreEvent::SftpNotice {
                                session_id: session_id.clone(),
                                message: tf("已删除 {remote}", &[("remote", (remote).to_string())]),
                            });
                            if !refresh_path.is_empty() {
                                match xtshell_core::sftp::list(&sftp, &session_id, &refresh_path).await {
                                    Ok(entries) => {
                                        let _ = tx.send(CoreEvent::SftpEntries {
                                            session_id,
                                            path: refresh_path,
                                            entries,
                                            error: None,
                                        });
                                    }
                                    Err(err) => {
                                        let _ = tx.send(CoreEvent::SftpNotice {
                                            session_id,
                                            message: tf("刷新失败: {err}", &[("err", (err).to_string())]),
                                        });
                                    }
                                }
                            }
                        }
                        Err(err) => {
                            let _ = tx.send(CoreEvent::SftpNotice {
                                session_id,
                                message: tf("删除失败: {err}", &[("err", (err).to_string())]),
                            });
                        }
                    }
                }
                SftpJob::Upload { session_id, remote_dir, local, overwrite } => {
                    let policy = if overwrite { "overwrite" } else { "skip" };
                    let result = xtshell_core::sftp::upload(
                        &*events,
                        &sftp,
                        &session_id,
                        &remote_dir,
                        &[local.clone()],
                        policy,
                    )
                    .await;
                    match result {
                        Ok((done, skipped)) => {
                            let _ = tx.send(CoreEvent::SftpNotice {
                                session_id: session_id.clone(),
                                message: tf("上传完成: done={done} skipped={skipped}", &[("done", (done).to_string()), ("skipped", (skipped).to_string())]),
                            });
                            match xtshell_core::sftp::list(&sftp, &session_id, &remote_dir).await {
                                Ok(entries) => {
                                    let _ = tx.send(CoreEvent::SftpEntries {
                                        session_id,
                                        path: remote_dir,
                                        entries,
                                        error: None,
                                    });
                                }
                                Err(err) => {
                                    let _ = tx.send(CoreEvent::SftpNotice {
                                        session_id,
                                        message: tf("刷新失败: {err}", &[("err", (err).to_string())]),
                                    });
                                }
                            }
                        }
                        Err(err) => {
                            let _ = tx.send(CoreEvent::SftpNotice {
                                session_id,
                                message: tf("上传失败: {err}", &[("err", (err).to_string())]),
                            });
                        }
                    }
                }
                SftpJob::Download { session_id, remote, local } => {
                    match xtshell_core::sftp::download(
                        &*events,
                        &sftp,
                        &session_id,
                        &remote,
                        &local,
                    )
                    .await
                    {
                        Ok(n) => {
                            let _ = tx.send(CoreEvent::SftpNotice {
                                session_id,
                                message: tf("下载完成: {n} 字节 -> {local}", &[("n", (n).to_string()), ("local", (local).to_string())]),
                            });
                        }
                        Err(err) => {
                            let _ = tx.send(CoreEvent::SftpNotice {
                                session_id,
                                message: tf("下载失败: {err}", &[("err", (err).to_string())]),
                            });
                        }
                    }
                }
                SftpJob::Disconnect { session_id } => {
                    xtshell_core::sftp::disconnect(&sftp, &session_id).await;
                }
            }
            ctx.request_repaint();
        });
    }
    pub(super) fn handle_sftp_action(&mut self, action: SftpAction) {
        if let SftpAction::Close = &action {
            if let Some(panel) = self.sftp.take() {
                self.spawn_sftp_job(SftpJob::Disconnect {
                    session_id: panel.session_id,
                });
            }
            return;
        }
        let Some(panel) = self.sftp.as_mut() else {
            return;
        };
        let session_id = panel.session_id.clone();
        let current_path = panel.path.trim().to_string();
        let current_path = if current_path.is_empty() {
            "/".to_string()
        } else {
            current_path
        };
        let job = match action {
            SftpAction::Close => None,
            SftpAction::Up => {
                let path = parent_remote_path(&current_path);
                panel.selected = None;
                panel.path = path.clone();
                panel.path_input = path.clone();
                panel.status = tr("加载中…").to_string();
                Some(SftpJob::List {
                    session_id,
                    path,
                })
            }
            SftpAction::OpenDir(path) => {
                panel.selected = None;
                panel.path = path.clone();
                panel.path_input = path.clone();
                panel.status = tr("加载中…").to_string();
                Some(SftpJob::List {
                    session_id,
                    path,
                })
            }
            SftpAction::Mkdir(name) => {
                let name = name.trim().to_string();
                if name.is_empty() {
                    panel.status = tr("目录名不能为空").to_string();
                    None
                } else {
                    let dir = remote_join(&current_path, &name);
                    panel.status = tf("创建目录 {dir}…", &[("dir", (dir).to_string())]);
                    Some(SftpJob::Mkdir {
                        session_id,
                        dir,
                        refresh_path: current_path,
                    })
                }
            }
            SftpAction::Rename { old, new } => {
                panel.status = tf("重命名 {old}…", &[("old", (old).to_string())]);
                Some(SftpJob::Rename {
                    session_id,
                    old,
                    new,
                    refresh_path: current_path,
                })
            }
            SftpAction::Remove { remote, is_dir } => {
                panel.status = tf("删除 {remote}…", &[("remote", (remote).to_string())]);
                Some(SftpJob::Remove {
                    session_id,
                    remote,
                    is_dir,
                    refresh_path: current_path,
                })
            }
            SftpAction::Upload { local, overwrite } => {
                let local = local.trim().to_string();
                if local.is_empty() {
                    panel.status = tr("本地路径不能为空").to_string();
                    None
                } else {
                    panel.status = tf("上传 {local}…", &[("local", (local).to_string())]);
                    Some(SftpJob::Upload {
                        session_id,
                        remote_dir: current_path,
                        local,
                        overwrite,
                    })
                }
            }
            SftpAction::Download { remote, local } => {
                let remote = remote.trim().to_string();
                let local = local.trim().to_string();
                if remote.is_empty() || local.is_empty() {
                    panel.status = tr("远端/本地路径不能为空").to_string();
                    None
                } else {
                    panel.status = tf("下载 {remote}…", &[("remote", (remote).to_string())]);
                    Some(SftpJob::Download {
                        session_id,
                        remote,
                        local,
                    })
                }
            }
        };
        if let Some(job) = job {
            self.spawn_sftp_job(job);
        }
    }
}

pub(super) fn show_sftp_panel_ui(
    ui: &mut egui::Ui,
    panel: &mut SftpPanel,
) -> (Option<SftpAction>, Option<SftpInputDialog>) {
    let mut sftp_action: Option<SftpAction> = None;
    let mut sftp_input_request: Option<SftpInputDialog> = None;
    macro_rules! sftp_dir_menu {
        ($ui:expr, $action:ident, $request:ident) => {{
            let ui = $ui;
            menu_popup_style(ui);
            if context_menu_row(ui, "📤", tr("上传文件…"), false) {
                if let Some(local) = rfd::FileDialog::new().pick_file() {
                    $action = Some(SftpAction::Upload {
                        local: local.to_string_lossy().into_owned(),
                        overwrite: true,
                    });
                }
                ui.close();
            }
            if context_menu_row(ui, "📁", tr("新建目录"), false) {
                $request = Some(SftpInputDialog {
                    title: tr("新建目录").to_string(),
                    message: tr("目录名：").to_string(),
                    value: String::new(),
                    kind: SftpInputKind::Mkdir,
                    error: String::new(),
                    focus_pending: true,
                });
                ui.close();
            }
        }};
    }
    let path_response = ui.add(
        egui::TextEdit::singleline(&mut panel.path_input)
            .id_salt("poc-sftp-path-input")
            .hint_text("/")
            .desired_width(ui.available_width()),
    );
    if path_response.lost_focus() {
        if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            let path = panel.path_input.trim();
            let path = if path.is_empty() { "/" } else { path }.to_string();
            sftp_action = Some(SftpAction::OpenDir(path));
        } else {
            panel.path_input = panel.path.clone();
        }
    }
    if !panel.status.is_empty() {
        ui.colored_label(egui::Color32::from_rgb(255, 170, 80), &panel.status);
    }
    if !panel.progress.is_empty() {
        ui.label(&panel.progress);
    }
    ui.separator();
    let list_height = ui.available_height();
    let path = panel.path.clone();
    let entries = panel.entries.clone();
    let mut selected = panel.selected.clone();
    egui::ScrollArea::vertical()
        .id_salt("poc-sftp-list")
        .max_height(list_height)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if path != "/" {
                // Parent shortcut also behaves as a full-width clickable row.
                let (rect, response) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), 20.0),
                    egui::Sense::click(),
                );
                if response.hovered() {
                    ui.painter().rect_filled(
                        rect,
                        egui::CornerRadius::same(3),
                        ui.visuals().widgets.hovered.weak_bg_fill,
                    );
                }
                let mut row_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(rect.shrink2(egui::vec2(6.0, 0.0)))
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                );
                row_ui.add(egui::Label::new("📁 .."));
                if response.double_clicked() {
                    sftp_action = Some(SftpAction::Up);
                }
            }
            for entry in &entries {
                let remote = remote_join(&path, &entry.name);
                let icon = if entry.is_dir { "📁" } else { "📄" };
                let (rect, response) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), 20.0),
                    egui::Sense::click(),
                );
                let is_selected = selected.as_deref() == Some(entry.name.as_str());
                if is_selected {
                    ui.painter().rect_filled(
                        rect,
                        egui::CornerRadius::same(3),
                        ui.visuals().selection.bg_fill,
                    );
                } else if response.hovered() {
                    ui.painter().rect_filled(
                        rect,
                        egui::CornerRadius::same(3),
                        ui.visuals().widgets.hovered.weak_bg_fill,
                    );
                }
                let mut row_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(rect.shrink2(egui::vec2(6.0, 0.0)))
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                );
                row_ui.spacing_mut().item_spacing.x = 6.0;
                row_ui.add(egui::Label::new(format!("{icon} {}", entry.name)));
                row_ui.with_layout(
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        let size = if entry.is_dir {
                            String::new()
                        } else {
                            format_size(entry.size)
                        };
                        ui.add(egui::Label::new(size));
                    },
                );
                let clicked = response.clicked();
                let secondary_clicked = response.secondary_clicked();
                let double_clicked = response.double_clicked();
                if clicked || secondary_clicked {
                    selected = Some(entry.name.clone());
                }
                if double_clicked && entry.is_dir {
                    sftp_action = Some(SftpAction::OpenDir(remote.clone()));
                }
                response.context_menu(|ui| {
                    menu_popup_style(ui);
                    if !entry.is_dir && context_menu_row(ui, "📥", tr("下载"), false) {
                        if let Some(local) = rfd::FileDialog::new()
                            .set_file_name(&entry.name)
                            .save_file()
                        {
                            sftp_action = Some(SftpAction::Download {
                                remote: remote.clone(),
                                local: local.to_string_lossy().into_owned(),
                            });
                        }
                        ui.close();
                    }
                    if context_menu_row(ui, "✏", tr("重命名"), false) {
                        sftp_input_request = Some(SftpInputDialog {
                            title: tr("重命名").to_string(),
                            message: tr("新名称：").to_string(),
                            value: entry.name.clone(),
                            kind: SftpInputKind::Rename {
                                remote: remote.clone(),
                            },
                            error: String::new(),
                            focus_pending: true,
                        });
                        ui.close();
                    }
                    if context_menu_row(ui, "🗑", tr("删除"), true) {
                        sftp_action = Some(SftpAction::Remove {
                            remote: remote.clone(),
                            is_dir: entry.is_dir,
                        });
                        ui.close();
                    }
                    let _ = ui.separator();
                    sftp_dir_menu!(ui, sftp_action, sftp_input_request);
                });
            }
            if entries.is_empty() {
                let empty_response =
                    ui.add(egui::Label::new(tr("空目录")).sense(egui::Sense::click()));
                empty_response.context_menu(|ui| {
                    sftp_dir_menu!(ui, sftp_action, sftp_input_request);
                });
            }
            // Make the unused area below the entries (or the whole empty directory
            // view) an interactive background so right-click offers upload/mkdir.
            let blank_height = ui
                .available_height()
                .clamp(24.0, list_height.max(24.0));
            let (_, blank_response) = ui.allocate_exact_size(
                egui::vec2(ui.available_width(), blank_height),
                egui::Sense::click(),
            );
            if blank_response.clicked() || blank_response.secondary_clicked() {
                selected = None;
            }
            blank_response.context_menu(|ui| {
                sftp_dir_menu!(ui, sftp_action, sftp_input_request);
            });
        });
    panel.selected = selected;
    (sftp_action, sftp_input_request)
}

fn format_size(size: u64) -> String {
    if size < 1024 {
        format!("{size} B")
    } else if size < 1024 * 1024 {
        format!("{:.1}K", size as f64 / 1024.0)
    } else {
        format!("{:.1}M", size as f64 / 1024.0 / 1024.0)
    }
}

pub(super) fn remote_join(dir: &str, name: &str) -> String {
    if dir.ends_with('/') {
        format!("{dir}{name}")
    } else {
        format!("{dir}/{name}")
    }
}

pub(super) fn parent_remote_path(path: &str) -> String {
    let trimmed = path.trim_end_matches('/');
    if trimmed.is_empty() {
        return "/".to_string();
    }
    match trimmed.rfind('/') {
        Some(0) | None => "/".to_string(),
        Some(index) => trimmed[..index].to_string(),
    }
}

