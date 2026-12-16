use super::*;
use super::sftp::{parent_remote_path, remote_join, show_sftp_panel_ui};

impl XtShellApp {
    pub(super) fn handle_profile_action(&mut self, ctx: &egui::Context, action: ProfileTreeAction) {
        match action {
            ProfileTreeAction::Launch { id, name } => self.add_profile_tab(ctx, id, name),
            ProfileTreeAction::Edit(profile) => {
                self.profile_form = Some(ProfileForm::from_view(&profile));
            }
            ProfileTreeAction::NewConnection { folder } => {
                self.profile_form = Some(self.new_connect_form(folder));
            }
            ProfileTreeAction::NewFolder { parent } => {
                let profiles = self.profiles.clone();
                let parent_for_expand = parent.clone();
                match self.rt.block_on(async move {
                    profiles.lock().await.create_folder("新建目录", parent)
                }) {
                    Ok(id) => {
                        log::info!("folder created: {id}");
                        if let Some(parent) = parent_for_expand {
                            self.expanded_folders.insert(parent);
                        }
                        self.status.clear();
                    }
                    Err(err) => self.status = format!("新建目录失败: {err}"),
                }
            }
            ProfileTreeAction::ToggleFolder(id) => {
                if !self.expanded_folders.remove(&id) {
                    self.expanded_folders.insert(id);
                }
            }
            ProfileTreeAction::StartRename { folder, id, value } => {
                self.sidebar_edit = Some(SidebarEdit {
                    folder,
                    id,
                    value,
                    focus_pending: true,
                });
            }
            ProfileTreeAction::CommitRename { folder, id, value } => {
                let value = value.trim().to_string();
                if value.is_empty() {
                    return;
                }
                if folder {
                    let profiles = self.profiles.clone();
                    let id_for_task = id.clone();
                    let value_for_task = value.clone();
                    match self.rt.block_on(async move {
                        profiles
                            .lock()
                            .await
                            .rename_folder(&id_for_task, &value_for_task)
                    }) {
                        Ok(()) => self.status.clear(),
                        Err(err) => self.status = format!("重命名目录失败: {err}"),
                    }
                } else {
                    let profiles = self.profiles.clone();
                    let id_for_task = id.clone();
                    let value_for_task = value.clone();
                    let result: Result<(), String> = self.rt.block_on(async move {
                        let mut store = profiles.lock().await;
                        let tree = store.tree();
                        let Some(view) = tree
                            .sessions
                            .into_iter()
                            .find(|profile| profile.id == id_for_task)
                        else {
                            return Err("档案不存在".to_string());
                        };
                        let form = ProfileForm::from_view(&view);
                        let mut req = form.to_request()?;
                        req.name = value_for_task;
                        store
                            .upsert_session(req)
                            .map(|_| ())
                            .map_err(|err| err.to_string())
                    });
                    match result {
                        Ok(()) => self.status.clear(),
                        Err(err) => self.status = format!("重命名档案失败: {err}"),
                    }
                }
            }
            ProfileTreeAction::DeleteFolder(id) => {
                let profiles = self.profiles.clone();
                match self
                    .rt
                    .block_on(async move { profiles.lock().await.delete_folder(&id) })
                {
                    Ok(()) => self.status.clear(),
                    Err(err) => self.status = format!("删除目录失败: {err}"),
                }
            }
            ProfileTreeAction::DeleteProfile(id) => self.delete_profile_by_id(id),
            ProfileTreeAction::MoveFolder { id, parent } => {
                let profiles = self.profiles.clone();
                let parent_for_expand = parent.clone();
                match self.rt.block_on(async move {
                    profiles.lock().await.move_folder(&id, parent)
                }) {
                    Ok(()) => {
                        if let Some(parent) = parent_for_expand {
                            self.expanded_folders.insert(parent);
                        }
                        self.status.clear();
                    }
                    Err(err) => self.status = format!("移动目录失败: {err}"),
                }
            }
            ProfileTreeAction::MoveProfile { id, folder } => {
                let profiles = self.profiles.clone();
                let folder_for_expand = folder.clone();
                match self.rt.block_on(async move {
                    profiles.lock().await.move_session(&id, folder)
                }) {
                    Ok(()) => {
                        if let Some(folder) = folder_for_expand {
                            self.expanded_folders.insert(folder);
                        }
                        self.status.clear();
                    }
                    Err(err) => self.status = format!("移动档案失败: {err}"),
                }
            }
        }
    }

