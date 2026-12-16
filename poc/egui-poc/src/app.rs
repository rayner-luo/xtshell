use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;

use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use xtshell_core::events::{AuthFailedEvent, EventSink};
use xtshell_core::profile::{ProfileStore, ProfilesTree, SharedProfiles};
use xtshell_core::protocol::ssh::HostKeyPrompt;
use xtshell_core::runtime::CoreRuntime;
use xtshell_core::session::manager::{SessionConfig, SessionManager, SharedManager};
use xtshell_terminal::{PtyEvent, TerminalBackend, TerminalFont, TerminalTheme, TerminalView};

pub struct PocApp {
    rt: tokio::runtime::Runtime,
    core: Arc<CoreRuntime>,
    mgr: SharedManager,
    profiles: SharedProfiles,
    req_tx: UnboundedSender<UiRequest>,
    event_rx: UnboundedReceiver<CoreEvent>,
    tabs: Vec<Tab>,
    active: usize,
    next_ui_id: u64,
    local_count: u32,
    status: String,
    ssh_dialog: Option<SshForm>,
    profile_dialog: Option<ProfileDialog>,
    hostkey_prompts: Vec<HostKeyPrompt>,
}

enum UiRequest {
    Input { session_id: String, data: Vec<u8> },
    Resize { session_id: String, cols: u32, rows: u32 },
}

enum CoreEvent {
    SessionOutput { session_id: String, data: Vec<u8> },
    SessionState { session_id: String, state: String },
    SessionError { session_id: String, message: String },
    AuthFailed { session_id: String, message: String },
    HostKeyPrompt(HostKeyPrompt),
}

struct EguiEventSink {
    ctx: egui::Context,
    tx: UnboundedSender<CoreEvent>,
}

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
    }

    fn zmodem_ask_files(&self, session_id: &str) {
        log::info!("zmodem ask files ({session_id})");
    }

    fn zmodem_request(&self, session_id: &str) {
        log::info!("zmodem request ({session_id})");
    }

    fn zmodem_progress(&self, session_id: &str, progress: &xtshell_core::zmodem::ZmodemProgress) {
        log::debug!(
            "zmodem progress {session_id}: {} {} {}/{}",
            progress.kind, progress.name, progress.done, progress.total
        );
    }

    fn zmodem_conflict(&self, session_id: &str, conflict: &xtshell_core::zmodem::ZmodemConflict) {
        log::info!("zmodem conflict {session_id}: {} -> {}", conflict.name, conflict.dest);
    }

    fn sftp_progress(&self, session_id: &str, progress: &xtshell_core::sftp::SftpProgress) {
        log::debug!(
            "sftp progress {session_id}: {} {} {}/{}",
            progress.kind, progress.name, progress.done, progress.total
        );
    }
}

struct SshForm {
    host: String,
    port: String,
    username: String,
    password: String,
}

impl Default for SshForm {
    fn default() -> Self {
        Self {
            host: String::new(),
            port: "22".to_string(),
            username: std::env::var("USER")
                .or_else(|_| std::env::var("USERNAME"))
                .unwrap_or_default(),
            password: String::new(),
        }
    }
}

struct ProfileDialog {
    tree: ProfilesTree,
}

struct Tab {
    session_id: String,
    title: String,
    backend: TerminalBackend,
    input_rx: Receiver<Vec<u8>>,
    event_rx: Receiver<PtyEvent>,
    size: (u16, u16),
    /// Initial resize can race with connection setup; retry once the stream produces output.
    resize_retry: bool,
    status: Option<String>,
}

impl Tab {
    fn pump(&mut self, req_tx: &UnboundedSender<UiRequest>) {
        let mut data = Vec::new();
        while let Ok(chunk) = self.input_rx.try_recv() {
            data.extend_from_slice(&chunk);
        }
        if !data.is_empty() {
            let _ = req_tx.send(UiRequest::Input {
                session_id: self.session_id.clone(),
                data,
            });
        }
        while let Ok(event) = self.event_rx.try_recv() {
            if let PtyEvent::Title(title) = event {
                self.title = title;
            }
        }
    }

