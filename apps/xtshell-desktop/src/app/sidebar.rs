use super::*;
use super::sftp::{parent_remote_path, remote_join, show_sftp_panel_ui};
use super::menu::{context_menu_row, icon_accent, menu_popup_style};
use super::theme::{dialog_button, dialog_footer};

const RAIL_WIDTH: f32 = 44.0;
const RAIL_TAB_HEIGHT: f32 = 92.0;
const SIDEBAR_MIN_WIDTH: f32 = 96.0;
const SIDEBAR_RESIZE_HANDLE_HALF_WIDTH: f32 = 6.0;

fn sidebar_width_from_drag(pointer_x: f32, grab_offset: f32, max_width: f32) -> f32 {
    let max_width = max_width.max(SIDEBAR_MIN_WIDTH);
    (pointer_x + grab_offset).clamp(SIDEBAR_MIN_WIDTH, max_width)
}

/// Invisible, topmost drag strip for resizing the expanded sidebar.
///
/// egui's built-in Panel resize handle is only a few pixels wide and its
/// interaction is registered before the terminal/central panel contents. On
/// macOS (and when a terminal tab is active) the terminal's input area can win
/// hit-testing on the right half of that handle, so only dragging the left
/// side works. Keeping an explicit overlay above the background layer makes
/// the whole strip reliably draggable on every platform.
fn sidebar_resize_handle(
    ctx: &egui::Context,
    panel_rect: egui::Rect,
    max_width: f32,
    sidebar_width: &mut f32,
) {
    let right = panel_rect.right();
    let handle_rect = egui::Rect::from_min_max(
        egui::pos2(right - SIDEBAR_RESIZE_HANDLE_HALF_WIDTH, panel_rect.top()),
        egui::pos2(right + SIDEBAR_RESIZE_HANDLE_HALF_WIDTH, panel_rect.bottom()),
    );
    let offset_id = egui::Id::unique("xtshell-sidebar-resize-handle-offset");
    let response = egui::Area::new(egui::Id::unique("xtshell-sidebar-resize-handle"))
        .order(egui::Order::Middle)
        .fixed_pos(handle_rect.min)
        .constrain(false)
        .movable(false)
        .interactable(true)
        .show(ctx, |ui| ui.allocate_rect(handle_rect, egui::Sense::drag()))
        .inner;

    if response.hovered() || response.dragged() {
        ctx.set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    }
    if response.drag_started() {
        let press_origin = ctx.input(|input| input.pointer.press_origin());
        if let Some(origin) = press_origin.or_else(|| response.interact_pointer_pos()) {
            ctx.data_mut(|data| {
                data.insert_temp(offset_id, *sidebar_width - origin.x);
            });
        }
    }
    if response.dragged() {
        if let Some(pointer) = response.interact_pointer_pos() {
            let grab_offset = ctx
                .data(|data| data.get_temp::<f32>(offset_id))
                .unwrap_or(*sidebar_width - pointer.x);
            let new_width = sidebar_width_from_drag(pointer.x, grab_offset, max_width);
            if (new_width - *sidebar_width).abs() > 0.01 {
                *sidebar_width = new_width;
                ctx.request_repaint();
            }
        }
    }
    if response.drag_stopped() {
        ctx.data_mut(|data| data.remove_temp::<f32>(offset_id));
    }
}