    pub(super) fn show_sidebar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let tree = self
            .rt
            .block_on(async { self.profiles.lock().await.tree() });
        let active_protocol = self
            .tabs
            .get(self.active)
            .map(|tab| tab.protocol.clone())
            .unwrap_or_default();
        let mut profile_action: Option<ProfileTreeAction> = None;
        let mut sftp_action: Option<SftpAction> = None;
        let mut sftp_input_request: Option<SftpInputDialog> = None;
        let mut sidebar_edit = self.sidebar_edit.take();
        let mut expanded = std::mem::take(&mut self.expanded_folders);
        let mut sidebar_tab = self.sidebar_tab;
        let mut sidebar_collapsed = self.sidebar_collapsed;
        if active_protocol != "ssh" && sidebar_tab == SidebarTab::Sftp {
            sidebar_tab = SidebarTab::Sessions;
        }
        if sidebar_collapsed {
            egui::Panel::left("poc-sidebar")
                .resizable(false)
                .exact_size(26.0)
                .show(ui, |ui| {
                    if ui
                        .add(egui::Button::new("会\n话").frame(false))
                        .on_hover_text("展开侧栏")
                        .clicked()
                    {
                        sidebar_collapsed = false;
                    }
                });
        } else {
        egui::Panel::left("poc-sidebar")
            .resizable(true)
            .default_size(240.0)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if ui
                        .selectable_label(sidebar_tab == SidebarTab::Sessions, "会话")
                        .clicked()
                    {
                        sidebar_tab = SidebarTab::Sessions;
                    }
                    ui.add_enabled_ui(active_protocol == "ssh", |ui| {
                        if ui
                            .selectable_label(sidebar_tab == SidebarTab::Sftp, "SFTP")
                            .clicked()
                        {
                            sidebar_tab = SidebarTab::Sftp;
                        }
                    });
                    ui.with_layout(
                        egui::Layout::right_to_left(egui::Align::Center),
                        |ui| {
                            if ui
                                .small_button("«")
                                .on_hover_text("收起侧栏")
                                .clicked()
                            {
                                sidebar_collapsed = true;
                            }
                        },
                    );
                });
                ui.separator();
                match sidebar_tab {
                    SidebarTab::Sessions => {
                        egui::ScrollArea::vertical()
                            .id_salt("poc-profile-tree")
                            .show(ui, |ui| {
                                let has_nodes =
                                    !tree.folders.is_empty() || !tree.sessions.is_empty();
                                if !has_nodes {
                                    let hint = ui.selectable_label(
                                        false,
                                        "右键新建目录，或在新建会话时选择保存",
                                    );
                                    hint.context_menu(|ui| {
                                        if ui.button("新建连接").clicked() {
                                            profile_action = Some(
                                                ProfileTreeAction::NewConnection { folder: None },
                                            );
                                            ui.close();
                                        }
                                        if ui.button("新建目录").clicked() {
                                            profile_action = Some(
                                                ProfileTreeAction::NewFolder { parent: None },
                                            );
                                            ui.close();
                                        }
                                    });
                                } else {
                                    show_profile_tree_ui(
                                        ui,
                                        &tree,
                                        None,
                                        0,
                                        &mut expanded,
                                        &mut sidebar_edit,
                                        &mut profile_action,
                                    );
                                }
                                let blank = ui.allocate_response(
                                    egui::vec2(ui.available_width(), 96.0),
                                    egui::Sense::click(),
                                );
                                if let Some(payload) =
                                    blank.dnd_release_payload::<DragItem>()
                                {
                                    match payload.as_ref() {
                                        DragItem::Folder(id) => {
                                            profile_action =
                                                Some(ProfileTreeAction::MoveFolder {
                                                    id: id.clone(),
                                                    parent: None,
                                                });
                                        }
                                        DragItem::Profile(id) => {
                                            profile_action =
                                                Some(ProfileTreeAction::MoveProfile {
                                                    id: id.clone(),
                                                    folder: None,
                                                });
                                        }
                                    }
                                }
                                blank.context_menu(|ui| {
                                    if ui.button("新建连接").clicked() {
                                        profile_action = Some(
                                            ProfileTreeAction::NewConnection { folder: None },
                                        );
                                        ui.close();
                                    }
                                    if ui.button("新建目录").clicked() {
                                        profile_action = Some(
                                            ProfileTreeAction::NewFolder { parent: None },
                                        );
                                        ui.close();
                                    }
                                });
                            });
                    }
                    SidebarTab::Sftp => {
                        if active_protocol != "ssh" {
                            ui.label("当前会话不支持 SFTP（仅 SSH）");
                        } else if let Some(panel) = self.sftp.as_mut() {
                            let (action, input) = show_sftp_panel_ui(ui, panel);
                            if action.is_some() {
                                sftp_action = action;
                            }
                            if input.is_some() {
                                sftp_input_request = input;
                            }
                        } else {
                            ui.label("点击工具栏「SFTP」按钮连接");
                        }
                    }
                }
            });
        }
        self.sidebar_edit = sidebar_edit;
        self.expanded_folders = expanded;
        self.sidebar_tab = sidebar_tab;
        self.sidebar_collapsed = sidebar_collapsed;

        if let Some(panel) = self.sftp.as_mut() {
            if let Some(dialog) = sftp_input_request.take() {
                panel.input_dialog = Some(dialog);
            }
            if let Some(mut dialog) = panel.input_dialog.take() {
                let mut open = true;
                let mut confirm = false;
                let mut cancel = false;
                egui::Window::new(dialog.title.as_str())
                    .collapsible(false)
                    .resizable(false)
                    .open(&mut open)
                    .show(ctx, |ui| {
                        ui.label(&dialog.message);
                        let response =
                            ui.add(egui::TextEdit::singleline(&mut dialog.value));
                        if dialog.focus_pending {
                            response.request_focus();
                            dialog.focus_pending = false;
                        }
                        if !dialog.error.is_empty() {
                            ui.colored_label(
                                egui::Color32::from_rgb(255, 120, 120),
                                &dialog.error,
                            );
                        }
                        ui.horizontal(|ui| {
                            if ui.button("取消").clicked() {
                                cancel = true;
                            }
                            if ui
                                .add(
                                    egui::Button::new("确定")
                                        .fill(ui.visuals().selection.bg_fill),
                                )
                                .clicked()
                            {
                                confirm = true;
                            }
                        });
                    });
                if confirm {
                    let value = dialog.value.trim().to_string();
                    if value.is_empty() {
                        dialog.error = "名称不能为空".to_string();
                        dialog.focus_pending = true;
                        panel.input_dialog = Some(dialog);
                    } else {
                        match dialog.kind {
                            SftpInputKind::Mkdir => {
                                sftp_action = Some(SftpAction::Mkdir(value));
                            }
                            SftpInputKind::Rename { remote } => {
                                let parent = parent_remote_path(&remote);
                                let new_remote = remote_join(&parent, &value);
                                sftp_action = Some(SftpAction::Rename {
                                    old: remote,
                                    new: new_remote,
                                });
                            }
                        }
                    }
                } else if open && !cancel {
                    panel.input_dialog = Some(dialog);
                }
            }
        }
        if let Some(action) = sftp_action {
            self.handle_sftp_action(action);
        }
        if let Some(action) = profile_action {
            self.handle_profile_action(ctx, action);
        }
    }
}