    fn resize_if_needed(&mut self, req_tx: &UnboundedSender<UiRequest>) {
        let (cols, rows) = self.backend.size();
        if cols > 0 && rows > 0 && (cols, rows) != self.size {
            self.size = (cols, rows);
            self.resize_retry = true;
            let _ = req_tx.send(UiRequest::Resize {
                session_id: self.session_id.clone(),
                cols: cols as u32,
                rows: rows as u32,
            });
        }
    }
}

impl PocApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        install_fonts(&cc.egui_ctx);
        cc.egui_ctx.set_visuals(egui::Visuals::dark());

        let data_dir = poc_data_dir();
        if let Err(err) = std::fs::create_dir_all(&data_dir) {
            log::warn!("创建 POC 数据目录失败 {}: {err}", data_dir.display());
        }
        log::info!("POC 数据目录: {}", data_dir.display());

        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("create tokio runtime");

        let (event_tx, event_rx) = tokio::sync::mpsc::unbounded_channel::<CoreEvent>();
        let sink: Arc<dyn EventSink> = Arc::new(EguiEventSink {
            ctx: cc.egui_ctx.clone(),
            tx: event_tx,
        });
        let core = Arc::new(CoreRuntime::new(sink, data_dir.clone()));
        let mgr: SharedManager = Arc::new(tokio::sync::Mutex::new(SessionManager::new(64 * 1024)));

        let profiles: SharedProfiles = match ProfileStore::open(&data_dir) {
            Ok(store) => Arc::new(tokio::sync::Mutex::new(store)),
            Err(err) => {
                log::warn!("档案存储加载失败 {err}，改用临时目录");
                let fallback = std::env::temp_dir()
                    .join(format!("xtshell-poc-profiles-{}", std::process::id()));
                Arc::new(tokio::sync::Mutex::new(
                    ProfileStore::open(&fallback).expect("fallback profile store"),
                ))
            }
        };

        let (req_tx, mut req_rx) = tokio::sync::mpsc::unbounded_channel::<UiRequest>();
        let req_mgr = mgr.clone();
        rt.spawn(async move {
            while let Some(req) = req_rx.recv().await {
                let mut guard = req_mgr.lock().await;
                match req {
                    UiRequest::Input { session_id, data } => {
                        if data.is_empty() {
                            continue;
                        }
                        xtshell_core::zmodem::note_input(
                            &session_id,
                            &String::from_utf8_lossy(&data),
                        );
                        if let Err(err) = guard.send_input(&session_id, &data).await {
                            log::debug!("send_input {session_id}: {err}");
                        }
                    }
                    UiRequest::Resize { session_id, cols, rows } => {
                        if let Err(err) = guard.resize(&session_id, cols, rows).await {
                            log::debug!("resize {session_id}: {err}");
                        }
                    }
                }
            }
        });

        let mut app = Self {
            rt,
            core,
            mgr,
            profiles,
            req_tx,
            event_rx,
            tabs: Vec::new(),
            active: 0,
            next_ui_id: 0,
            local_count: 0,
            status: String::new(),
            ssh_dialog: None,
            profile_dialog: None,
            hostkey_prompts: Vec::new(),
        };
        app.add_local_tab(&cc.egui_ctx);
        // POC automation hook: pre-launch a saved profile when set.
        if let Ok(profile_id) = std::env::var("POC_PROFILE_ID") {
            if !profile_id.trim().is_empty() {
                app.add_profile_tab(&cc.egui_ctx, profile_id, "档案会话".to_string());
            }
        }
        // POC automation hook: pre-connect one SSH tab when env vars are set.
        if let Ok(host) = std::env::var("POC_SSH_HOST") {
            let port = std::env::var("POC_SSH_PORT")
                .ok()
                .and_then(|value| value.parse().ok())
                .unwrap_or(22);
            let username = std::env::var("POC_SSH_USER").unwrap_or_default();
            let password = std::env::var("POC_SSH_PASSWORD").unwrap_or_default();
            app.add_ssh_tab(
                &cc.egui_ctx,
                SshForm {
                    host,
                    port: port.to_string(),
                    username,
                    password,
                },
            );
        }
        app
    }

    fn push_tab(&mut self, ctx: &egui::Context, session_id: String, title: String) {
        let ui_id = self.next_ui_id;
        self.next_ui_id += 1;
        let (term_input_tx, term_input_rx) = mpsc::channel::<Vec<u8>>();
        let (event_tx, event_rx) = mpsc::channel::<PtyEvent>();
        let backend = TerminalBackend::new(ui_id, ctx.clone(), term_input_tx, event_tx);
        self.tabs.push(Tab {
            session_id,
            title,
            backend,
            input_rx: term_input_rx,
            event_rx,
            size: (80, 24),
            resize_retry: false,
            status: None,
        });
        self.active = self.tabs.len() - 1;
    }

    fn add_local_tab(&mut self, ctx: &egui::Context) {
        self.local_count += 1;
        let title = format!("本地 Shell {}", self.local_count);
        let config = SessionConfig {
            protocol: "local".to_string(),
            ..Default::default()
        };
        let session_id = self.rt.block_on(xtshell_core::connector::create_session(
            self.core.clone(),
            self.mgr.clone(),
            config,
        ));
        log::info!("created local session {session_id}");
        self.push_tab(ctx, session_id, title);
        self.status.clear();
    }

    fn add_ssh_tab(&mut self, ctx: &egui::Context, form: SshForm) {
        let host = form.host.trim().to_string();
        if host.is_empty() {
            self.status = "SSH 主机不能为空".to_string();
            return;
        }
        let port: u16 = match form.port.trim().parse() {
            Ok(port) if port > 0 => port,
            _ => {
                self.status = format!("SSH 端口无效: {}", form.port);
                return;
            }
        };
        let username = form.username.trim().to_string();
        if username.is_empty() {
            self.status = "SSH 用户名不能为空".to_string();
            return;
        }
        let title = format!("SSH {}@{}", username, host);
        let config = SessionConfig {
            protocol: "ssh".to_string(),
            host: Some(host),
            port: Some(port),
            username: Some(username),
            password: Some(form.password),
            ..Default::default()
        };
        let session_id = self.rt.block_on(xtshell_core::connector::create_session(
            self.core.clone(),
            self.mgr.clone(),
            config,
        ));
        log::info!("created ssh session {session_id}");
        self.push_tab(ctx, session_id, title);
        self.status.clear();
    }

    fn add_profile_tab(&mut self, ctx: &egui::Context, profile_id: String, title: String) {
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
                self.push_tab(ctx, session_id, title);
                self.status.clear();
            }
            Err(err) => {
                self.status = format!("启动档案失败: {err}");
                log::error!("{}", self.status);
            }
        }
    }

    fn open_profile_dialog(&mut self) {
        let tree = self.rt.block_on(async { self.profiles.lock().await.tree() });
        self.profile_dialog = Some(ProfileDialog { tree });
    }

    fn close_active_tab(&mut self) {
        if self.tabs.is_empty() {
            return;
        }
        let index = self.active.min(self.tabs.len() - 1);
        let tab = self.tabs.remove(index);
        self.active = self.active.min(self.tabs.len().saturating_sub(1));
        self.hostkey_prompts.retain(|p| p.session_id != tab.session_id);
        let mgr = self.mgr.clone();
        let gate = self.core.host_key_gate.clone();
        let session_id = tab.session_id.clone();
        self.rt.spawn(async move {
            gate.cancel(&session_id);
            let stream = {
                let mut guard = mgr.lock().await;
                guard.take_for_close(&session_id)
            };
            match stream {
                Ok(Some(mut stream)) => {
                    if let Err(err) = stream.close().await {
                        log::debug!("close {session_id}: {err}");
                    }
                }
                Ok(None) => {}
                Err(err) => log::debug!("take_for_close {session_id}: {err}"),
            }
        });
    }

    fn drain_events(&mut self) {
        let req_tx = self.req_tx.clone();
        while let Ok(event) = self.event_rx.try_recv() {
            match event {
                CoreEvent::SessionOutput { session_id, data } => {
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.session_id == session_id) {
                        tab.backend.feed(&data);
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
                        if let Some(tab) = self.tabs.iter_mut().find(|t| t.session_id == session_id) {
                            tab.status = Some("连接已断开".to_string());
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
                CoreEvent::AuthFailed { session_id, message } => {
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.session_id == session_id) {
                        tab.status = Some(format!("认证失败: {message}"));
                    }
                }
                CoreEvent::HostKeyPrompt(prompt) => {
                    if std::env::var("POC_AUTO_ACCEPT_HOSTKEY").is_ok() {
                        let resolved = self.core.host_key_gate.resolve(&prompt.session_id, true);
                        log::info!(
                            "auto-accept host key {}:{} -> resolved={resolved}",
                            prompt.host, prompt.port
                        );
                    } else {
                        self.hostkey_prompts.push(prompt);
                    }
                }
            }
        }
    }
}