/// Persistent vertical sidebar rail tab: icon over vertically stacked text.
fn sidebar_rail_tab(
    ui: &mut egui::Ui,
    icon: &str,
    label: &str,
    active: bool,
    enabled: bool,
) -> bool {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(width, RAIL_TAB_HEIGHT),
        egui::Sense::hover(),
    );
    let pointer_inside = ui.rect_contains_pointer(rect);
    let visuals = ui.visuals().clone();
    if enabled && (active || pointer_inside) {
        let fill = if active {
            visuals.selection.bg_fill
        } else {
            visuals.widgets.hovered.bg_fill
        };
        ui.painter().rect_filled(
            rect.shrink2(egui::vec2(2.0, 2.0)),
            egui::CornerRadius::same(4),
            fill,
        );
    }
    let text_color = if enabled {
        visuals.text_color()
    } else {
        visuals.weak_text_color()
    };
    let painter = ui.painter();
    let icon_galley = painter.layout_no_wrap(
        icon.to_string(),
        egui::FontId::proportional(15.0),
        text_color,
    );
    let icon_center = egui::pos2(rect.center().x, rect.center().y + 20.0);
    let icon_shape = egui::epaint::TextShape::new(
        icon_center - icon_galley.size() * 0.5,
        icon_galley,
        text_color,
    )
    .with_angle_and_anchor(-std::f32::consts::FRAC_PI_2, egui::Align2::CENTER_CENTER);
    painter.add(egui::Shape::Text(icon_shape));
    let galley = painter.layout_no_wrap(
        label.to_string(),
        egui::FontId::proportional(12.0),
        text_color,
    );
    let label_center = egui::pos2(rect.center().x, rect.center().y - 12.0);
    let text_shape = egui::epaint::TextShape::new(
        label_center - galley.size() * 0.5,
        galley,
        text_color,
    )
    .with_angle_and_anchor(-std::f32::consts::FRAC_PI_2, egui::Align2::CENTER_CENTER);
    painter.add(egui::Shape::Text(text_shape));
    if enabled {
        ui.interact(
            rect,
            ui.scope_id().with(("xtshell-rail-tab", label)),
            egui::Sense::click(),
        )
        .on_hover_text(label)
        .clicked()
    } else {
        false
    }
}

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
                    profiles.lock().await.create_folder(tr("新建目录"), parent)
                }) {
                    Ok(id) => {
                        log::info!("folder created: {id}");
                        if let Some(parent) = parent_for_expand {
                            self.expanded_folders.insert(parent);
                        }
                        self.status.clear();
                    }
                    Err(err) => self.status = tf("新建目录失败: {err}", &[("err", (err).to_string())]),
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
                        Err(err) => self.status = tf("重命名目录失败: {err}", &[("err", (err).to_string())]),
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
                            return Err(tr("档案不存在").to_string());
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
                        Err(err) => self.status = tf("重命名档案失败: {err}", &[("err", (err).to_string())]),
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
                    Err(err) => self.status = tf("删除目录失败: {err}", &[("err", (err).to_string())]),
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
                    Err(err) => self.status = tf("移动目录失败: {err}", &[("err", (err).to_string())]),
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
                    Err(err) => self.status = tf("移动档案失败: {err}", &[("err", (err).to_string())]),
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
        let folder_icon = self.toolbar_icons.folder.clone();
        let mut expanded = std::mem::take(&mut self.expanded_folders);
        let mut sidebar_tab = self.sidebar_tab;
        let mut sidebar_collapsed = self.sidebar_collapsed;
        let mut sftp_connect_requested = false;
        if active_protocol != "ssh" && sidebar_tab == SidebarTab::Sftp {
            sidebar_tab = SidebarTab::Sessions;
        }
        egui::Panel::left("xtshell-sidebar-rail")
            .resizable(false)
            .exact_size(RAIL_WIDTH)
            .frame(
                egui::Frame::side_top_panel(ui.style())
                    .inner_margin(egui::Margin::symmetric(4, 4)),
            )
            .show(ui, |ui| {
                let rail_width = ui.available_width();
                let collapse_label = if sidebar_collapsed { "»" } else { "«" };
                let collapse_tip = if sidebar_collapsed { tr("展开侧栏") } else { tr("收起侧栏") };
                if ui
                    .add_sized(
                        egui::vec2(rail_width, 30.0),
                        egui::Button::new(
                            egui::RichText::new(collapse_label)
                                .size(15.0)
                                .color(ui.visuals().hyperlink_color),
                        )
                        .frame(false),
                    )
                    .on_hover_text(collapse_tip)
                    .clicked()
                {
                    sidebar_collapsed = !sidebar_collapsed;
                }
                ui.add_space(4.0);
                if sidebar_rail_tab(
                    ui,
                    "👤",
                    tr("会话"),
                    sidebar_tab == SidebarTab::Sessions,
                    true,
                ) {
                    sidebar_tab = SidebarTab::Sessions;
                    sidebar_collapsed = false;
                }
                ui.add_space(4.0);
                if sidebar_rail_tab(
                    ui,
                    "🌐",
                    "SFTP",
                    sidebar_tab == SidebarTab::Sftp,
                    active_protocol == "ssh",
                ) {
                    sidebar_tab = SidebarTab::Sftp;
                    sidebar_collapsed = false;
                    if active_protocol == "ssh" {
                        sftp_connect_requested = true;
                    }
                }
            });
        if !sidebar_collapsed {
        let max_sidebar_width = ui.available_width().max(SIDEBAR_MIN_WIDTH);
        let expanded_panel = egui::Panel::left("poc-sidebar")
            .resizable(false)
            .exact_size(self.sidebar_width.clamp(SIDEBAR_MIN_WIDTH, max_sidebar_width))
            .frame(
                egui::Frame::side_top_panel(ui.style())
                    .inner_margin(egui::Margin::same(8)),
            )
            .show(ui, |ui| {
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
                                        tr("右键新建目录，或在新建会话时选择保存"),
                                    );
                                    hint.context_menu(|ui| {
                                        menu_popup_style(ui);
                                        if context_menu_row(ui, "➕", tr("新建连接"), false) {
                                            profile_action = Some(
                                                ProfileTreeAction::NewConnection { folder: None },
                                            );
                                            ui.close();
                                        }
                                        if context_menu_row(ui, "📁", tr("新建目录"), false) {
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
                                        &folder_icon,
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
                                    menu_popup_style(ui);
                                    if context_menu_row(ui, "➕", tr("新建连接"), false) {
                                        profile_action = Some(
                                            ProfileTreeAction::NewConnection { folder: None },
                                        );
                                        ui.close();
                                    }
                                    if context_menu_row(ui, "📁", tr("新建目录"), false) {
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
                            ui.label(tr("当前会话不支持 SFTP（仅 SSH）"));
                        } else if let Some(panel) = self.sftp.as_mut() {
                            let (action, input) = show_sftp_panel_ui(ui, panel);
                            if action.is_some() {
                                sftp_action = action;
                            }
                            if input.is_some() {
                                sftp_input_request = input;
                            }
                        } else {
                            ui.label(tr("点击工具栏「SFTP」按钮连接"));
                        }
                    }
                }
            });
        self.sidebar_width = expanded_panel.response.rect.width();
        sidebar_resize_handle(
            ctx,
            expanded_panel.response.rect,
            max_sidebar_width,
            &mut self.sidebar_width,
        );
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
                    .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                    .resizable(false)
                    .default_width(340.0)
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
                    let value = dialog.value.trim().to_string();
                    if value.is_empty() {
                        dialog.error = tr("名称不能为空").to_string();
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
        if sftp_connect_requested {
            if let Some(tab) = self.tabs.get(self.active) {
                if tab.protocol == "ssh" {
                    let active_sid = tab.session_id.clone();
                    let needs_open = match &self.sftp {
                        Some(panel) => panel.session_id != active_sid,
                        None => true,
                    };
                    if needs_open {
                        self.open_sftp();
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod sidebar_resize_tests {
    use super::*;

    #[test]
    fn sidebar_drag_width_is_clamped_and_preserves_grab_offset() {
        assert_eq!(sidebar_width_from_drag(300.0, 0.0, 800.0), 300.0);
        assert_eq!(sidebar_width_from_drag(300.0, 20.0, 800.0), 320.0);
        assert_eq!(sidebar_width_from_drag(20.0, 0.0, 800.0), SIDEBAR_MIN_WIDTH);
        assert_eq!(sidebar_width_from_drag(1000.0, 0.0, 800.0), 800.0);
        assert_eq!(sidebar_width_from_drag(1000.0, 0.0, 50.0), SIDEBAR_MIN_WIDTH);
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
        // Give the inline edit a persistent widget id (so egui keeps the same
        // focus/IME owner across frames), and leave Enter handling to us rather
        // than letting TextEdit surrender focus before an IME commit lands.
        let response = ui.add(
            egui::TextEdit::singleline(&mut edit.value)
                .id_salt(("xtshell-sidebar-rename", folder, id))
                .return_key(None)
                .desired_width(120.0),
        );
        if edit.focus_pending {
            response.request_focus();
            edit.focus_pending = false;
        }
        // Chinese/Japanese IME candidate confirmation can emit Enter/Escape in
        // the same frame as an IME event. Do not finish/cancel the inline editor
        // until the composition event has been handled by TextEdit.
        let ime_event = ui.input(|i| {
            i.events
                .iter()
                .any(|event| matches!(event, egui::Event::Ime(_)))
        });
        let enter = !ime_event && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let escape = !ime_event && ui.input(|i| i.key_pressed(egui::Key::Escape));
        if escape {
            cancel = true;
        } else if enter || (response.lost_focus() && !ime_event) {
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

#[allow(clippy::too_many_arguments)]
fn show_profile_tree_ui(
    ui: &mut egui::Ui,
    tree: &ProfilesTree,
    parent: Option<&str>,
    depth: usize,
    folder_icon: &egui::TextureHandle,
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
    let row_width = ui.available_width();

    for folder in folders {
        let is_expanded = expanded.contains(&folder.id);
        let editing = sidebar_edit
            .as_ref()
            .map(|edit| edit.folder && edit.id == folder.id)
            .unwrap_or(false);
        let row_id = ui.scope_id().with(("xtshell-folder-row", folder.id.as_str()));
        let (rect, _) = ui.allocate_exact_size(
            egui::vec2(row_width, 26.0),
            egui::Sense::hover(),
        );
        let pointer_inside = ui.rect_contains_pointer(rect);
        if pointer_inside
            && egui::DragAndDrop::payload::<DragItem>(ui.ctx()).is_some()
        {
            ui.painter().rect_filled(
                rect,
                egui::CornerRadius::same(3),
                ui.visuals().selection.bg_fill,
            );
        } else if pointer_inside {
            ui.painter().rect_filled(
                rect,
                egui::CornerRadius::same(3),
                ui.visuals().widgets.hovered.bg_fill,
            );
        }
        let mut row_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        row_ui.spacing_mut().item_spacing.x = 4.0;
        row_ui.add_space(8.0 + depth as f32 * 14.0);
        if editing {
            show_sidebar_edit(&mut row_ui, sidebar_edit, true, &folder.id, action);
        } else {
            row_ui.label(if is_expanded { "▾" } else { "▸" });
            // Match 1.0: 12px node font × 1.25em outline FolderIcon, in --icon-accent.
            row_ui.add(
                egui::Image::from_texture(egui::load::SizedTexture::new(
                    folder_icon.id(),
                    egui::vec2(15.0, 15.0),
                ))
                .tint(icon_accent(ui)),
            );
            row_ui.label(folder.name.as_str());
            let child_count = tree
                .folders
                .iter()
                .filter(|child| child.parent.as_deref() == Some(folder.id.as_str()))
                .count()
                + tree
                    .sessions
                    .iter()
                    .filter(|profile| profile.folder.as_deref() == Some(folder.id.as_str()))
                    .count();
            if child_count > 0 {
                row_ui.label(
                    egui::RichText::new(child_count.to_string())
                        .weak()
                        .small(),
                );
            }
        }
        if !editing {
            // Register the row interaction after its labels so it is the topmost
            // click/drag target; labels otherwise swallow pointer events.
            let response = ui.interact(rect, row_id, egui::Sense::click_and_drag());
            response.dnd_set_drag_payload(DragItem::Folder(folder.id.clone()));
            if response.double_clicked() {
                *action = Some(ProfileTreeAction::StartRename {
                    folder: true,
                    id: folder.id.clone(),
                    value: folder.name.clone(),
                });
            } else if response.clicked() {
                *action = Some(ProfileTreeAction::ToggleFolder(folder.id.clone()));
            }
            response.context_menu(|ui| {
                menu_popup_style(ui);
                if context_menu_row(ui, "➕", tr("新建连接"), false) {
                    *action = Some(ProfileTreeAction::NewConnection {
                        folder: Some(folder.id.clone()),
                    });
                    ui.close();
                }
                if context_menu_row(ui, "📁", tr("新建目录"), false) {
                    *action = Some(ProfileTreeAction::NewFolder {
                        parent: Some(folder.id.clone()),
                    });
                    ui.close();
                }
                if context_menu_row(ui, "✏", tr("重命名"), false) {
                    *action = Some(ProfileTreeAction::StartRename {
                        folder: true,
                        id: folder.id.clone(),
                        value: folder.name.clone(),
                    });
                    ui.close();
                }
                if context_menu_row(ui, "🗑", tr("删除"), true) {
                    *action = Some(ProfileTreeAction::DeleteFolder(folder.id.clone()));
                    ui.close();
                }
            });
            if let Some(payload) = response.dnd_release_payload::<DragItem>() {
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
        }
        if is_expanded {
            show_profile_tree_ui(
                ui,
                tree,
                Some(folder.id.as_str()),
                depth + 1,
                folder_icon,
                expanded,
                sidebar_edit,
                action,
            );
        }
    }

    for profile in sessions {
        let editing = sidebar_edit
            .as_ref()
            .map(|edit| !edit.folder && edit.id == profile.id)
            .unwrap_or(false);
        let row_id = ui.scope_id().with(("xtshell-profile-row", profile.id.as_str()));
        let (rect, _) = ui.allocate_exact_size(
            egui::vec2(row_width, 26.0),
            egui::Sense::hover(),
        );
        if ui.rect_contains_pointer(rect) {
            ui.painter().rect_filled(
                rect,
                egui::CornerRadius::same(3),
                ui.visuals().widgets.hovered.bg_fill,
            );
        }
        let mut row_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        row_ui.spacing_mut().item_spacing.x = 6.0;
        row_ui.add_space(8.0 + depth as f32 * 14.0 + 14.0);
        let tag = match profile.protocol.as_str() {
            "ssh" => "SSH",
            "telnet" => "TEL",
            "serial" => "SER",
            "local" => "LOC",
            "rdp" => "RDP",
            _ => "?",
        };
        row_ui.add(egui::Label::new(
            egui::RichText::new(tag)
                .small()
                .strong()
                .color(ui.visuals().hyperlink_color),
        ));
        if editing {
            show_sidebar_edit(&mut row_ui, sidebar_edit, false, &profile.id, action);
        } else {
            row_ui.label(profile.name.as_str());
        }
        if !editing {
            let response = ui.interact(rect, row_id, egui::Sense::click_and_drag());
            response.dnd_set_drag_payload(DragItem::Profile(profile.id.clone()));
            if response.double_clicked() {
                *action = Some(ProfileTreeAction::Launch {
                    id: profile.id.clone(),
                    name: profile.name.clone(),
                });
            }
            response.context_menu(|ui| {
                menu_popup_style(ui);
                if context_menu_row(ui, "🔌", tr("连接"), false) {
                    *action = Some(ProfileTreeAction::Launch {
                        id: profile.id.clone(),
                        name: profile.name.clone(),
                    });
                    ui.close();
                }
                if context_menu_row(ui, "✏", tr("编辑"), false) {
                    *action = Some(ProfileTreeAction::Edit(profile.clone()));
                    ui.close();
                }
                if context_menu_row(ui, "📝", tr("重命名"), false) {
                    *action = Some(ProfileTreeAction::StartRename {
                        folder: false,
                        id: profile.id.clone(),
                        value: profile.name.clone(),
                    });
                    ui.close();
                }
                if context_menu_row(ui, "🗑", tr("删除"), true) {
                    *action = Some(ProfileTreeAction::DeleteProfile(profile.id.clone()));
                    ui.close();
                }
            });
        }
    }
}
