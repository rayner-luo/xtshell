use super::*;
use super::theme::{dialog_button, dialog_footer};

impl XtShellApp {
    pub(super) fn start_zmodem_receive(&mut self, session_id: &str, dir: &str) {
        let dir_path = if dir.trim().is_empty() {
            self.core.data_dir.join("downloads")
        } else {
            PathBuf::from(dir.trim())
        };
        if let Err(err) = std::fs::create_dir_all(&dir_path) {
            self.status = format!("创建接收目录失败: {err}");
            return;
        }
        let sid = session_id.to_string();
        match xtshell_core::zmodem::start_receiver(
            self.core.events.clone(),
            self.core.data_dir.clone(),
            self.mgr.clone(),
            &self.core.zmodem,
            &sid,
            Some(dir_path.to_string_lossy().into_owned()),
        ) {
            Ok(()) => {
                self.zmodem_status = format!("ZMODEM 接收已开始 -> {}", dir_path.display());
                self.status.clear();
            }
            Err(err) => self.status = format!("ZMODEM 接收失败: {err}"),
        }
    }
    pub(super) fn start_zmodem_sender(&mut self, session_id: &str, paths_text: &str) {
        let paths: Vec<String> = paths_text
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(String::from)
            .collect();
        if paths.is_empty() {
            self.status = "ZMODEM 发送路径为空".to_string();
            return;
        }
        let sid = session_id.to_string();
        match xtshell_core::zmodem::start_sender(
            self.core.events.clone(),
            self.mgr.clone(),
            &self.core.zmodem,
            &sid,
            paths,
        ) {
            Ok(()) => {
                self.zmodem_status = "ZMODEM 发送已开始".to_string();
                self.status.clear();
            }
            Err(err) => self.status = format!("ZMODEM 发送失败: {err}"),
        }
    }
    pub(super) fn cancel_zmodem(&mut self, session_id: String) {
        let events = self.core.events.clone();
        let mgr = self.mgr.clone();
        let zmodem = self.core.zmodem.clone();
        let tx = self.event_tx.clone();
        let ctx = self.ctx.clone();
        self.rt.spawn(async move {
            xtshell_core::zmodem::cancel_transfer(&*events, mgr, &zmodem, &session_id).await;
            let _ = tx.send(CoreEvent::ZmodemNotice {
                message: "ZMODEM 已取消".to_string(),
            });
            ctx.request_repaint();
        });
    }
    pub(super) fn resolve_zmodem_conflict(&mut self, temp: String, dest: String, choice: &'static str) {
        let tx = self.event_tx.clone();
        let ctx = self.ctx.clone();
        self.rt.spawn(async move {
            let result = xtshell_core::zmodem::resolve_conflict(&temp, &dest, choice).await;
            let message = match result {
                Ok(()) => format!("ZMODEM 冲突已处理: {choice}"),
                Err(err) => format!("ZMODEM 冲突处理失败: {err}"),
            };
            let _ = tx.send(CoreEvent::ZmodemNotice { message });
            ctx.request_repaint();
        });
    }

    pub(super) fn show_zmodem_prompts(&mut self, ctx: &egui::Context) {
        if !self.zmodem_prompts.is_empty() {
            let mut prompt = self.zmodem_prompts.remove(0);
            let mut open = true;
            let mut action: Option<ZmodemUiAction> = None;
            egui::Window::new("ZMODEM")
                .collapsible(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .resizable(false)
                .default_width(480.0)
                .open(&mut open)
                .show(ctx, |ui| match &mut prompt {
                    ZmodemPrompt::AskDir { dir, .. } => {
                        ui.label("远端正在发送文件（sz）。选择保存目录：");
                        ui.text_edit_singleline(dir);
                        dialog_footer(ui, |ui| {
                            if dialog_button(ui, "开始接收", true, true).clicked() {
                                action = Some(ZmodemUiAction::AcceptDir);
                            }
                            if dialog_button(ui, "取消", false, true).clicked() {
                                action = Some(ZmodemUiAction::Cancel);
                            }
                        });
                    }
                    ZmodemPrompt::AskFiles { paths, .. } => {
                        ui.label("远端正在接收文件（rz）。输入本地文件路径（每行一个）：");
                        ui.add(
                            egui::TextEdit::multiline(paths)
                                .desired_rows(4)
                                .desired_width(420.0),
                        );
                        dialog_footer(ui, |ui| {
                            if dialog_button(ui, "开始发送", true, true).clicked() {
                                action = Some(ZmodemUiAction::AcceptFiles);
                            }
                            if dialog_button(ui, "取消", false, true).clicked() {
                                action = Some(ZmodemUiAction::Cancel);
                            }
                        });
                    }
                    ZmodemPrompt::Request { .. } => {
                        ui.label("检测到 ZMODEM 会话，方向未知。");
                        dialog_footer(ui, |ui| {
                            if dialog_button(ui, "接收（选择目录）", true, true).clicked() {
                                action = Some(ZmodemUiAction::ChooseDir);
                            }
                            if dialog_button(ui, "发送（选择文件）", false, true).clicked() {
                                action = Some(ZmodemUiAction::ChooseFiles);
                            }
                            if dialog_button(ui, "取消", false, true).clicked() {
                                action = Some(ZmodemUiAction::Cancel);
                            }
                        });
                    }
                    ZmodemPrompt::Conflict { name, dest, size, .. } => {
                        ui.label(format!("接收文件冲突: {name}（{size} 字节）"));
                        ui.label(format!("目标: {dest}"));
                        dialog_footer(ui, |ui| {
                            if dialog_button(ui, "覆盖", true, true).clicked() {
                                action = Some(ZmodemUiAction::Conflict("overwrite"));
                            }
                            if dialog_button(ui, "重命名", false, true).clicked() {
                                action = Some(ZmodemUiAction::Conflict("rename"));
                            }
                            if dialog_button(ui, "跳过", false, true).clicked() {
                                action = Some(ZmodemUiAction::Conflict("skip"));
                            }
                        });
                    }
                });
            let session_id = prompt.session_id().to_string();
            match action {
                Some(ZmodemUiAction::AcceptDir) => {
                    if let ZmodemPrompt::AskDir { session_id, dir } = &prompt {
                        self.start_zmodem_receive(session_id, dir);
                    }
                }
                Some(ZmodemUiAction::AcceptFiles) => {
                    if let ZmodemPrompt::AskFiles { session_id, paths } = &prompt {
                        self.start_zmodem_sender(session_id, paths);
                    }
                }
                Some(ZmodemUiAction::ChooseDir) => {
                    let dir = self
                        .core
                        .data_dir
                        .join("downloads")
                        .to_string_lossy()
                        .into_owned();
                    self.zmodem_prompts
                        .insert(0, ZmodemPrompt::AskDir { session_id, dir });
                }
                Some(ZmodemUiAction::ChooseFiles) => {
                    self.zmodem_prompts.insert(
                        0,
                        ZmodemPrompt::AskFiles {
                            session_id,
                            paths: String::new(),
                        },
                    );
                }
                Some(ZmodemUiAction::Cancel) => self.cancel_zmodem(session_id),
                Some(ZmodemUiAction::Conflict(choice)) => {
                    if let ZmodemPrompt::Conflict { temp, dest, .. } = prompt {
                        self.resolve_zmodem_conflict(temp, dest, choice);
                    }
                }
                None => {
                    if open {
                        self.zmodem_prompts.insert(0, prompt);
                    } else {
                        self.cancel_zmodem(session_id);
                    }
                }
            }
        }
    }
}
