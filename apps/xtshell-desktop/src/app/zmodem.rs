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
            self.status = tf("创建接收目录失败: {err}", &[("err", (err).to_string())]);
            return;
        }
        let sid = session_id.to_string();
        // start_receiver uses tokio::spawn internally; enter our runtime context
        // because this method is called from the egui UI thread.
        let result = {
            let _runtime = self.rt.enter();
            xtshell_core::zmodem::start_receiver(
                self.core.events.clone(),
                self.core.data_dir.clone(),
                self.mgr.clone(),
                &self.core.zmodem,
                &sid,
                Some(dir_path.to_string_lossy().into_owned()),
            )
        };
        match result {
            Ok(()) => {
                self.zmodem_status = tf("ZMODEM 接收已开始 -> {}", &[("", (dir_path.display()).to_string())]);
                self.status.clear();
            }
            Err(err) => self.status = tf("ZMODEM 接收失败: {err}", &[("err", (err).to_string())]),
        }
    }

    pub(super) fn start_zmodem_sender(&mut self, session_id: &str, paths: Vec<String>) {
        if paths.is_empty() {
            self.status = tr("ZMODEM 发送路径为空").to_string();
            return;
        }
        let sid = session_id.to_string();
        // start_sender uses tokio::spawn internally; enter our runtime context
        // because this method is called from the egui UI thread.
        let result = {
            let _runtime = self.rt.enter();
            xtshell_core::zmodem::start_sender(
                self.core.events.clone(),
                self.mgr.clone(),
                &self.core.zmodem,
                &sid,
                paths,
            )
        };
        match result {
            Ok(()) => {
                self.zmodem_status = tr("ZMODEM 发送已开始").to_string();
                self.status.clear();
            }
            Err(err) => self.status = tf("ZMODEM 发送失败: {err}", &[("err", (err).to_string())]),
        }
    }

    /// Remote `sz`: pick the local save folder directly, then start receiving.
    pub(super) fn choose_zmodem_receive_dir(&mut self, session_id: String) {
        let default_dir = self.core.data_dir.join("downloads");
        let _ = std::fs::create_dir_all(&default_dir);
        let mut dialog = rfd::FileDialog::new();
        if default_dir.is_dir() {
            dialog = dialog.set_directory(default_dir);
        }
        match dialog.pick_folder() {
            Some(dir) => self.start_zmodem_receive(&session_id, &dir.to_string_lossy()),
            None => self.cancel_zmodem(session_id),
        }
        self.focus_terminal = true;
    }

    /// Remote `rz`: pick local files directly, then start sending them.
    pub(super) fn choose_zmodem_send_files(&mut self, session_id: String) {
        match rfd::FileDialog::new().pick_files() {
            Some(files) if !files.is_empty() => {
                let paths = files
                    .into_iter()
                    .map(|path| path.to_string_lossy().into_owned())
                    .collect();
                self.start_zmodem_sender(&session_id, paths);
            }
            _ => self.cancel_zmodem(session_id),
        }
        self.focus_terminal = true;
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
                message: tr("ZMODEM 已取消").to_string(),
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
                Ok(()) => tf("ZMODEM 冲突已处理: {choice}", &[("choice", (choice).to_string())]),
                Err(err) => tf("ZMODEM 冲突处理失败: {err}", &[("err", (err).to_string())]),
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
                    ZmodemPrompt::Request { .. } => {
                        ui.label(tr("检测到 ZMODEM 会话，方向未知。"));
                        dialog_footer(ui, |ui| {
                            if dialog_button(ui, tr("接收（选择目录）"), true, true).clicked() {
                                action = Some(ZmodemUiAction::ChooseDir);
                            }
                            if dialog_button(ui, tr("发送（选择文件）"), false, true).clicked() {
                                action = Some(ZmodemUiAction::ChooseFiles);
                            }
                            if dialog_button(ui, tr("取消"), false, true).clicked() {
                                action = Some(ZmodemUiAction::Cancel);
                            }
                        });
                    }
                    ZmodemPrompt::Conflict { name, dest, size, .. } => {
                        ui.label(tf("接收文件冲突: {name}（{size} 字节）", &[("name", (name).to_string()), ("size", (size).to_string())]));
                        ui.label(tf("目标: {dest}", &[("dest", (dest).to_string())]));
                        dialog_footer(ui, |ui| {
                            if dialog_button(ui, tr("覆盖"), true, true).clicked() {
                                action = Some(ZmodemUiAction::Conflict("overwrite"));
                            }
                            if dialog_button(ui, tr("重命名"), false, true).clicked() {
                                action = Some(ZmodemUiAction::Conflict("rename"));
                            }
                            if dialog_button(ui, tr("跳过"), false, true).clicked() {
                                action = Some(ZmodemUiAction::Conflict("skip"));
                            }
                        });
                    }
                });
            let session_id = prompt.session_id().to_string();
            match action {
                Some(ZmodemUiAction::ChooseDir) => self.choose_zmodem_receive_dir(session_id),
                Some(ZmodemUiAction::ChooseFiles) => self.choose_zmodem_send_files(session_id),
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