impl eframe::App for PocApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.drain_events();

        let req_tx = self.req_tx.clone();
        for tab in &mut self.tabs {
            tab.pump(&req_tx);
        }
        if !self.tabs.is_empty() {
            self.active = self.active.min(self.tabs.len() - 1);
        }

        let mut add_local = false;
        let mut close_active = false;
        let mut open_ssh = false;
        let mut open_profiles = false;
        let mut select_tab: Option<usize> = None;

        egui::Panel::top("poc-tabs").show(ui, |ui| {
            ui.horizontal(|ui| {
                for (index, tab) in self.tabs.iter().enumerate() {
                    if ui.selectable_label(self.active == index, &tab.title).clicked() {
                        select_tab = Some(index);
                    }
                }
                if ui.button(" + 本地 Shell").clicked() {
                    add_local = true;
                }
                if ui.button("SSH…").clicked() {
                    open_ssh = true;
                }
                if ui.button("档案…").clicked() {
                    open_profiles = true;
                }
                if ui.button("关闭当前").clicked() {
                    close_active = true;
                }
            });
            ui.horizontal(|ui| {
                ui.label("xtshell egui POC: core sessions / local PTY / SSH → external feed terminal");
                if !self.status.is_empty() {
                    ui.colored_label(egui::Color32::from_rgb(255, 120, 120), &self.status);
                }
                if let Some(tab) = self.tabs.get(self.active) {
                    if let Some(status) = &tab.status {
                        ui.colored_label(egui::Color32::from_rgb(255, 170, 80), status);
                    }
                }
            });
        });

        if let Some(index) = select_tab {
            self.active = index;
        }
        if add_local {
            self.add_local_tab(&ctx);
        }
        if open_ssh {
            self.ssh_dialog = Some(SshForm::default());
        }
        if open_profiles {
            self.open_profile_dialog();
        }
        if close_active {
            self.close_active_tab();
        }

        egui::CentralPanel::default().show(ui, |ui| {
            if self.tabs.is_empty() {
                ui.centered_and_justified(|ui| {
                    ui.label("没有会话，点击上方“+ 本地 Shell”“SSH…”或“档案…”");
                });
                return;
            }
            let active = self.active.min(self.tabs.len() - 1);
            if let Some(tab) = self.tabs.get_mut(active) {
                let terminal = TerminalView::new(ui, &mut tab.backend)
                    .set_focus(true)
                    .set_font(TerminalFont::default())
                    .set_theme(TerminalTheme::default());
                ui.add(terminal);
                tab.resize_if_needed(&req_tx);
            }
        });

        egui::Panel::bottom("poc-status").show(ui, |ui| {
            ui.horizontal(|ui| {
                if let Some(tab) = self.tabs.get(self.active) {
                    let (cols, rows) = tab.backend.size();
                    ui.label(format!("{}x{} | {} 个标签", cols, rows, self.tabs.len()));
                } else {
                    ui.label("无活动标签");
                }
            });
        });

        if let Some(mut form) = self.ssh_dialog.take() {
            let mut open = true;
            let mut connect = false;
            egui::Window::new("SSH 连接")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .show(&ctx, |ui| {
                    egui::Grid::new("ssh-form").num_columns(2).show(ui, |ui| {
                        ui.label("主机");
                        ui.text_edit_singleline(&mut form.host);
                        ui.end_row();
                        ui.label("端口");
                        ui.text_edit_singleline(&mut form.port);
                        ui.end_row();
                        ui.label("用户名");
                        ui.text_edit_singleline(&mut form.username);
                        ui.end_row();
                        ui.label("密码");
                        ui.add(egui::TextEdit::singleline(&mut form.password).password(true));
                        ui.end_row();
                    });
                    if ui.button("连接").clicked() {
                        connect = true;
                    }
                });
            if connect {
                self.add_ssh_tab(&ctx, form);
            } else if open {
                self.ssh_dialog = Some(form);
            }
        }

        if let Some(prompt) = self.hostkey_prompts.first().cloned() {
            let mut open = true;
            let mut decision: Option<bool> = None;
            egui::Window::new("确认 SSH 主机密钥")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .show(&ctx, |ui| {
                    ui.label(format!("首次连接到 {}:{}", prompt.host, prompt.port));
                    ui.label(format!("{}  {}", prompt.key_type, prompt.fingerprint));
                    ui.label("接受后将写入 known_hosts 文件。");
                    ui.horizontal(|ui| {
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

        if let Some(dialog) = self.profile_dialog.take() {
            let mut open = true;
            let mut launch: Option<(String, String)> = None;
            egui::Window::new("会话档案")
                .collapsible(false)
                .resizable(true)
                .open(&mut open)
                .show(&ctx, |ui| {
                    if dialog.tree.sessions.is_empty() {
                        ui.label("没有已保存的档案");
                    }
                    for profile in &dialog.tree.sessions {
                        ui.horizontal(|ui| {
                            ui.label(format!("{} [{}]", profile.name, profile.protocol));
                            if ui.button("启动").clicked() {
                                launch = Some((profile.id.clone(), profile.name.clone()));
                            }
                        });
                    }
                });
            if let Some((id, name)) = launch {
                self.add_profile_tab(&ctx, id, name);
            } else if open {
                self.profile_dialog = Some(dialog);
            }
        }
    }
}

fn poc_data_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("POC_DATA_DIR") {
        if !dir.trim().is_empty() {
            return PathBuf::from(dir);
        }
    }
    let base = if cfg!(target_os = "windows") {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|home| PathBuf::from(home).join("Library/Application Support"))
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))
    };
    base.unwrap_or_else(std::env::temp_dir).join("xtshell-poc")
}

fn install_fonts(ctx: &egui::Context) {
    let mut candidates: Vec<String> = Vec::new();
    if let Ok(path) = std::env::var("XTSHELL_CJK_FONT") {
        candidates.push(path);
    }
    #[cfg(windows)]
    candidates.push(r"C:\Windows\Fonts\simhei.ttf".to_string());
    #[cfg(not(windows))]
    candidates.push("/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf".to_string());

    for path in candidates {
        if !std::path::Path::new(&path).is_file() {
            continue;
        }
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(err) => {
                log::warn!("读取 CJK 字体失败 {path}: {err}");
                continue;
            }
        };
        let mut fonts = egui::FontDefinitions::default();
        fonts
            .font_data
            .insert("cjk".to_string(), Arc::new(egui::FontData::from_owned(bytes)));
        let families = [egui::FontFamily::Proportional, egui::FontFamily::Monospace];
        for family in families {
            fonts
                .families
                .entry(family)
                .or_default()
                .push("cjk".to_string());
        }
        ctx.set_fonts(fonts);
        log::info!("已加载 CJK 字体: {path}");
        return;
    }
    log::warn!("未找到 CJK 字体，中文可能无法显示");
}
