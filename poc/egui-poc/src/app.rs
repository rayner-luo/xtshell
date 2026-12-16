use std::io::{Read, Write};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};

use portable_pty::{native_pty_system, CommandBuilder, MasterPty, PtySize};
use xtshell_terminal::{PtyEvent, TerminalBackend, TerminalFont, TerminalTheme, TerminalView};

pub struct PocApp {
    tabs: Vec<Tab>,
    active: usize,
    next_id: u64,
    status: String,
    ssh_dialog: Option<SshForm>,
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

struct Tab {
    title: String,
    backend: TerminalBackend,
    output_rx: Receiver<Vec<u8>>,
    event_rx: Receiver<PtyEvent>,
    master: Option<Arc<Mutex<Box<dyn MasterPty + Send>>>>,
    child: Option<Box<dyn portable_pty::Child + Send + Sync>>,
    resize_tx: Option<tokio::sync::mpsc::UnboundedSender<(u32, u32)>>,
    status_rx: Option<Receiver<String>>,
    status: Option<String>,
    _ssh_runtime: Option<tokio::runtime::Runtime>,
    size: (u16, u16),
}

impl Drop for Tab {
    fn drop(&mut self) {
        if let Some(child) = &mut self.child {
            let _ = child.kill();
        }
    }
}

impl Tab {
    fn new(id: u64, ctx: egui::Context, title: String) -> Result<Self, String> {
        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(PtySize {
                rows: 24,
                cols: 80,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| format!("openpty: {e}"))?;

        #[cfg(windows)]
        let shell = std::env::var("COMSPEC").unwrap_or_else(|_| "cmd.exe".to_string());
        #[cfg(not(windows))]
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/bash".to_string());

        let mut cmd = CommandBuilder::new(&shell);
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        if let Ok(cwd) = std::env::current_dir() {
            // cmd.exe rejects UNC paths (e.g. when launched from WSL) as cwd.
            #[cfg(windows)]
            let skip_unc = cwd.to_string_lossy().starts_with("\\\\");
            #[cfg(not(windows))]
            let skip_unc = false;
            if !skip_unc {
                cmd.cwd(cwd);
            }
        }

        let child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|e| format!("spawn shell: {e}"))?;
        drop(pair.slave);

        let reader = pair
            .master
            .try_clone_reader()
            .map_err(|e| format!("clone reader: {e}"))?;
        let writer = pair
            .master
            .take_writer()
            .map_err(|e| format!("take writer: {e}"))?;
        let master = Arc::new(Mutex::new(pair.master));

        let (output_tx, output_rx) = mpsc::channel::<Vec<u8>>();
        let (input_tx, input_rx) = mpsc::channel::<Vec<u8>>();
        let (event_tx, event_rx) = mpsc::channel::<PtyEvent>();

        let read_ctx = ctx.clone();
        std::thread::Builder::new()
            .name(format!("poc-pty-read-{id}"))
            .spawn(move || {
                let mut reader = reader;
                let mut buf = [0u8; 8192];
                loop {
                    match reader.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => {
                            if output_tx.send(buf[..n].to_vec()).is_err() {
                                break;
                            }
                            read_ctx.request_repaint();
                        }
                        Err(_) => break,
                    }
                }
            })
            .map_err(|e| format!("reader thread: {e}"))?;

        std::thread::Builder::new()
            .name(format!("poc-pty-write-{id}"))
            .spawn(move || {
                let mut writer = writer;
                while let Ok(bytes) = input_rx.recv() {
                    if writer.write_all(&bytes).is_err() {
                        break;
                    }
                    let _ = writer.flush();
                }
            })
            .map_err(|e| format!("writer thread: {e}"))?;

        let backend = TerminalBackend::new(id, ctx, input_tx, event_tx);

        Ok(Self {
            title,
            backend,
            output_rx,
            event_rx,
            master: Some(master),
            child: Some(child),
            resize_tx: None,
            status_rx: None,
            status: None,
            _ssh_runtime: None,
            size: (80, 24),
        })
    }

    fn new_ssh(
        id: u64,
        ctx: egui::Context,
        title: String,
        host: String,
        port: u16,
        username: String,
        password: String,
    ) -> Result<Self, String> {
        let transport =
            crate::ssh::SshTransport::connect(ctx.clone(), host, port, username, password)?;
        let (event_tx, event_rx) = mpsc::channel::<PtyEvent>();
        let backend = TerminalBackend::new(id, ctx, transport.input_tx, event_tx);
        Ok(Self {
            title,
            backend,
            output_rx: transport.output_rx,
            event_rx,
            master: None,
            child: None,
            resize_tx: Some(transport.resize_tx),
            status_rx: Some(transport.status_rx),
            status: None,
            _ssh_runtime: Some(transport._runtime),
            size: (80, 24),
        })
    }