fn show_sidebar_edit(
    ui: &mut egui::Ui,
    sidebar_edit: &mut Option<SidebarEdit>,
    folder: bool,
    id: &str,
    action: &mut Option<ProfileTreeAction>,
) {
    let mut commit: Option<String> = None;
    let mut cancel = false;
    if let Some(edit) = sidebar_edit.as_mut() {
        let response = ui.add(
            egui::TextEdit::singleline(&mut edit.value).desired_width(120.0),
        );
        if edit.focus_pending {
            response.request_focus();
            edit.focus_pending = false;
        }
        let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
        let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
        if escape {
            cancel = true;
        } else if enter || response.lost_focus() {
            let value = edit.value.trim().to_string();
            if value.is_empty() {
                cancel = true;
            } else {
                commit = Some(value);
            }
        }
    }
    if let Some(value) = commit {
        *action = Some(ProfileTreeAction::CommitRename {
            folder,
            id: id.to_string(),
            value,
        });
        *sidebar_edit = None;
    } else if cancel {
        *sidebar_edit = None;
    }
}

fn show_profile_tree_ui(
    ui: &mut egui::Ui,
    tree: &ProfilesTree,
    parent: Option<&str>,
    depth: usize,
    expanded: &mut HashSet<String>,
    sidebar_edit: &mut Option<SidebarEdit>,
    action: &mut Option<ProfileTreeAction>,
) {
    let mut folders: Vec<&ProfileFolder> = tree
        .folders
        .iter()
        .filter(|folder| folder.parent.as_deref() == parent)
        .collect();
    folders.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    let mut sessions: Vec<&ProfileSessionView> = tree
        .sessions
        .iter()
        .filter(|profile| profile.folder.as_deref() == parent)
        .collect();
    sessions.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));

    for folder in folders {
        let is_expanded = expanded.contains(&folder.id);
        let drag_response = ui
            .dnd_drag_source(
                ui.scope_id().with(("poc-folder-drag", folder.id.as_str())),
                DragItem::Folder(folder.id.clone()),
                |ui| {
                    ui.horizontal(|ui| {
                        ui.add_space(8.0 + depth as f32 * 14.0);
                        let caret = if is_expanded { "▾" } else { "▸" };
                        if ui
                            .add(egui::Label::new(caret).sense(egui::Sense::click()))
                            .clicked()
                        {
                            *action =
                                Some(ProfileTreeAction::ToggleFolder(folder.id.clone()));
                        }
                        let editing = sidebar_edit
                            .as_ref()
                            .map(|edit| edit.folder && edit.id == folder.id)
                            .unwrap_or(false);
                        if editing {
                            show_sidebar_edit(ui, sidebar_edit, true, &folder.id, action);
                        } else {
                            let name_response =
                                ui.selectable_label(false, format!("📁 {}", folder.name));
                            if name_response.double_clicked() {
                                *action = Some(ProfileTreeAction::StartRename {
                                    folder: true,
                                    id: folder.id.clone(),
                                    value: folder.name.clone(),
                                });
                            }
                            name_response.context_menu(|ui| {
                                if ui.button("新建连接").clicked() {
                                    *action = Some(ProfileTreeAction::NewConnection {
                                        folder: Some(folder.id.clone()),
                                    });
                                    ui.close();
                                }
                                if ui.button("新建目录").clicked() {
                                    *action = Some(ProfileTreeAction::NewFolder {
                                        parent: Some(folder.id.clone()),
                                    });
                                    ui.close();
                                }
                                if ui.button("重命名").clicked() {
                                    *action = Some(ProfileTreeAction::StartRename {
                                        folder: true,
                                        id: folder.id.clone(),
                                        value: folder.name.clone(),
                                    });
                                    ui.close();
                                }
                                if ui.button("删除").clicked() {
                                    *action = Some(ProfileTreeAction::DeleteFolder(
                                        folder.id.clone(),
                                    ));
                                    ui.close();
                                }
                            });
                            let child_count = tree
                                .folders
                                .iter()
                                .filter(|child| {
                                    child.parent.as_deref() == Some(folder.id.as_str())
                                })
                                .count()
                                + tree
                                    .sessions
                                    .iter()
                                    .filter(|profile| {
                                        profile.folder.as_deref()
                                            == Some(folder.id.as_str())
                                    })
                                    .count();
                            if child_count > 0 {
                                ui.add(egui::Label::new(
                                    egui::RichText::new(child_count.to_string())
                                        .weak()
                                        .small(),
                                ));
                            }
                        }
                    });
                },
            )
            .response;
        if let Some(payload) = drag_response.dnd_release_payload::<DragItem>() {
            match payload.as_ref() {
                DragItem::Folder(dragged) if dragged != &folder.id => {
                    *action = Some(ProfileTreeAction::MoveFolder {
                        id: dragged.clone(),
                        parent: Some(folder.id.clone()),
                    });
                }
                DragItem::Profile(id) => {
                    *action = Some(ProfileTreeAction::MoveProfile {
                        id: id.clone(),
                        folder: Some(folder.id.clone()),
                    });
                }
                _ => {}
            }
        }
        if is_expanded {
            show_profile_tree_ui(
                ui,
                tree,
                Some(folder.id.as_str()),
                depth + 1,
                expanded,
                sidebar_edit,
                action,
            );
        }
    }

    for profile in sessions {
        let _ = ui.dnd_drag_source(
            ui.scope_id().with(("poc-profile-drag", profile.id.as_str())),
            DragItem::Profile(profile.id.clone()),
            |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(8.0 + depth as f32 * 14.0 + 14.0);
                    let tag = match profile.protocol.as_str() {
                        "ssh" => "SSH",
                        "telnet" => "TEL",
                        "serial" => "SER",
                        "local" => "LOC",
                        _ => "?",
                    };
                    ui.add(egui::Label::new(
                        egui::RichText::new(tag)
                            .small()
                            .strong()
                            .color(ui.visuals().hyperlink_color),
                    ));
                    let editing = sidebar_edit
                        .as_ref()
                        .map(|edit| !edit.folder && edit.id == profile.id)
                        .unwrap_or(false);
                    if editing {
                        show_sidebar_edit(ui, sidebar_edit, false, &profile.id, action);
                    } else {
                        let name_response =
                            ui.selectable_label(false, profile.name.as_str());
                        if name_response.double_clicked() {
                            *action = Some(ProfileTreeAction::Launch {
                                id: profile.id.clone(),
                                name: profile.name.clone(),
                            });
                        }
                        name_response.context_menu(|ui| {
                            if ui.button("连接").clicked() {
                                *action = Some(ProfileTreeAction::Launch {
                                    id: profile.id.clone(),
                                    name: profile.name.clone(),
                                });
                                ui.close();
                            }
                            if ui.button("编辑").clicked() {
                                *action = Some(ProfileTreeAction::Edit(profile.clone()));
                                ui.close();
                            }
                            if ui.button("重命名").clicked() {
                                *action = Some(ProfileTreeAction::StartRename {
                                    folder: false,
                                    id: profile.id.clone(),
                                    value: profile.name.clone(),
                                });
                                ui.close();
                            }
                            if ui.button("删除").clicked() {
                                *action = Some(ProfileTreeAction::DeleteProfile(
                                    profile.id.clone(),
                                ));
                                ui.close();
                            }
                        });
                    }
                });
            },
        );
    }
}