    fn pump(&mut self) {
        let mut data = Vec::new();
        for chunk in self.output_rx.try_iter() {
            data.extend_from_slice(&chunk);
        }
        if !data.is_empty() {
            self.backend.feed(&data);
        }
        while let Ok(event) = self.event_rx.try_recv() {
            if let PtyEvent::Title(title) = event {
                self.title = title;
            }
        }
        if let Some(status_rx) = &self.status_rx {
            while let Ok(text) = status_rx.try_recv() {
                if text.starts_with("SSH 已连接") {
                    self.status = None;
                } else {
                    self.status = Some(text);
                }
            }
        }
    }

    fn resize_if_needed(&mut self) {
        let (cols, rows) = self.backend.size();
        if cols > 0 && rows > 0 && (cols, rows) != self.size {
            self.size = (cols, rows);
            if let Some(master) = &self.master {
                if let Ok(master) = master.lock() {
                    let _ = master.resize(PtySize {
                        rows,
                        cols,
                        pixel_width: 0,
                        pixel_height: 0,
                    });
                }
            } else if let Some(resize_tx) = &self.resize_tx {
                let _ = resize_tx.send((cols as u32, rows as u32));
            }
        }
    }
}

impl PocApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        install_fonts(&cc.egui_ctx);
        cc.egui_ctx.set_visuals(egui::Visuals::dark());
        let mut app = Self {
            tabs: Vec::new(),
            active: 0,
            next_id: 0,
            status: String::new(),
            ssh_dialog: None,
        };
        app.add_local_tab(&cc.egui_ctx);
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

    fn add_local_tab(&mut self, ctx: &egui::Context) {
        let id = self.next_id;
        self.next_id += 1;
        let title = format!("本地 Shell {}", id + 1);
        match Tab::new(id, ctx.clone(), title) {
            Ok(tab) => {
                self.tabs.push(tab);
                self.active = self.tabs.len() - 1;
                self.status.clear();
            }
            Err(err) => {
                self.status = format!("打开本地 Shell 失败: {err}");
                log::error!("{}", self.status);
            }
        }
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
        let id = self.next_id;
        self.next_id += 1;
        let title = format!("SSH {}@{}", username, host);
        match Tab::new_ssh(id, ctx.clone(), title, host, port, username, form.password) {
            Ok(tab) => {
                self.tabs.push(tab);
                self.active = self.tabs.len() - 1;
                self.status.clear();
            }
            Err(err) => {
                self.status = format!("打开 SSH 失败: {err}");
                log::error!("{}", self.status);
            }
        }
    }
}

impl eframe::App for PocApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        for tab in &mut self.tabs {
            tab.pump();
        }
        let active = self.active.min(self.tabs.len().saturating_sub(1));
        if !self.tabs.is_empty() {
            self.active = active;
        }

        egui::Panel::top("poc-tabs").show(ui, |ui| {
            ui.horizontal(|ui| {
                for (index, tab) in self.tabs.iter().enumerate() {
                    let label = tab.title.clone();
                    if ui.selectable_label(self.active == index, label).clicked() {
                        self.active = index;
                    }
                }
                if ui.button("+ 本地 Shell").clicked() {
                    self.add_local_tab(&ctx);
                }
                if ui.button("SSH…").clicked() {
                    self.ssh_dialog = Some(SshForm::default());
                }
                if ui.button("关闭当前").clicked() && !self.tabs.is_empty() {
                    self.tabs.remove(self.active.min(self.tabs.len() - 1));
                    self.active = self.active.min(self.tabs.len().saturating_sub(1));
                }
            });
            ui.horizontal(|ui| {
                ui.label("xtshell egui POC: 本地 PTY / SSH → 外部 feed 终端");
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

        egui::CentralPanel::default().show(ui, |ui| {
            if self.tabs.is_empty() {
                ui.centered_and_justified(|ui| {
                    ui.label("没有会话，点击上方“+ 本地 Shell”或“SSH…”");
                });
                return;
            }
            let active = self.active.min(self.tabs.len() - 1);
            let tab = &mut self.tabs[active];
            let terminal = TerminalView::new(ui, &mut tab.backend)
                .set_focus(true)
                .set_font(TerminalFont::default())
                .set_theme(TerminalTheme::default());
            ui.add(terminal);
            tab.resize_if_needed();
        });

        egui::Panel::bottom("poc-status").show(ui, |ui| {
            ui.horizontal(|ui| {
                if let Some(tab) = self.tabs.get(active) {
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
    }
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
        fonts.font_data.insert(
            "cjk".to_string(),
            Arc::new(egui::FontData::from_owned(bytes)),
        );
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
