use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use xtshell_core::events::{AuthFailedEvent, EventSink};
use xtshell_core::profile::{
    PortForward, ProfileFolder, ProfileSessionView, ProfileStore, ProfilesTree,
    SaveProfileRequest, SharedProfiles, Socks5Config, TerminalAppearance,
};
use xtshell_core::protocol::ssh::HostKeyPrompt;
use xtshell_core::runtime::CoreRuntime;
use xtshell_core::session::manager::{SessionConfig, SessionManager, SharedManager};
use xtshell_core::sftp::SftpEntryDto;
use xtshell_terminal::{
    ColorPalette, FontSettings, PtyEvent, TerminalBackend, TerminalFont, TerminalTheme,
    TerminalView,
};


#[derive(Clone)]
struct TerminalDefaults {
    font_family: String,
    font_size: u16,
    encoding: String,
    color_scheme: String,
    local_shell: String,
    local_shell_args: String,
}

impl TerminalDefaults {
    fn new() -> Self {
        Self {
            font_family: FONT_OPTIONS[0].0.to_string(),
            font_size: 13,
            encoding: "utf-8".to_string(),
            color_scheme: "dark".to_string(),
            local_shell: String::new(),
            local_shell_args: String::new(),
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
struct AppSettings {
    theme: String,
    font_family: String,
    font_size: u16,
    encoding: String,
    color_scheme: String,
    local_shell: String,
    local_shell_args: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        let defaults = TerminalDefaults::new();
        Self {
            theme: "light".to_string(),
            font_family: defaults.font_family,
            font_size: defaults.font_size,
            encoding: defaults.encoding,
            color_scheme: defaults.color_scheme,
            local_shell: defaults.local_shell,
            local_shell_args: defaults.local_shell_args,
        }
    }
}

impl AppSettings {
    fn load(dir: &std::path::Path) -> Self {
        let path = dir.join("settings.json");
        match std::fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str(text.trim_start_matches('\u{feff}')) {
                Ok(settings) => settings,
                Err(err) => {
                    log::warn!("解析 {} 失败，使用默认设置: {err}", path.display());
                    Self::default()
                }
            },
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Err(err) => {
                log::warn!("读取 {} 失败，使用默认设置: {err}", path.display());
                Self::default()
            }
        }
    }

    fn save(&self, dir: &std::path::Path) {
        let path = dir.join("settings.json");
        match serde_json::to_string_pretty(self) {
            Ok(text) => {
                if let Err(err) = std::fs::write(&path, text) {
                    log::warn!("保存 {} 失败: {err}", path.display());
                }
            }
            Err(err) => log::warn!("序列化设置失败: {err}"),
        }
    }

    fn normalize(&mut self) {
        if self.theme != "dark" && self.theme != "light" {
            self.theme = "light".to_string();
        }
        self.font_size = self.font_size.clamp(8, 32);
        if !FONT_OPTIONS.iter().any(|(value, _)| *value == self.font_family) {
            self.font_family = FONT_OPTIONS[0].0.to_string();
        }
        if !ENCODING_OPTIONS.iter().any(|(value, _)| *value == self.encoding) {
            self.encoding = "utf-8".to_string();
        }
        if !COLOR_SCHEME_OPTIONS
            .iter()
            .any(|(value, _)| *value == self.color_scheme)
        {
            self.color_scheme = "dark".to_string();
        }
    }
}

struct FontDialogState {
    font_family: String,
    font_size: String,
}

struct DefaultsDialogState {
    font_family: String,
    font_size: String,
    encoding: String,
    color_scheme: String,
    local_shell: String,
    local_shell_args: String,
}

#[derive(Clone, Copy)]
enum AppAction {
    New,
    Exit,
    Copy,
    Paste,
    Disconnect,
    Reconnect,
    FontSettings,
    EncodingSettings,
    AppearanceSettings,
    DefaultSettings,
    ThemeDark,
    ThemeLight,
    Sftp,
    Mcp,
    About,
    AppLog,
    ToggleSessionLog,
}

pub struct XtShellApp {
    rt: tokio::runtime::Runtime,
    core: Arc<CoreRuntime>,
    mgr: SharedManager,
    profiles: SharedProfiles,
    req_tx: UnboundedSender<UiRequest>,
    event_tx: UnboundedSender<CoreEvent>,
    event_rx: UnboundedReceiver<CoreEvent>,
    ctx: egui::Context,
    tabs: Vec<Tab>,
    active: usize,
    focus_terminal: bool,
    next_ui_id: u64,
    local_count: u32,
    status: String,
    sidebar_tab: SidebarTab,
    sidebar_collapsed: bool,
    expanded_folders: HashSet<String>,
    sidebar_edit: Option<SidebarEdit>,
    defaults: TerminalDefaults,
    loaded_terminal_fonts: HashSet<String>,
    app_theme: String,
    font_dialog: Option<FontDialogState>,
    encoding_dialog: Option<String>,
    appearance_dialog: Option<String>,
    defaults_dialog: Option<DefaultsDialogState>,
    about_dialog: bool,
    mcp_dialog: bool,
    mcp_ready: Arc<AtomicBool>,
    mcp_port: u16,
    log_dialog: bool,
    profile_form: Option<ProfileForm>,
    auth_retry: Option<AuthRetry>,
    hostkey_prompts: Vec<HostKeyPrompt>,
    sftp: Option<SftpPanel>,
    zmodem_prompts: Vec<ZmodemPrompt>,
    zmodem_status: String,
}

enum UiRequest {
    Input { session_id: String, data: Vec<u8> },
    Resize { session_id: String, cols: u32, rows: u32 },
}

enum CoreEvent {
    SessionOutput { session_id: String, data: Vec<u8> },
    SessionState { session_id: String, state: String },
    SessionError { session_id: String, message: String },
    AuthFailed {
        session_id: String,
        profile_id: String,
        message: String,
    },
    HostKeyPrompt(HostKeyPrompt),
    SftpEntries {
        session_id: String,
        path: String,
        entries: Vec<SftpEntryDto>,
        error: Option<String>,
    },
    SftpNotice { session_id: String, message: String },
    SftpProgress {
        session_id: String,
        kind: String,
        name: String,
        done: u64,
        total: u64,
    },
    ZmodemAskDir { session_id: String },
    ZmodemAskFiles { session_id: String },
    ZmodemRequest { session_id: String },
    ZmodemProgress {
        kind: String,
        name: String,
        done: u64,
        total: u64,
    },
    ZmodemConflict {
        session_id: String,
        temp: String,
        name: String,
        dest: String,
        size: u64,
    },
    ZmodemNotice { message: String },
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
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SidebarTab {
    Sessions,
    Sftp,
}

struct SidebarEdit {
    folder: bool,
    id: String,
    value: String,
    focus_pending: bool,
}

#[derive(Clone)]
enum DragItem {
    Folder(String),
    Profile(String),
}

enum ProfileTreeAction {
    Launch { id: String, name: String },
    Edit(ProfileSessionView),
    NewConnection { folder: Option<String> },
    NewFolder { parent: Option<String> },
    ToggleFolder(String),
    StartRename { folder: bool, id: String, value: String },
    CommitRename { folder: bool, id: String, value: String },
    DeleteFolder(String),
    DeleteProfile(String),
    MoveFolder { id: String, parent: Option<String> },
    MoveProfile { id: String, folder: Option<String> },
}

struct AuthRetry {
    profile_id: String,
    name: String,
    password: String,
    error: String,
}

struct ProfileForm {
    id: Option<String>,
    folder: Option<String>,
    connect: bool,
    active_tab: String,
    name: String,
    protocol: String,
    host: String,
    port: String,
    username: String,
    password: String,
    auth_mode: String,
    remember_password: bool,
    private_key: String,
    passphrase: String,
    shell: String,
    shell_args: String,
    serial_port: String,
    baud_rate: String,
    data_bits: String,
    stop_bits: String,
    parity: String,
    serial_ports: Vec<(String, String)>,
    serial_ports_loaded: bool,
    encoding: String,
    font_family: String,
    font_size: String,
    color_scheme: String,
    forwards: Vec<ForwardForm>,
    socks5_enabled: bool,
    socks5_port: String,
    has_stored_password: bool,
    error: String,
}

#[derive(Clone)]
struct ForwardForm {
    local_addr: String,
    local_port: String,
    remote_addr: String,
    remote_port: String,
}

impl ForwardForm {
    fn from_forward(forward: &PortForward) -> Self {
        Self {
            local_addr: forward.local_addr.clone(),
            local_port: if forward.local_port == 0 {
                String::new()
            } else {
                forward.local_port.to_string()
            },
            remote_addr: forward.remote_addr.clone(),
            remote_port: if forward.remote_port == 0 {
                String::new()
            } else {
                forward.remote_port.to_string()
            },
        }
    }
}

const FONT_OPTIONS: [(&str, &str); 6] = [
    ("\"Cascadia Mono\", Consolas, monospace", "Cascadia Mono"),
    ("Consolas, monospace", "Consolas"),
    ("\"Courier New\", monospace", "Courier New"),
    ("\"JetBrains Mono\", Consolas, monospace", "JetBrains Mono"),
    ("\"Fira Code\", Consolas, monospace", "Fira Code"),
    ("\"DejaVu Sans Mono\", monospace", "DejaVu Sans Mono"),
];
const ENCODING_OPTIONS: [(&str, &str); 5] = [
    ("utf-8", "UTF-8"),
    ("gbk", "GBK"),
    ("gb18030", "GB18030"),
    ("big5", "Big5"),
    ("latin1", "Latin-1"),
];
const COLOR_SCHEME_OPTIONS: [(&str, &str); 4] = [
    ("dark", "深色"),
    ("light", "浅色"),
    ("solarized-dark", "Solarized 深色"),
    ("solarized-light", "Solarized 浅色"),
];
const BAUD_OPTIONS: [u32; 6] = [115200, 57600, 38400, 19200, 9600, 4800];
const DATA_BITS_OPTIONS: [u8; 4] = [8, 7, 6, 5];
const STOP_BITS_OPTIONS: [u8; 2] = [1, 2];
const PARITY_OPTIONS: [(&str, &str, bool); 5] = [
    ("None", "None", true),
    ("Odd", "Odd", true),
    ("Even", "Even", true),
    ("Mark", "Mark（库暂不支持）", false),
    ("Space", "Space（库暂不支持）", false),
];

fn option_label(options: &[(&str, &str)], value: &str) -> String {
    options
        .iter()
        .find(|(key, _)| *key == value)
        .map(|(_, label)| (*label).to_string())
        .unwrap_or_else(|| value.to_string())
}

impl ProfileForm {
    fn new() -> Self {
        Self {
            id: None,
            folder: None,
            connect: false,
            active_tab: "general".to_string(),
            name: String::new(),
            protocol: "ssh".to_string(),
            host: String::new(),
            port: "22".to_string(),
            username: String::new(),
            password: String::new(),
            auth_mode: "password".to_string(),
            remember_password: false,
            private_key: String::new(),
            passphrase: String::new(),
            shell: String::new(),
            shell_args: String::new(),
            serial_port: String::new(),
            baud_rate: "9600".to_string(),
            data_bits: "8".to_string(),
            stop_bits: "1".to_string(),
            parity: "None".to_string(),
            serial_ports: Vec::new(),
            serial_ports_loaded: false,
            encoding: "utf-8".to_string(),
            font_family: FONT_OPTIONS[0].0.to_string(),
            font_size: "13".to_string(),
            color_scheme: "dark".to_string(),
            forwards: Vec::new(),
            socks5_enabled: false,
            socks5_port: "1080".to_string(),
            has_stored_password: false,
            error: String::new(),
        }
    }

    fn new_connect() -> Self {
        let mut form = Self::new();
        form.connect = true;
        form
    }

    fn from_view(profile: &ProfileSessionView) -> Self {
        let default_port = match profile.protocol.as_str() {
            "ssh" => "22",
            "telnet" => "23",
            _ => "",
        };
        let appearance = profile.terminal_appearance.as_ref();
        let encoding = profile
            .encoding
            .clone()
            .or_else(|| appearance.and_then(|appearance| appearance.encoding.clone()))
            .unwrap_or_else(|| "utf-8".to_string());
        Self {
            id: Some(profile.id.clone()),
            folder: profile.folder.clone(),
            connect: false,
            active_tab: "general".to_string(),
            name: profile.name.clone(),
            protocol: profile.protocol.clone(),
            host: profile.host.clone().unwrap_or_default(),
            port: profile
                .port
                .map(|port| port.to_string())
                .unwrap_or_else(|| default_port.to_string()),
            username: profile.username.clone().unwrap_or_default(),
            password: String::new(),
            auth_mode: if profile.private_key.is_some() {
                "key".to_string()
            } else {
                "password".to_string()
            },
            remember_password: profile.has_password || profile.has_passphrase,
            private_key: profile.private_key.clone().unwrap_or_default(),
            passphrase: String::new(),
            shell: profile.shell.clone().unwrap_or_default(),
            shell_args: profile.shell_args.clone().unwrap_or_default(),
            serial_port: profile.serial_port.clone().unwrap_or_default(),
            baud_rate: profile
                .baud_rate
                .map(|baud| baud.to_string())
                .unwrap_or_else(|| "9600".to_string()),
            data_bits: profile
                .data_bits
                .map(|bits| bits.to_string())
                .unwrap_or_else(|| "8".to_string()),
            stop_bits: profile
                .stop_bits
                .map(|bits| bits.to_string())
                .unwrap_or_else(|| "1".to_string()),
            parity: profile.parity.clone().unwrap_or_else(|| "None".to_string()),
            serial_ports: Vec::new(),
            serial_ports_loaded: false,
            encoding,
            font_family: appearance
                .and_then(|appearance| appearance.font_family.clone())
                .unwrap_or_else(|| FONT_OPTIONS[0].0.to_string()),
            font_size: appearance
                .and_then(|appearance| appearance.font_size)
                .map(|size| size.to_string())
                .unwrap_or_else(|| "13".to_string()),
            color_scheme: appearance
                .and_then(|appearance| appearance.color_scheme.clone())
                .unwrap_or_else(|| "dark".to_string()),
            forwards: profile
                .forwards
                .iter()
                .map(ForwardForm::from_forward)
                .collect(),
            socks5_enabled: profile
                .socks5
                .as_ref()
                .map(|socks5| socks5.enabled)
                .unwrap_or(false),
            socks5_port: profile
                .socks5
                .as_ref()
                .map(|socks5| socks5.local_port.max(1).to_string())
                .unwrap_or_else(|| "1080".to_string()),
            has_stored_password: profile.has_password,
            error: String::new(),
        }
    }

    fn refresh_serial_ports(&mut self) {
        self.serial_ports_loaded = true;
        match xtshell_core::protocol::serial::available_ports() {
            Ok(ports) => {
                self.serial_ports = ports
                    .into_iter()
                    .map(|port| (port.path, port.kind))
                    .collect();
                if !self.serial_ports.is_empty()
                    && !self
                        .serial_ports
                        .iter()
                        .any(|(path, _)| path == &self.serial_port)
                {
                    self.serial_port = self.serial_ports[0].0.clone();
                }
            }
            Err(_) => {
                self.serial_ports.clear();
            }
        }
    }

    fn to_request(&self) -> Result<SaveProfileRequest, String> {
        let protocol = self.protocol.trim().to_string();
        let non_empty = |value: &str| {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        };
        let name = if self.name.trim().is_empty() {
            match protocol.as_str() {
                "ssh" | "telnet" => non_empty(&self.host)
                    .ok_or_else(|| "会话名称或主机不能为空".to_string())?,
                "serial" => non_empty(&self.serial_port)
                    .ok_or_else(|| "会话名称或串口不能为空".to_string())?,
                "local" => non_empty(&self.shell)
                    .map(|shell| {
                        std::path::Path::new(&shell)
                            .file_name()
                            .map(|name| name.to_string_lossy().into_owned())
                            .unwrap_or(shell)
                    })
                    .unwrap_or_else(|| "本地 Shell".to_string()),
                _ => "会话".to_string(),
            }
        } else {
            self.name.trim().to_string()
        };
        let mut req = SaveProfileRequest {
            id: self.id.clone(),
            name,
            folder: self.folder.clone(),
            protocol: protocol.clone(),
            ..Default::default()
        };
        match protocol.as_str() {
            "ssh" | "telnet" => {
                let host =
                    non_empty(&self.host).ok_or_else(|| "主机不能为空".to_string())?;
                let default_port = if protocol == "ssh" { 22 } else { 23 };
                let port: u16 = if self.port.trim().is_empty() {
                    default_port
                } else {
                    self.port
                        .trim()
                        .parse()
                        .map_err(|_| format!("端口无效: {}", self.port))?
                };
                if port == 0 {
                    return Err("端口不能为 0".to_string());
                }
                req.host = Some(host);
                req.port = Some(port);
                req.username = non_empty(&self.username);
                if protocol == "ssh" {
                    let auth_mode = if self.auth_mode == "key" {
                        "key"
                    } else {
                        "password"
                    }
                    .to_string();
                    if auth_mode == "key" {
                        req.private_key = Some(
                            non_empty(&self.private_key)
                                .ok_or_else(|| "私钥路径不能为空".to_string())?,
                        );
                        req.private_key_passphrase = non_empty(&self.passphrase);
                        req.password = None;
                    } else {
                        req.password = non_empty(&self.password);
                        req.private_key = None;
                        req.private_key_passphrase = None;
                    }
                    req.auth_mode = Some(auth_mode);
                } else {
                    req.auth_mode = Some("password".to_string());
                    req.password = non_empty(&self.password);
                }
                req.remember_password = self.remember_password;
            }
            "serial" => {
                req.serial_port = Some(
                    non_empty(&self.serial_port)
                        .ok_or_else(|| "串口不能为空".to_string())?,
                );
                let baud: u32 = if self.baud_rate.trim().is_empty() {
                    9600
                } else {
                    self.baud_rate
                        .trim()
                        .parse()
                        .map_err(|_| format!("波特率无效: {}", self.baud_rate))?
                };
                let data_bits: u8 = if self.data_bits.trim().is_empty() {
                    8
                } else {
                    self.data_bits
                        .trim()
                        .parse()
                        .map_err(|_| format!("数据位无效: {}", self.data_bits))?
                };
                let stop_bits: u8 = if self.stop_bits.trim().is_empty() {
                    1
                } else {
                    self.stop_bits
                        .trim()
                        .parse()
                        .map_err(|_| format!("停止位无效: {}", self.stop_bits))?
                };
                req.baud_rate = Some(baud);
                req.data_bits = Some(data_bits);
                req.stop_bits = Some(stop_bits);
                req.parity = Some(
                    non_empty(&self.parity).unwrap_or_else(|| "None".to_string()),
                );
            }
            "local" => {
                let shell = non_empty(&self.shell);
                req.shell_args = shell.as_ref().and_then(|_| non_empty(&self.shell_args));
                req.shell = shell;
            }
            other => return Err(format!("不支持的协议: {other}")),
        }
        let font_size = self
            .font_size
            .trim()
            .parse::<u16>()
            .unwrap_or(13)
            .clamp(8, 32);
        req.encoding = if self.encoding == "utf-8" {
            None
        } else {
            Some(self.encoding.clone())
        };
        req.terminal_appearance = Some(TerminalAppearance {
            font_family: Some(self.font_family.clone()),
            font_size: Some(font_size),
            encoding: Some(self.encoding.clone()),
            color_scheme: Some(self.color_scheme.clone()),
        });
        if protocol == "ssh" {
            req.forwards = self
                .forwards
                .iter()
                .filter_map(|forward| {
                    let local_port: u16 = forward.local_port.trim().parse().unwrap_or(0);
                    if local_port == 0 {
                        return None;
                    }
                    Some(PortForward {
                        local_addr: forward.local_addr.trim().to_string(),
                        local_port,
                        remote_addr: forward.remote_addr.trim().to_string(),
                        remote_port: forward.remote_port.trim().parse().unwrap_or(0),
                    })
                })
                .collect();
            let socks5_port: u16 = self.socks5_port.trim().parse().unwrap_or(0);
            req.socks5 = if self.socks5_enabled && socks5_port > 0 {
                Some(Socks5Config {
                    enabled: true,
                    local_port: socks5_port,
                })
            } else {
                None
            };
        }
        Ok(req)
    }
}

struct SftpPanel {
    session_id: String,
    path: String,
    entries: Vec<SftpEntryDto>,
    status: String,
    progress: String,
    input_dialog: Option<SftpInputDialog>,
}

impl SftpPanel {
    fn new(session_id: String, path: String) -> Self {
        Self {
            session_id,
            path,
            entries: Vec::new(),
            status: "正在连接…".to_string(),
            progress: String::new(),
            input_dialog: None,
        }
    }
}

struct SftpInputDialog {
    title: String,
    message: String,
    value: String,
    kind: SftpInputKind,
    error: String,
    focus_pending: bool,
}

#[derive(Clone)]
enum SftpInputKind {
    Mkdir,
    Rename { remote: String },
}

enum SftpJob {
    Connect { session_id: String, path: String },
    List { session_id: String, path: String },
    Mkdir { session_id: String, dir: String, refresh_path: String },
    Rename { session_id: String, old: String, new: String, refresh_path: String },
    Remove { session_id: String, remote: String, is_dir: bool, refresh_path: String },
    Upload { session_id: String, remote_dir: String, local: String, overwrite: bool },
    Download { session_id: String, remote: String, local: String },
    Disconnect { session_id: String },
}

enum SftpAction {
    Up,
    OpenDir(String),
    Close,
    Mkdir(String),
    Rename { old: String, new: String },
    Remove { remote: String, is_dir: bool },
    Upload { local: String, overwrite: bool },
    Download { remote: String, local: String },
}

enum ZmodemPrompt {
    AskDir { session_id: String, dir: String },
    AskFiles { session_id: String, paths: String },
    Request { session_id: String },
    Conflict {
        session_id: String,
        temp: String,
        name: String,
        dest: String,
        size: u64,
    },
}

impl ZmodemPrompt {
    fn session_id(&self) -> &str {
        match self {
            ZmodemPrompt::AskDir { session_id, .. }
            | ZmodemPrompt::AskFiles { session_id, .. }
            | ZmodemPrompt::Request { session_id }
            | ZmodemPrompt::Conflict { session_id, .. } => session_id,
        }
    }
}

enum ZmodemUiAction {
    AcceptDir,
    AcceptFiles,
    ChooseDir,
    ChooseFiles,
    Cancel,
    Conflict(&'static str),
}

struct Tab {
    session_id: String,
    protocol: String,
    title: String,
    profile_id: Option<String>,
    encoding: String,
    font_family: Option<String>,
    font_size: Option<u16>,
    color_scheme: Option<String>,
    decoder: Option<encoding_rs::Decoder>,
    connected: bool,
    closed: bool,
    recording: bool,
    log_path: Option<String>,
    backend: TerminalBackend,
    input_rx: Receiver<Vec<u8>>,
    event_rx: Receiver<PtyEvent>,
    size: (u16, u16),
    /// Initial resize can race with connection setup; retry once the stream produces output.
    resize_retry: bool,
    status: Option<String>,
}

impl Tab {
    fn set_encoding(&mut self, encoding: &str) {
        self.encoding = encoding.to_string();
        self.decoder = decoder_for_encoding(encoding);
    }

    fn decode_output(&mut self, data: &[u8]) -> Vec<u8> {
        if self.encoding == "utf-8" {
            return data.to_vec();
        }
        let Some(decoder) = self.decoder.as_mut() else {
            return data.to_vec();
        };
        let mut decoded = String::new();
        let _ = decoder.decode_to_string(data, &mut decoded, false);
        decoded.into_bytes()
    }

    fn apply_profile_view(&mut self, view: &ProfileSessionView) {
        let appearance = view.terminal_appearance.as_ref();
        if let Some(encoding) = view
            .encoding
            .clone()
            .or_else(|| appearance.and_then(|appearance| appearance.encoding.clone()))
        {
            self.set_encoding(&encoding);
        }
        self.font_family = appearance.and_then(|appearance| appearance.font_family.clone());
        self.font_size = appearance.and_then(|appearance| appearance.font_size);
        self.color_scheme = appearance.and_then(|appearance| appearance.color_scheme.clone());
    }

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

impl XtShellApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let loaded_terminal_fonts = install_fonts(&cc.egui_ctx);

        let data_dir = app_data_dir();
        if let Err(err) = std::fs::create_dir_all(&data_dir) {
            log::warn!("创建 2.0 数据目录失败 {}: {err}", data_dir.display());
        }
        let mut settings = AppSettings::load(&data_dir);
        settings.normalize();
        cc.egui_ctx.set_visuals(if settings.theme == "dark" {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        });
        xtshell_core::applog::init(&data_dir);
        log::info!("2.0 数据目录: {}", data_dir.display());

        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("create tokio runtime");

        let (event_tx, event_rx) = tokio::sync::mpsc::unbounded_channel::<CoreEvent>();
        let sink: Arc<dyn EventSink> = Arc::new(EguiEventSink {
            ctx: cc.egui_ctx.clone(),
            tx: event_tx.clone(),
        });
        let core = Arc::new(CoreRuntime::new(sink, data_dir.clone()));
        let mgr: SharedManager = Arc::new(tokio::sync::Mutex::new(SessionManager::new(64 * 1024)));

        let profiles: SharedProfiles = match ProfileStore::open(&data_dir) {
            Ok(store) => Arc::new(tokio::sync::Mutex::new(store)),
            Err(err) => {
                log::warn!("档案存储加载失败 {err}，改用临时目录");
                let fallback = std::env::temp_dir()
                    .join(format!("xtshell-fallback-profiles-{}", std::process::id()));
                Arc::new(tokio::sync::Mutex::new(
                    ProfileStore::open(&fallback).expect("fallback profile store"),
                ))
            }
        };

        let mcp_port = std::env::var("XTSHELL_MCP_PORT")
            .ok()
            .and_then(|value| value.parse::<u16>().ok())
            .unwrap_or(9567);
        let mcp_ready = Arc::new(AtomicBool::new(false));
        {
            let mcp_mgr = mgr.clone();
            let mcp_profiles = profiles.clone();
            let mcp_core = core.clone();
            let ready = mcp_ready.clone();
            rt.spawn(async move {
                if let Err(err) = crate::mcp::serve_mcp(
                    mcp_mgr,
                    mcp_profiles,
                    mcp_core,
                    mcp_port,
                    ready.clone(),
                )
                .await
                {
                    ready.store(false, Ordering::SeqCst);
                    log::error!("MCP 服务启动失败 (端口 {mcp_port}): {err}");
                    xtshell_core::applog::error(&format!(
                        "MCP 服务启动失败 (端口 {mcp_port}): {err}"
                    ));
                }
            });
        }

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
            event_tx,
            event_rx,
            ctx: cc.egui_ctx.clone(),
            tabs: Vec::new(),
            active: 0,
            focus_terminal: true,
            next_ui_id: 0,
            local_count: 0,
            status: String::new(),
            sidebar_tab: SidebarTab::Sessions,
            sidebar_collapsed: false,
            expanded_folders: HashSet::new(),
            sidebar_edit: None,
            defaults: TerminalDefaults {
                font_family: settings.font_family.clone(),
                font_size: settings.font_size,
                encoding: settings.encoding.clone(),
                color_scheme: settings.color_scheme.clone(),
                local_shell: settings.local_shell.clone(),
                local_shell_args: settings.local_shell_args.clone(),
            },
            loaded_terminal_fonts,
            app_theme: settings.theme.clone(),
            font_dialog: None,
            encoding_dialog: None,
            appearance_dialog: None,
            defaults_dialog: None,
            about_dialog: false,
            mcp_dialog: false,
            mcp_ready,
            mcp_port,
            log_dialog: false,
            profile_form: None,
            auth_retry: None,
            hostkey_prompts: Vec::new(),
            sftp: None,
            zmodem_prompts: Vec::new(),
            zmodem_status: String::new(),
        };
        app.add_local_tab(&cc.egui_ctx);
        // 2.0 自动化/调试 hook: pre-launch a saved profile when set.
        if let Ok(profile_id) = std::env::var("XTSHELL_PROFILE_ID") {
            if !profile_id.trim().is_empty() {
                app.add_profile_tab(&cc.egui_ctx, profile_id, "档案会话".to_string());
            }
        }
        // 2.0 自动化/调试 hook: open the profile/new-session forms for UI checks.
        if std::env::var("XTSHELL_PROFILE_FORM").is_ok() {
            app.profile_form = Some(ProfileForm::new());
        }
        if std::env::var("XTSHELL_NEW_SESSION_FORM").is_ok() {
            let form = app.new_connect_form(None);
            app.profile_form = Some(form);
        }
        if let Ok(dialog) = std::env::var("XTSHELL_OPEN_DIALOG") {
            match dialog.trim() {
                "font" => {
                    app.font_dialog = Some(FontDialogState {
                        font_family: app.defaults.font_family.clone(),
                        font_size: app.defaults.font_size.to_string(),
                    });
                }
                "encoding" => {
                    app.encoding_dialog = Some(app.defaults.encoding.clone());
                }
                "appearance" => {
                    app.appearance_dialog = Some(app.defaults.color_scheme.clone());
                }
                "defaults" => {
                    let state = DefaultsDialogState {
                        font_family: app.defaults.font_family.clone(),
                        font_size: app.defaults.font_size.to_string(),
                        encoding: app.defaults.encoding.clone(),
                        color_scheme: app.defaults.color_scheme.clone(),
                        local_shell: app.defaults.local_shell.clone(),
                        local_shell_args: app.defaults.local_shell_args.clone(),
                    };
                    app.defaults_dialog = Some(state);
                }
                "about" => app.about_dialog = true,
                "mcp" => app.mcp_dialog = true,
                "log" => app.log_dialog = true,
                "new" => {
                    let form = app.new_connect_form(None);
                    app.profile_form = Some(form);
                }
                _ => {}
            }
        }
        // 2.0 自动化/调试 hook: pre-connect one SSH tab when env vars are set.
        if let Ok(host) = std::env::var("XTSHELL_SSH_HOST") {
            let port = std::env::var("XTSHELL_SSH_PORT")
                .ok()
                .and_then(|value| value.parse().ok())
                .unwrap_or(22);
            let username = std::env::var("XTSHELL_SSH_USER").unwrap_or_default();
            let password = std::env::var("XTSHELL_SSH_PASSWORD").unwrap_or_default();
            let mut form = ProfileForm::new_connect();
            form.host = host;
            form.port = port.to_string();
            form.username = username;
            form.password = password;
            app.submit_connect_form(&cc.egui_ctx, form);
        }
        app
    }

    fn push_tab(
        &mut self,
        ctx: &egui::Context,
        session_id: String,
        title: String,
        protocol: &str,
    ) {
        let ui_id = self.next_ui_id;
        self.next_ui_id += 1;
        let (term_input_tx, term_input_rx) = mpsc::channel::<Vec<u8>>();
        let (event_tx, event_rx) = mpsc::channel::<PtyEvent>();
        let backend = TerminalBackend::new(ui_id, ctx.clone(), term_input_tx, event_tx);
        let encoding = self.defaults.encoding.clone();
        let decoder = decoder_for_encoding(&encoding);
        self.tabs.push(Tab {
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
        });
        self.active = self.tabs.len() - 1;
        self.focus_terminal = true;
    }

    fn add_local_tab(&mut self, ctx: &egui::Context) {
        self.local_count += 1;
        let title = format!("本地 Shell {}", self.local_count);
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

    fn submit_connect_form(&mut self, ctx: &egui::Context, form: ProfileForm) {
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
                .unwrap_or_else(|| "本地 Shell".to_string()),
            other => other.to_string(),
        };
        let profiles = self.profiles.clone();
        let req_for_save = req.clone();
        if let Err(err) = self
            .rt
            .block_on(async move { profiles.lock().await.upsert_session(req_for_save) })
        {
            let mut form = form;
            form.error = format!("保存档案失败: {err}");
            self.profile_form = Some(form);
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

    fn add_profile_tab(&mut self, ctx: &egui::Context, profile_id: String, title: String) {
        let profile_id_for_tab = profile_id.clone();
        let profile_view = self.profile_view_by_id(&profile_id);
        let protocol = profile_view
            .as_ref()
            .map(|profile| profile.protocol.clone())
            .unwrap_or_default();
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
                self.status = format!("启动档案失败: {err}");
                log::error!("{}", self.status);
            }
        }
    }

    fn profile_view_by_id(&self, id: &str) -> Option<ProfileSessionView> {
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

    fn profile_name_by_id(&self, id: &str) -> String {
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

    fn save_profile_form(&mut self, form: ProfileForm) {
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
                self.status = format!("档案已保存: {id}");
                self.profile_form = None;
                if let Some(folder) = folder {
                    self.expanded_folders.insert(folder);
                }
            }
            Err(err) => {
                let mut form = form;
                form.error = format!("保存失败: {err}");
                self.profile_form = Some(form);
            }
        }
    }

    fn delete_profile_by_id(&mut self, id: String) {
        let profiles = self.profiles.clone();
        let wanted = id.clone();
        let result = self
            .rt
            .block_on(async move { profiles.lock().await.delete_session(&wanted) });
        match result {
            Ok(()) => {
                self.status = "档案已删除".to_string();
            }
            Err(err) => {
                self.status = format!("删除档案失败: {err}");
            }
        }
    }

    fn handle_profile_action(&mut self, ctx: &egui::Context, action: ProfileTreeAction) {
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

    fn open_sftp(&mut self) {
        let Some(tab) = self.tabs.get(self.active) else {
            self.status = "没有活动会话".to_string();
            return;
        };
        let session_id = tab.session_id.clone();
        let path = "/".to_string();
        self.sftp = Some(SftpPanel::new(session_id.clone(), path.clone()));
        self.spawn_sftp_job(SftpJob::Connect { session_id, path });
    }

    fn spawn_sftp_job(&self, job: SftpJob) {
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
                                message: format!("已创建目录 {dir}"),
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
                                            message: format!("刷新失败: {err}"),
                                        });
                                    }
                                }
                            }
                        }
                        Err(err) => {
                            let _ = tx.send(CoreEvent::SftpNotice {
                                session_id,
                                message: format!("新建目录失败: {err}"),
                            });
                        }
                    }
                }
                SftpJob::Rename { session_id, old, new, refresh_path } => {
                    match xtshell_core::sftp::rename(&sftp, &session_id, &old, &new).await {
                        Ok(()) => {
                            let _ = tx.send(CoreEvent::SftpNotice {
                                session_id: session_id.clone(),
                                message: format!("已重命名 {old} -> {new}"),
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
                                            message: format!("刷新失败: {err}"),
                                        });
                                    }
                                }
                            }
                        }
                        Err(err) => {
                            let _ = tx.send(CoreEvent::SftpNotice {
                                session_id,
                                message: format!("重命名失败: {err}"),
                            });
                        }
                    }
                }
                SftpJob::Remove { session_id, remote, is_dir, refresh_path } => {
                    match xtshell_core::sftp::remove(&sftp, &session_id, &remote, is_dir).await {
                        Ok(()) => {
                            let _ = tx.send(CoreEvent::SftpNotice {
                                session_id: session_id.clone(),
                                message: format!("已删除 {remote}"),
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
                                            message: format!("刷新失败: {err}"),
                                        });
                                    }
                                }
                            }
                        }
                        Err(err) => {
                            let _ = tx.send(CoreEvent::SftpNotice {
                                session_id,
                                message: format!("删除失败: {err}"),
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
                                message: format!("上传完成: done={done} skipped={skipped}"),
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
                                        message: format!("刷新失败: {err}"),
                                    });
                                }
                            }
                        }
                        Err(err) => {
                            let _ = tx.send(CoreEvent::SftpNotice {
                                session_id,
                                message: format!("上传失败: {err}"),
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
                                message: format!("下载完成: {n} 字节 -> {local}"),
                            });
                        }
                        Err(err) => {
                            let _ = tx.send(CoreEvent::SftpNotice {
                                session_id,
                                message: format!("下载失败: {err}"),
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

    fn handle_sftp_action(&mut self, action: SftpAction) {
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
                panel.path = path.clone();
                panel.status = "加载中…".to_string();
                Some(SftpJob::List {
                    session_id,
                    path,
                })
            }
            SftpAction::OpenDir(path) => {
                panel.path = path.clone();
                panel.status = "加载中…".to_string();
                Some(SftpJob::List {
                    session_id,
                    path,
                })
            }
            SftpAction::Mkdir(name) => {
                let name = name.trim().to_string();
                if name.is_empty() {
                    panel.status = "目录名不能为空".to_string();
                    None
                } else {
                    let dir = remote_join(&current_path, &name);
                    panel.status = format!("创建目录 {dir}…");
                    Some(SftpJob::Mkdir {
                        session_id,
                        dir,
                        refresh_path: current_path,
                    })
                }
            }
            SftpAction::Rename { old, new } => {
                panel.status = format!("重命名 {old}…");
                Some(SftpJob::Rename {
                    session_id,
                    old,
                    new,
                    refresh_path: current_path,
                })
            }
            SftpAction::Remove { remote, is_dir } => {
                panel.status = format!("删除 {remote}…");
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
                    panel.status = "本地路径不能为空".to_string();
                    None
                } else {
                    panel.status = format!("上传 {local}…");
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
                    panel.status = "远端/本地路径不能为空".to_string();
                    None
                } else {
                    panel.status = format!("下载 {remote}…");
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

    fn start_zmodem_receive(&mut self, session_id: &str, dir: &str) {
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

    fn start_zmodem_sender(&mut self, session_id: &str, paths_text: &str) {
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

    fn cancel_zmodem(&mut self, session_id: String) {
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

    fn resolve_zmodem_conflict(&mut self, temp: String, dest: String, choice: &'static str) {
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

    fn save_settings(&self) {
        let settings = AppSettings {
            theme: self.app_theme.clone(),
            font_family: self.defaults.font_family.clone(),
            font_size: self.defaults.font_size,
            encoding: self.defaults.encoding.clone(),
            color_scheme: self.defaults.color_scheme.clone(),
            local_shell: self.defaults.local_shell.clone(),
            local_shell_args: self.defaults.local_shell_args.clone(),
        };
        settings.save(&self.core.data_dir);
    }

    fn new_connect_form(&self, folder: Option<String>) -> ProfileForm {
        let mut form = ProfileForm::new_connect();
        form.folder = folder;
        form.shell = self.defaults.local_shell.clone();
        form.shell_args = self.defaults.local_shell_args.clone();
        form
    }

    fn active_tab_index(&self) -> Option<usize> {
        if self.tabs.is_empty() {
            None
        } else {
            Some(self.active.min(self.tabs.len() - 1))
        }
    }

    fn update_profile(
        &self,
        profile_id: &str,
        mutate: impl FnOnce(&mut SaveProfileRequest),
    ) -> Result<(), String> {
        let profiles = self.profiles.clone();
        let id = profile_id.to_string();
        self.rt.block_on(async move {
            let mut store = profiles.lock().await;
            let view = store
                .tree()
                .sessions
                .into_iter()
                .find(|profile| profile.id == id)
                .ok_or_else(|| "档案不存在".to_string())?;
            let mut req = ProfileForm::from_view(&view).to_request()?;
            mutate(&mut req);
            store
                .upsert_session(req)
                .map(|_| ())
                .map_err(|err| err.to_string())
        })
    }

    fn apply_font_dialog(&mut self, font_family: &str, font_size: u16) -> Result<(), String> {
        let Some(index) = self.active_tab_index() else {
            return Err("没有活动会话".to_string());
        };
        let profile_id = {
            let tab = &mut self.tabs[index];
            tab.font_family = Some(font_family.to_string());
            tab.font_size = Some(font_size);
            tab.profile_id.clone()
        };
        if let Some(profile_id) = profile_id {
            self.update_profile(&profile_id, |req| {
                let mut appearance = req.terminal_appearance.clone().unwrap_or_default();
                appearance.font_family = Some(font_family.to_string());
                appearance.font_size = Some(font_size);
                req.terminal_appearance = Some(appearance);
            })?;
        }
        Ok(())
    }

    fn apply_encoding_dialog(&mut self, encoding: &str) -> Result<(), String> {
        let Some(index) = self.active_tab_index() else {
            return Err("没有活动会话".to_string());
        };
        let profile_id = {
            let tab = &mut self.tabs[index];
            tab.set_encoding(encoding);
            tab.profile_id.clone()
        };
        if let Some(profile_id) = profile_id {
            let value = if encoding == "utf-8" {
                None
            } else {
                Some(encoding.to_string())
            };
            self.update_profile(&profile_id, |req| {
                req.encoding = value;
            })?;
        }
        Ok(())
    }

    fn apply_appearance_dialog(&mut self, color_scheme: &str) -> Result<(), String> {
        let Some(index) = self.active_tab_index() else {
            return Err("没有活动会话".to_string());
        };
        let profile_id = {
            let tab = &mut self.tabs[index];
            tab.color_scheme = Some(color_scheme.to_string());
            tab.profile_id.clone()
        };
        if let Some(profile_id) = profile_id {
            self.update_profile(&profile_id, |req| {
                let mut appearance = req.terminal_appearance.clone().unwrap_or_default();
                appearance.color_scheme = Some(color_scheme.to_string());
                req.terminal_appearance = Some(appearance);
            })?;
        }
        Ok(())
    }

    fn apply_defaults_dialog(&mut self, dialog: &DefaultsDialogState) -> Result<(), String> {
        let font_size = dialog
            .font_size
            .trim()
            .parse::<u16>()
            .unwrap_or(13)
            .clamp(8, 32);
        let shell = dialog.local_shell.trim().to_string();
        let shell_args = if shell.is_empty() {
            String::new()
        } else {
            dialog.local_shell_args.trim().to_string()
        };
        self.defaults = TerminalDefaults {
            font_family: dialog.font_family.clone(),
            font_size,
            encoding: dialog.encoding.clone(),
            color_scheme: dialog.color_scheme.clone(),
            local_shell: shell,
            local_shell_args: shell_args,
        };
        let encoding = self.defaults.encoding.clone();
        if let Some(index) = self.active_tab_index() {
            let profile_id = {
                let tab = &mut self.tabs[index];
                tab.set_encoding(&encoding);
                tab.profile_id.clone()
            };
            if let Some(profile_id) = profile_id {
                let appearance = TerminalAppearance {
                    font_family: Some(self.defaults.font_family.clone()),
                    font_size: Some(self.defaults.font_size),
                    encoding: Some(self.defaults.encoding.clone()),
                    color_scheme: Some(self.defaults.color_scheme.clone()),
                };
                self.update_profile(&profile_id, |req| {
                    req.terminal_appearance = Some(appearance);
                })?;
            }
        }
        self.save_settings();
        Ok(())
    }

    fn close_active_tab(&mut self) {
        if self.tabs.is_empty() {
            return;
        }
        let index = self.active.min(self.tabs.len() - 1);
        self.close_tab(index);
    }

    fn close_tab(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        let tab = self.tabs.remove(index);
        if index < self.active {
            self.active -= 1;
        } else if self.active >= self.tabs.len() {
            self.active = self.tabs.len().saturating_sub(1);
        }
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

    fn reconnect_active(&mut self, ctx: &egui::Context) {
        let Some(tab) = self.tabs.get(self.active) else {
            self.status = "没有活动会话".to_string();
            return;
        };
        if !tab.closed {
            self.status = "当前会话未断开".to_string();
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
                self.status = format!("重连失败: {err}");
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

    fn toggle_session_log(&mut self) {
        let Some(tab) = self.tabs.get(self.active) else {
            self.status = "没有活动会话".to_string();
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
                    self.status = format!("会话日志已保存: {path}");
                }
                Err(err) => self.status = format!("停止日志失败: {err}"),
            }
            return;
        }
        let default_name = format!("{}.txt", chrono::Local::now().format("%Y%m%d%H%M%S"));
        let Some(path) = rfd::FileDialog::new()
            .set_title("保存会话日志")
            .set_file_name(&default_name)
            .add_filter("文本日志", &["txt", "log"])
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
                self.status = format!("记录会话日志: {saved}");
            }
            Err(err) => self.status = format!("开始记录日志失败: {err}"),
        }
    }

    fn copy_selection(&mut self, ctx: &egui::Context) {
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        let text = tab.backend.selectable_content();
        if text.is_empty() {
            self.status = "没有选中内容".to_string();
            return;
        }
        ctx.copy_text(text);
        self.status.clear();
    }

    fn paste_clipboard(&mut self) {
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
            Err(err) => self.status = format!("读取剪贴板失败: {err}"),
        }
    }

    fn drain_events(&mut self) {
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
                        if let Some(tab) = self.tabs.iter_mut().find(|t| t.session_id == session_id) {
                            tab.closed = true;
                            tab.connected = false;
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
                CoreEvent::AuthFailed {
                    session_id,
                    profile_id,
                    message,
                } => {
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.session_id == session_id) {
                        tab.status = Some(format!("认证失败: {message}"));
                    }
                    if !profile_id.is_empty() {
                        let name = self.profile_name_by_id(&profile_id);
                        self.auth_retry = Some(AuthRetry {
                            profile_id,
                            name,
                            password: String::new(),
                            error: message,
                        });
                    }
                }
                CoreEvent::HostKeyPrompt(prompt) => {
                    if std::env::var("XTSHELL_AUTO_ACCEPT_HOSTKEY").is_ok() {
                        let resolved = self.core.host_key_gate.resolve(&prompt.session_id, true);
                        log::info!(
                            "auto-accept host key {}:{} -> resolved={resolved}",
                            prompt.host, prompt.port
                        );
                    } else {
                        self.hostkey_prompts.push(prompt);
                    }
                }
                CoreEvent::SftpEntries { session_id, path, entries, error } => {
                    if let Some(panel) = self.sftp.as_mut() {
                        if panel.session_id == session_id {
                            panel.path = path;
                            if let Some(error) = error {
                                panel.entries.clear();
                                panel.status = format!("SFTP 错误: {error}");
                            } else {
                                panel.entries = entries;
                                panel.status = "就绪".to_string();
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
                    let dir = self
                        .core
                        .data_dir
                        .join("downloads")
                        .to_string_lossy()
                        .into_owned();
                    self.zmodem_prompts.push(ZmodemPrompt::AskDir { session_id, dir });
                }
                CoreEvent::ZmodemAskFiles { session_id } => {
                    self.zmodem_prompts.push(ZmodemPrompt::AskFiles {
                        session_id,
                        paths: String::new(),
                    });
                }
                CoreEvent::ZmodemRequest { session_id } => {
                    self.zmodem_prompts.push(ZmodemPrompt::Request { session_id });
                }
                CoreEvent::ZmodemProgress { kind, name, done, total } => {
                    self.zmodem_status = format!("ZMODEM {kind}: {name} {done}/{total}");
                }
                CoreEvent::ZmodemConflict { session_id, temp, name, dest, size } => {
                    self.zmodem_status = format!("ZMODEM 冲突: {name}");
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
            }
        }
    }
}

impl eframe::App for XtShellApp {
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

        let has_active = !self.tabs.is_empty();
        let active_menu_protocol = self
            .tabs
            .get(self.active)
            .map(|tab| tab.protocol.clone())
            .unwrap_or_default();
        let is_ssh_active = active_menu_protocol == "ssh";
        let can_reconnect = self
            .tabs
            .get(self.active)
            .map(|tab| tab.closed)
            .unwrap_or(false);
        let active_log_path = self
            .tabs
            .get(self.active)
            .and_then(|tab| tab.log_path.clone());
        let mut app_action: Option<AppAction> = None;

        if ui.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, egui::Key::N)) {
            app_action = Some(AppAction::New);
        }

        egui::Panel::top("poc-menu").show(ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.menu_button("文件", |ui| {
                    if ui.button("新建").clicked() {
                        app_action = Some(AppAction::New);
                        ui.close();
                    }
                    let _ = ui.separator();
                    if ui.button("退出").clicked() {
                        app_action = Some(AppAction::Exit);
                        ui.close();
                    }
                });
                ui.menu_button("编辑", |ui| {
                    if ui
                        .add_enabled(has_active, egui::Button::new("复制"))
                        .clicked()
                    {
                        app_action = Some(AppAction::Copy);
                        ui.close();
                    }
                    if ui
                        .add_enabled(has_active, egui::Button::new("粘贴"))
                        .clicked()
                    {
                        app_action = Some(AppAction::Paste);
                        ui.close();
                    }
                });
                ui.menu_button("会话", |ui| {
                    if ui
                        .add_enabled(has_active, egui::Button::new("断开"))
                        .clicked()
                    {
                        app_action = Some(AppAction::Disconnect);
                        ui.close();
                    }
                    if ui
                        .add_enabled(can_reconnect, egui::Button::new("重连"))
                        .clicked()
                    {
                        app_action = Some(AppAction::Reconnect);
                        ui.close();
                    }
                    let log_label = if active_log_path.is_some() {
                        "停止日志"
                    } else {
                        "日志"
                    };
                    if ui
                        .add_enabled(has_active, egui::Button::new(log_label))
                        .clicked()
                    {
                        app_action = Some(AppAction::ToggleSessionLog);
                        ui.close();
                    }
                    let _ = ui.separator();
                    if ui
                        .add_enabled(has_active, egui::Button::new("字体"))
                        .clicked()
                    {
                        app_action = Some(AppAction::FontSettings);
                        ui.close();
                    }
                    if ui
                        .add_enabled(has_active, egui::Button::new("编码"))
                        .clicked()
                    {
                        app_action = Some(AppAction::EncodingSettings);
                        ui.close();
                    }
                    if ui
                        .add_enabled(has_active, egui::Button::new("配色"))
                        .clicked()
                    {
                        app_action = Some(AppAction::AppearanceSettings);
                        ui.close();
                    }
                });
                ui.menu_button("设置", |ui| {
                    ui.menu_button("主题", |ui| {
                        let dark = self.app_theme == "dark";
                        if ui.radio(dark, "深色").clicked() {
                            app_action = Some(AppAction::ThemeDark);
                            ui.close();
                        }
                        if ui.radio(!dark, "浅色").clicked() {
                            app_action = Some(AppAction::ThemeLight);
                            ui.close();
                        }
                    });
                    if ui.button("默认设置").clicked() {
                        app_action = Some(AppAction::DefaultSettings);
                        ui.close();
                    }
                });
                ui.menu_button("工具", |ui| {
                    if ui
                        .add_enabled(is_ssh_active, egui::Button::new("SFTP"))
                        .clicked()
                    {
                        app_action = Some(AppAction::Sftp);
                        ui.close();
                    }
                    if ui.button("MCP").clicked() {
                        app_action = Some(AppAction::Mcp);
                        ui.close();
                    }
                });
                ui.menu_button("帮助", |ui| {
                    if ui.button("关于").clicked() {
                        app_action = Some(AppAction::About);
                        ui.close();
                    }
                    if ui.button("日志").clicked() {
                        app_action = Some(AppAction::AppLog);
                        ui.close();
                    }
                });
            });
        });

        egui::Panel::top("poc-toolbar").show(ui, |ui| {
            ui.horizontal(|ui| {
                let icon = |ui: &mut egui::Ui,
                            glyph: &str,
                            tip: &str,
                            enabled: bool|
                 -> bool {
                    ui.add_enabled(
                        enabled,
                        egui::Button::new(egui::RichText::new(glyph).size(15.0))
                            .min_size(egui::vec2(30.0, 28.0)),
                    )
                    .on_hover_text(tip)
                    .clicked()
                };
                if icon(ui, "➕", "新建", true) {
                    app_action = Some(AppAction::New);
                }
                if icon(ui, "🔌", "断开", has_active) {
                    app_action = Some(AppAction::Disconnect);
                }
                if icon(ui, "🔄", "重连", can_reconnect) {
                    app_action = Some(AppAction::Reconnect);
                }
                ui.separator();
                if icon(ui, "A", "会话字体设置", has_active) {
                    app_action = Some(AppAction::FontSettings);
                }
                if icon(ui, "码", "输出编码（当前会话）", has_active) {
                    app_action = Some(AppAction::EncodingSettings);
                }
                ui.separator();
                if icon(ui, "📋", "复制选中内容", has_active) {
                    app_action = Some(AppAction::Copy);
                }
                if icon(ui, "📥", "粘贴", has_active) {
                    app_action = Some(AppAction::Paste);
                }
                ui.separator();
                if icon(ui, "📁", "连接 SFTP", is_ssh_active) {
                    app_action = Some(AppAction::Sftp);
                }
                if icon(ui, "🧩", "MCP 服务信息", true) {
                    app_action = Some(AppAction::Mcp);
                }
                ui.separator();
                let log_tip = match &active_log_path {
                    Some(path) => format!("停止记录\n{path}"),
                    None => "记录会话日志".to_string(),
                };
                if icon(ui, "📝", &log_tip, has_active) {
                    app_action = Some(AppAction::ToggleSessionLog);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if !self.status.is_empty() {
                        ui.colored_label(egui::Color32::from_rgb(255, 120, 120), &self.status);
                    }
                    if !self.zmodem_status.is_empty() {
                        ui.colored_label(egui::Color32::from_rgb(120, 200, 255), &self.zmodem_status);
                    }
                });
            });
        });

        if let Some(action) = app_action {
            match action {
                AppAction::New => {
                    self.profile_form = Some(self.new_connect_form(None));
                }
                AppAction::Exit => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                AppAction::Copy => self.copy_selection(&ctx),
                AppAction::Paste => self.paste_clipboard(),
                AppAction::Disconnect => self.close_active_tab(),
                AppAction::Reconnect => self.reconnect_active(&ctx),
                AppAction::FontSettings => {
                    if let Some(index) = self.active_tab_index() {
                        let tab = &self.tabs[index];
                        self.font_dialog = Some(FontDialogState {
                            font_family: tab
                                .font_family
                                .clone()
                                .unwrap_or_else(|| self.defaults.font_family.clone()),
                            font_size: tab
                                .font_size
                                .unwrap_or(self.defaults.font_size)
                                .to_string(),
                        });
                    }
                }
                AppAction::EncodingSettings => {
                    if let Some(index) = self.active_tab_index() {
                        self.encoding_dialog = Some(self.tabs[index].encoding.clone());
                    }
                }
                AppAction::AppearanceSettings => {
                    if let Some(index) = self.active_tab_index() {
                        self.appearance_dialog = Some(
                            self.tabs[index]
                                .color_scheme
                                .clone()
                                .unwrap_or_else(|| self.defaults.color_scheme.clone()),
                        );
                    }
                }
                AppAction::DefaultSettings => {
                    self.defaults_dialog = Some(DefaultsDialogState {
                        font_family: self.defaults.font_family.clone(),
                        font_size: self.defaults.font_size.to_string(),
                        encoding: self.defaults.encoding.clone(),
                        color_scheme: self.defaults.color_scheme.clone(),
                        local_shell: self.defaults.local_shell.clone(),
                        local_shell_args: self.defaults.local_shell_args.clone(),
                    });
                }
                AppAction::ThemeDark => {
                    self.app_theme = "dark".to_string();
                    ctx.set_visuals(egui::Visuals::dark());
                    self.save_settings();
                }
                AppAction::ThemeLight => {
                    self.app_theme = "light".to_string();
                    ctx.set_visuals(egui::Visuals::light());
                    self.save_settings();
                }
                AppAction::Sftp => {
                    if is_ssh_active {
                        self.sidebar_tab = SidebarTab::Sftp;
                        self.sidebar_collapsed = false;
                        let active_sid =
                            self.tabs.get(self.active).map(|tab| tab.session_id.clone());
                        let needs_open = match (&self.sftp, active_sid) {
                            (Some(panel), Some(sid)) => panel.session_id != sid,
                            _ => true,
                        };
                        if needs_open {
                            self.open_sftp();
                        }
                    } else {
                        self.status = "当前会话不支持 SFTP（仅 SSH）".to_string();
                    }
                }
                AppAction::Mcp => self.mcp_dialog = true,
                AppAction::About => self.about_dialog = true,
                AppAction::AppLog => self.log_dialog = true,
                AppAction::ToggleSessionLog => self.toggle_session_log(),
            }
        }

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
                    .show(&ctx, |ui| {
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
            self.handle_profile_action(&ctx, action);
        }

        let defaults_font = self.defaults.font_family.clone();
        let defaults_font_size = self.defaults.font_size;
        let defaults_color_scheme = self.defaults.color_scheme.clone();
        let loaded_terminal_fonts = self.loaded_terminal_fonts.clone();
        let mut select_tab: Option<usize> = None;
        let mut close_tab: Option<usize> = None;
        let mut focus_terminal = self.focus_terminal;
        self.focus_terminal = false;
        egui::CentralPanel::default().show(ui, |ui| {
            if self.tabs.is_empty() {
                ui.centered_and_justified(|ui| {
                    ui.label("⌨\n新建会话 (Ctrl+N)");
                });
                return;
            }
            ui.horizontal(|ui| {
                for (index, tab) in self.tabs.iter().enumerate() {
                    let (state_icon, state_color) = if tab.closed {
                        ("✗", egui::Color32::from_rgb(220, 90, 90))
                    } else if tab.connected {
                        ("✓", egui::Color32::from_rgb(80, 170, 100))
                    } else {
                        ("◌", ui.visuals().weak_text_color())
                    };
                    ui.colored_label(state_color, state_icon);
                    if ui.selectable_label(self.active == index, &tab.title).clicked() {
                        select_tab = Some(index);
                    }
                    if ui.small_button("✕").on_hover_text("关闭").clicked() {
                        close_tab = Some(index);
                    }
                    ui.separator();
                }
            });
            ui.separator();
            let active = self.active.min(self.tabs.len() - 1);
            if let Some(tab) = self.tabs.get_mut(active) {
                let family_value = tab.font_family.as_deref().unwrap_or(&defaults_font);
                let family = terminal_font_family(family_value, &loaded_terminal_fonts);
                let font_size = tab.font_size.unwrap_or(defaults_font_size);
                let font = TerminalFont::new(FontSettings {
                    font_type: egui::FontId::new(font_size as f32, family),
                });
                let scheme = tab
                    .color_scheme
                    .as_deref()
                    .unwrap_or(&defaults_color_scheme);
                let theme = terminal_theme_for(scheme);
                let terminal = TerminalView::new(ui, &mut tab.backend)
                    .set_focus(false)
                    .set_font(font)
                    .set_theme(theme);
                let response = ui.add(terminal);
                if response.clicked() || focus_terminal {
                    response.request_focus();
                    focus_terminal = false;
                }
                tab.resize_if_needed(&req_tx);
            }
        });
        if let Some(index) = select_tab {
            self.active = index;
            self.focus_terminal = true;
        }
        if let Some(index) = close_tab {
            self.close_tab(index);
        }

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

        let active_profile_id = self
            .tabs
            .get(self.active)
            .and_then(|tab| tab.profile_id.clone());
        if let Some(mut dialog) = self.font_dialog.take() {
            let mut open = true;
            let mut save = false;
            let can_save = active_profile_id.is_some();
            egui::Window::new("会话字体设置")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .show(&ctx, |ui| {
                    egui::Grid::new("poc-font-dialog-grid")
                        .num_columns(2)
                        .spacing([8.0, 6.0])
                        .show(ui, |ui| {
                            ui.label("字体族");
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
                            ui.label("字号");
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
                    ui.label("只对当前会话生效。");
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(
                                can_save,
                                egui::Button::new("保存")
                                    .fill(ui.visuals().selection.bg_fill),
                            )
                            .clicked()
                        {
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
            egui::Window::new("输出编码")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .show(&ctx, |ui| {
                    if let Some(target) = &target {
                        ui.label(format!("作用于当前会话：{target}"));
                        egui::Grid::new("poc-encoding-dialog-grid")
                            .num_columns(2)
                            .spacing([8.0, 6.0])
                            .show(ui, |ui| {
                                ui.label("编码");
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
                        ui.label("当前没有激活会话");
                    }
                    ui.horizontal(|ui| {
                        if ui.button("取消").clicked() {
                            cancel = true;
                        }
                        if ui
                            .add_enabled(
                                target.is_some(),
                                egui::Button::new("确定")
                                    .fill(ui.visuals().selection.bg_fill),
                            )
                            .clicked()
                        {
                            apply = true;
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
            egui::Window::new("会话配色")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .show(&ctx, |ui| {
                    egui::Grid::new("poc-appearance-dialog-grid")
                        .num_columns(2)
                        .spacing([8.0, 6.0])
                        .show(ui, |ui| {
                            ui.label("颜色");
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
                                            label,
                                        );
                                    }
                                });
                            ui.end_row();
                        });
                    ui.label("只对当前终端生效，不影响窗口颜色。");
                    ui.horizontal(|ui| {
                        if ui.button("取消").clicked() {
                            cancel = true;
                        }
                        if ui
                            .add_enabled(
                                can_save,
                                egui::Button::new("保存")
                                    .fill(ui.visuals().selection.bg_fill),
                            )
                            .clicked()
                        {
                            save = true;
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
            egui::Window::new("默认设置")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .show(&ctx, |ui| {
                    egui::Grid::new("poc-defaults-dialog-grid")
                        .num_columns(2)
                        .spacing([8.0, 6.0])
                        .show(ui, |ui| {
                            ui.label("字体");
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
                            ui.label("字号");
                            ui.add(
                                egui::TextEdit::singleline(&mut dialog.font_size)
                                    .desired_width(80.0),
                            );
                            ui.end_row();
                            ui.label("编码");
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
                            ui.label("外观");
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
                                            label,
                                        );
                                    }
                                });
                            ui.end_row();
                            ui.label("Shell");
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut dialog.local_shell)
                                        .hint_text("留空使用系统默认"),
                                );
                                if ui.button("浏览…").clicked() {
                                    if let Some(path) = rfd::FileDialog::new().pick_file() {
                                        dialog.local_shell =
                                            path.to_string_lossy().into_owned();
                                    }
                                }
                                if ui.button("清除").clicked() {
                                    dialog.local_shell.clear();
                                }
                            });
                            ui.end_row();
                            ui.label("参数");
                            let args_enabled = !dialog.local_shell.trim().is_empty();
                            ui.add_enabled(
                                args_enabled,
                                egui::TextEdit::singleline(&mut dialog.local_shell_args)
                                    .hint_text("如 -NoLogo"),
                            );
                            ui.end_row();
                        });
                    ui.horizontal(|ui| {
                        if ui.button("取消").clicked() {
                            cancel = true;
                        }
                        if ui
                            .add(
                                egui::Button::new("保存")
                                    .fill(ui.visuals().selection.bg_fill),
                            )
                            .clicked()
                        {
                            save = true;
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
            egui::Window::new("关于")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .show(&ctx, |ui| {
                    egui::Grid::new("poc-about-grid")
                        .num_columns(2)
                        .spacing([12.0, 6.0])
                        .show(ui, |ui| {
                            ui.label("版本");
                            ui.label(concat!(env!("CARGO_PKG_VERSION"), " (egui)"));
                            ui.end_row();
                            ui.label("作者");
                            ui.label("rayner");
                            ui.end_row();
                            ui.label("邮箱");
                            ui.label("rayner.luo@qq.com");
                            ui.end_row();
                            ui.label("项目");
                            ui.hyperlink_to(
                                "https://github.com/rayner-luo/xtshell",
                                "https://github.com/rayner-luo/xtshell",
                            );
                            ui.end_row();
                        });
                    ui.horizontal(|ui| {
                        if ui
                            .add(
                                egui::Button::new("关闭")
                                    .fill(ui.visuals().selection.bg_fill),
                            )
                            .clicked()
                        {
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
            let mcp_url = format!("http://127.0.0.1:{}/mcp", self.mcp_port);
            let mcp_config = format!(
                r#"{{"xtshell":{{"type":"http","url":"{mcp_url}"}}}}"#
            );
            let mcp_ready = self.mcp_ready.load(Ordering::SeqCst);
            egui::Window::new("MCP 服务")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .show(&ctx, |ui| {
                    egui::Grid::new("poc-mcp-grid")
                        .num_columns(2)
                        .spacing([12.0, 6.0])
                        .show(ui, |ui| {
                            ui.label("名称");
                            ui.label("xtshell-mcp");
                            ui.end_row();
                            ui.label("类型");
                            ui.label("Streamable HTTP");
                            ui.end_row();
                            ui.label("URL");
                            ui.label(&mcp_url);
                            ui.end_row();
                            ui.label("状态");
                            if mcp_ready {
                                ui.colored_label(
                                    egui::Color32::from_rgb(80, 170, 100),
                                    "监听中",
                                );
                            } else {
                                ui.colored_label(
                                    egui::Color32::from_rgb(200, 120, 60),
                                    "未启动（端口可能被占用，见应用日志）",
                                );
                            }
                            ui.end_row();
                        });
                    ui.label("外部 agent 可通过此地址连接本地 MCP 服务");
                    ui.horizontal(|ui| {
                        if ui.button("复制 URL").clicked() {
                            ctx.copy_text(mcp_url.clone());
                            self.status = "已复制 MCP URL".to_string();
                        }
                        if ui.button("复制配置").clicked() {
                            ctx.copy_text(mcp_config.clone());
                            self.status = "已复制 MCP 配置".to_string();
                        }
                        if ui
                            .add(
                                egui::Button::new("关闭")
                                    .fill(ui.visuals().selection.bg_fill),
                            )
                            .clicked()
                        {
                            should_close = true;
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
            egui::Window::new("启动日志")
                .collapsible(false)
                .resizable(true)
                .default_width(600.0)
                .open(&mut open)
                .show(&ctx, |ui| {
                    ui.label(
                        path.map(|path| path.to_string_lossy().into_owned())
                            .unwrap_or_else(|| "（日志文件未初始化）".to_string()),
                    );
                    ui.separator();
                    egui::ScrollArea::vertical()
                        .id_salt("poc-app-log")
                        .max_height(300.0)
                        .show(ui, |ui| {
                            if lines.is_empty() {
                                ui.label("暂无日志");
                            }
                            for line in &lines {
                                ui.label(line);
                            }
                        });
                    ui.horizontal(|ui| {
                        if ui.button("刷新").clicked() {
                            ctx.request_repaint();
                        }
                        if ui.button("清空").clicked() {
                            xtshell_core::applog::clear();
                        }
                        if ui
                            .add(
                                egui::Button::new("关闭")
                                    .fill(ui.visuals().selection.bg_fill),
                            )
                            .clicked()
                        {
                            should_close = true;
                        }
                    });
                });
            if !open || should_close {
                self.log_dialog = false;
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

        if let Some(mut form) = self.profile_form.take() {
            let mut open = true;
            let mut save = false;
            let mut cancel = false;
            let title = if form.id.is_some() {
                "编辑会话"
            } else if form.connect {
                "新建会话"
            } else {
                "新建档案"
            };
            egui::Window::new(title)
                .collapsible(false)
                .resizable(true)
                .open(&mut open)
                .show(&ctx, |ui| {
                    ui.horizontal(|ui| {
                        for (key, label, enabled) in [
                            ("general", "常规", true),
                            ("terminal", "终端", true),
                            ("forward", "转发", form.protocol == "ssh"),
                        ] {
                            ui.add_enabled_ui(enabled, |ui| {
                                if ui.selectable_label(form.active_tab == key, label).clicked() {
                                    form.active_tab = key.to_string();
                                }
                            });
                        }
                    });
                    ui.separator();
                    match form.active_tab.as_str() {
                        "terminal" => {
                            egui::Grid::new("profile-terminal-grid")
                                .num_columns(2)
                                .spacing([8.0, 6.0])
                                .show(ui, |ui| {
                                    ui.label("编码");
                                    egui::ComboBox::from_id_salt("profile-encoding")
                                        .selected_text(option_label(
                                            ENCODING_OPTIONS.as_slice(),
                                            &form.encoding,
                                        ))
                                        .width(140.0)
                                        .show_ui(ui, |ui| {
                                            for (value, label) in ENCODING_OPTIONS {
                                                ui.selectable_value(
                                                    &mut form.encoding,
                                                    value.to_string(),
                                                    label,
                                                );
                                            }
                                        });
                                    ui.end_row();
                                    ui.label("字体");
                                    egui::ComboBox::from_id_salt("profile-font")
                                        .selected_text(option_label(
                                            FONT_OPTIONS.as_slice(),
                                            &form.font_family,
                                        ))
                                        .width(280.0)
                                        .show_ui(ui, |ui| {
                                            for (value, label) in FONT_OPTIONS {
                                                ui.selectable_value(
                                                    &mut form.font_family,
                                                    value.to_string(),
                                                    label,
                                                );
                                            }
                                        });
                                    ui.end_row();
                                    ui.label("字号");
                                    ui.add(
                                        egui::TextEdit::singleline(&mut form.font_size)
                                            .desired_width(80.0),
                                    );
                                    ui.end_row();
                                    ui.label("配色");
                                    egui::ComboBox::from_id_salt("profile-color")
                                        .selected_text(option_label(
                                            COLOR_SCHEME_OPTIONS.as_slice(),
                                            &form.color_scheme,
                                        ))
                                        .width(170.0)
                                        .show_ui(ui, |ui| {
                                            for (value, label) in COLOR_SCHEME_OPTIONS {
                                                ui.selectable_value(
                                                    &mut form.color_scheme,
                                                    value.to_string(),
                                                    label,
                                                );
                                            }
                                        });
                                    ui.end_row();
                                });
                            ui.label("以上设置仅对本会话生效，未修改时沿用全局设置。");
                        }
                        "forward" if form.protocol == "ssh" => {
                            ui.horizontal(|ui| {
                                ui.checkbox(&mut form.socks5_enabled, "SOCKS5 代理");
                                ui.label("127.0.0.1");
                                ui.label(":");
                                ui.add_enabled(
                                    form.socks5_enabled,
                                    egui::TextEdit::singleline(&mut form.socks5_port)
                                        .desired_width(70.0),
                                );
                            });
                            ui.separator();
                            ui.horizontal(|ui| {
                                ui.strong("本地端口转发");
                                if ui.button("+ 添加").clicked() {
                                    form.forwards.push(ForwardForm {
                                        local_addr: String::new(),
                                        local_port: String::new(),
                                        remote_addr: String::new(),
                                        remote_port: String::new(),
                                    });
                                }
                            });
                            if form.forwards.is_empty() {
                                ui.label(
                                    "暂无转发规则。添加后连接时会在本地监听，并经本会话转发到远端。",
                                );
                            } else {
                                let mut remove: Option<usize> = None;
                                egui::Grid::new("profile-forward-grid")
                                    .num_columns(5)
                                    .spacing([6.0, 4.0])
                                    .show(ui, |ui| {
                                        ui.label("本地地址");
                                        ui.label("本地端口");
                                        ui.label("远端地址");
                                        ui.label("远端端口");
                                        ui.label("");
                                        ui.end_row();
                                        for (index, forward) in form.forwards.iter_mut().enumerate() {
                                            ui.add(
                                                egui::TextEdit::singleline(&mut forward.local_addr)
                                                    .hint_text("127.0.0.1")
                                                    .desired_width(100.0),
                                            );
                                            ui.add(
                                                egui::TextEdit::singleline(&mut forward.local_port)
                                                    .desired_width(55.0),
                                            );
                                            ui.add(
                                                egui::TextEdit::singleline(&mut forward.remote_addr)
                                                    .hint_text("127.0.0.1")
                                                    .desired_width(100.0),
                                            );
                                            ui.add(
                                                egui::TextEdit::singleline(&mut forward.remote_port)
                                                    .desired_width(55.0),
                                            );
                                            if ui
                                                .button("✕")
                                                .on_hover_text("删除")
                                                .clicked()
                                            {
                                                remove = Some(index);
                                            }
                                            ui.end_row();
                                        }
                                    });
                                if let Some(index) = remove {
                                    form.forwards.remove(index);
                                }
                            }
                            ui.label(
                                "例：本地 127.0.0.1:8080 → 远端 127.0.0.1:80，本机访问 127.0.0.1:8080 即等价于在服务器上访问 80 端口。",
                            );
                        }
                        _ => {
                            egui::Grid::new("profile-general-grid")
                                .num_columns(2)
                                .spacing([8.0, 6.0])
                                .show(ui, |ui| {
                                    ui.label("协议");
                                    egui::ComboBox::from_id_salt("profile-protocol")
                                        .selected_text(match form.protocol.as_str() {
                                            "ssh" => "SSH",
                                            "telnet" => "Telnet",
                                            "serial" => "Serial",
                                            "local" => "Local",
                                            other => other,
                                        })
                                        .width(160.0)
                                        .show_ui(ui, |ui| {
                                            for (value, label) in [
                                                ("ssh", "SSH"),
                                                ("telnet", "Telnet"),
                                                ("serial", "Serial"),
                                                ("local", "Local"),
                                            ] {
                                                ui.selectable_value(
                                                    &mut form.protocol,
                                                    value.to_string(),
                                                    label,
                                                );
                                            }
                                        });
                                    ui.end_row();
                                    match form.protocol.as_str() {
                                        "ssh" | "telnet" => {
                                            ui.label("主机");
                                            ui.add(
                                                egui::TextEdit::singleline(&mut form.host)
                                                    .hint_text("example.com"),
                                            );
                                            ui.end_row();
                                            ui.label("端口");
                                            ui.add(
                                                egui::TextEdit::singleline(&mut form.port)
                                                    .desired_width(80.0),
                                            );
                                            ui.end_row();
                                            if form.protocol == "telnet" {
                                                ui.label("账号");
                                                ui.add(
                                                    egui::TextEdit::singleline(&mut form.username)
                                                        .hint_text("root"),
                                                );
                                                ui.end_row();
                                                ui.label("密码");
                                                ui.add(
                                                    egui::TextEdit::singleline(
                                                        &mut form.password,
                                                    )
                                                    .password(true),
                                                );
                                                ui.end_row();
                                            } else {
                                                ui.label("用户名");
                                                ui.add(
                                                    egui::TextEdit::singleline(&mut form.username)
                                                        .hint_text("root"),
                                                );
                                                ui.end_row();
                                                ui.label("认证方式");
                                                ui.horizontal(|ui| {
                                                    if ui
                                                        .selectable_label(
                                                            form.auth_mode == "password",
                                                            "密码",
                                                        )
                                                        .clicked()
                                                    {
                                                        form.auth_mode =
                                                            "password".to_string();
                                                    }
                                                    if ui
                                                        .selectable_label(
                                                            form.auth_mode == "key",
                                                            "私钥",
                                                        )
                                                        .clicked()
                                                    {
                                                        form.auth_mode = "key".to_string();
                                                    }
                                                });
                                                ui.end_row();
                                                if form.auth_mode == "key" {
                                                    ui.label("私钥路径");
                                                    ui.add(
                                                        egui::TextEdit::singleline(
                                                            &mut form.private_key,
                                                        )
                                                        .hint_text(
                                                            "C:\\Users\\you\\.ssh\\id_rsa",
                                                        ),
                                                    );
                                                    ui.end_row();
                                                    ui.label("私钥口令");
                                                    ui.add(
                                                        egui::TextEdit::singleline(
                                                            &mut form.passphrase,
                                                        )
                                                        .password(true),
                                                    );
                                                    ui.end_row();
                                                } else {
                                                    ui.label("密码");
                                                    ui.add(
                                                        egui::TextEdit::singleline(
                                                            &mut form.password,
                                                        )
                                                        .password(true),
                                                    );
                                                    ui.end_row();
                                                }
                                            }
                                        }
                                        "serial" => {
                                            if !form.serial_ports_loaded {
                                                form.refresh_serial_ports();
                                            }
                                            ui.label("串口");
                                            ui.horizontal(|ui| {
                                                let ports = form.serial_ports.clone();
                                                let selected = if form.serial_port.is_empty() {
                                                    "未检测到串口".to_string()
                                                } else if let Some((_, kind)) = ports
                                                    .iter()
                                                    .find(|(path, _)| path == &form.serial_port)
                                                {
                                                    format!("{}（{}）", form.serial_port, kind)
                                                } else {
                                                    form.serial_port.clone()
                                                };
                                                egui::ComboBox::from_id_salt(
                                                    "profile-serial-port",
                                                )
                                                .selected_text(selected)
                                                .width(220.0)
                                                .show_ui(ui, |ui| {
                                                    if ports.is_empty() {
                                                        ui.label("未检测到串口");
                                                    }
                                                    for (path, kind) in &ports {
                                                        ui.selectable_value(
                                                            &mut form.serial_port,
                                                            path.clone(),
                                                            format!("{path}（{kind}）"),
                                                        );
                                                    }
                                                });
                                                if ui
                                                    .small_button("⟳")
                                                    .on_hover_text("重新查询串口")
                                                    .clicked()
                                                {
                                                    form.serial_ports_loaded = false;
                                                }
                                            });
                                            ui.end_row();
                                            ui.label("波特率");
                                            let baud = form
                                                .baud_rate
                                                .trim()
                                                .parse::<u32>()
                                                .unwrap_or(9600);
                                            egui::ComboBox::from_id_salt("profile-baud")
                                                .selected_text(baud.to_string())
                                                .width(120.0)
                                                .show_ui(ui, |ui| {
                                                    for value in BAUD_OPTIONS {
                                                        ui.selectable_value(
                                                            &mut form.baud_rate,
                                                            value.to_string(),
                                                            value.to_string(),
                                                        );
                                                    }
                                                    if !BAUD_OPTIONS.contains(&baud) {
                                                        ui.selectable_value(
                                                            &mut form.baud_rate,
                                                            baud.to_string(),
                                                            baud.to_string(),
                                                        );
                                                    }
                                                });
                                            ui.end_row();
                                            ui.label("数据位");
                                            let data_bits = form
                                                .data_bits
                                                .trim()
                                                .parse::<u8>()
                                                .unwrap_or(8);
                                            egui::ComboBox::from_id_salt("profile-data-bits")
                                                .selected_text(data_bits.to_string())
                                                .width(100.0)
                                                .show_ui(ui, |ui| {
                                                    for value in DATA_BITS_OPTIONS {
                                                        ui.selectable_value(
                                                            &mut form.data_bits,
                                                            value.to_string(),
                                                            value.to_string(),
                                                        );
                                                    }
                                                });
                                            ui.end_row();
                                            ui.label("停止位");
                                            let stop_bits = form
                                                .stop_bits
                                                .trim()
                                                .parse::<u8>()
                                                .unwrap_or(1);
                                            egui::ComboBox::from_id_salt("profile-stop-bits")
                                                .selected_text(stop_bits.to_string())
                                                .width(100.0)
                                                .show_ui(ui, |ui| {
                                                    for value in STOP_BITS_OPTIONS {
                                                        ui.selectable_value(
                                                            &mut form.stop_bits,
                                                            value.to_string(),
                                                            value.to_string(),
                                                        );
                                                    }
                                                });
                                            ui.end_row();
                                            ui.label("校验位");
                                            egui::ComboBox::from_id_salt("profile-parity")
                                                .selected_text(form.parity.clone())
                                                .width(180.0)
                                                .show_ui(ui, |ui| {
                                                    for (value, label, enabled) in PARITY_OPTIONS
                                                    {
                                                        ui.add_enabled_ui(enabled, |ui| {
                                                            if ui
                                                                .selectable_label(
                                                                    form.parity == value,
                                                                    label,
                                                                )
                                                                .clicked()
                                                            {
                                                                form.parity =
                                                                    value.to_string();
                                                            }
                                                        });
                                                    }
                                                });
                                            ui.end_row();
                                        }
                                        "local" => {
                                            ui.label("Shell");
                                            ui.horizontal(|ui| {
                                                ui.add(
                                                    egui::TextEdit::singleline(&mut form.shell)
                                                        .hint_text(
                                                            "留空使用系统默认（cmd.exe / $SHELL）",
                                                        ),
                                                );
                                                if ui
                                                    .button("浏览…")
                                                    .on_hover_text("选择 Shell 程序")
                                                    .clicked()
                                                {
                                                    if let Some(path) =
                                                        rfd::FileDialog::new().pick_file()
                                                    {
                                                        form.shell = path
                                                            .to_string_lossy()
                                                            .into_owned();
                                                    }
                                                }
                                                if ui
                                                    .button("清除")
                                                    .on_hover_text("清除，使用系统默认")
                                                    .clicked()
                                                {
                                                    form.shell.clear();
                                                }
                                            });
                                            ui.end_row();
                                            ui.label("参数");
                                            let args_enabled =
                                                !form.shell.trim().is_empty();
                                            ui.add_enabled(
                                                args_enabled,
                                                egui::TextEdit::singleline(
                                                    &mut form.shell_args,
                                                )
                                                .hint_text("如 -NoLogo"),
                                            );
                                            ui.end_row();
                                        }
                                        _ => {}
                                    }
                                    let name_placeholder = if form.protocol == "local" {
                                        "自动使用 Shell 名".to_string()
                                    } else if form.protocol == "serial" {
                                        "自动使用串口名".to_string()
                                    } else if form.host.trim().is_empty() {
                                        "自动使用主机名".to_string()
                                    } else {
                                        form.host.trim().to_string()
                                    };
                                    ui.label("会话名称");
                                    ui.add(
                                        egui::TextEdit::singleline(&mut form.name)
                                            .hint_text(name_placeholder),
                                    );
                                    ui.end_row();
                                    if form.protocol == "ssh" || form.protocol == "telnet" {
                                        let remember_label =
                                            if form.id.is_some() && form.has_stored_password {
                                                "已记住密码（留空密码框则保留原密码）"
                                            } else {
                                                "加密保存密码/私钥口令（默认不记住）"
                                            };
                                        ui.label("记住密码");
                                        ui.checkbox(&mut form.remember_password, remember_label);
                                        ui.end_row();
                                    }
                                });
                        }
                    }
                    if !form.error.is_empty() {
                        ui.colored_label(egui::Color32::from_rgb(255, 120, 120), &form.error);
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("取消").clicked() {
                            cancel = true;
                        }
                        let submit_label = if form.connect { "连接" } else { "保存" };
                        if ui
                            .add(
                                egui::Button::new(submit_label)
                                    .fill(ui.visuals().selection.bg_fill),
                            )
                            .clicked()
                        {
                            save = true;
                        }
                    });
                });
            if save {
                if form.connect {
                    self.submit_connect_form(&ctx, form);
                } else {
                    self.save_profile_form(form);
                }
            } else if open && !cancel {
                self.profile_form = Some(form);
            }
        }

        if let Some(mut retry) = self.auth_retry.take() {
            let mut open = true;
            let mut submit = false;
            let mut cancel = false;
            egui::Window::new("SSH 认证失败")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .show(&ctx, |ui| {
                    ui.label(format!("档案「{}」认证失败。", retry.name));
                    if !retry.error.is_empty() {
                        ui.colored_label(egui::Color32::from_rgb(255, 170, 80), &retry.error);
                    }
                    ui.horizontal(|ui| {
                        ui.label("新密码");
                        ui.add(
                            egui::TextEdit::singleline(&mut retry.password).password(true),
                        );
                    });
                    ui.horizontal(|ui| {
                        if ui.button("重试").clicked() {
                            submit = true;
                        }
                        if ui.button("取消").clicked() {
                            cancel = true;
                        }
                    });
                });
            if submit {
                if retry.password.is_empty() {
                    retry.error = "请输入密码".to_string();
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
                            let title = format!("SSH 档案 {}", retry.name);
                            self.push_tab(&ctx, session_id, title, "ssh");
                            if let Some(view) = self.profile_view_by_id(&retry.profile_id) {
                                if let Some(tab) = self.tabs.last_mut() {
                                    tab.profile_id = Some(retry.profile_id.clone());
                                    tab.apply_profile_view(&view);
                                }
                            }
                            self.status.clear();
                        }
                        Err(err) => {
                            retry.error = format!("重试失败: {err}");
                            retry.password.clear();
                            self.auth_retry = Some(retry);
                        }
                    }
                }
            } else if open && !cancel {
                self.auth_retry = Some(retry);
            }
        }

        if !self.zmodem_prompts.is_empty() {
            let mut prompt = self.zmodem_prompts.remove(0);
            let mut open = true;
            let mut action: Option<ZmodemUiAction> = None;
            egui::Window::new("ZMODEM")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .show(&ctx, |ui| match &mut prompt {
                    ZmodemPrompt::AskDir { dir, .. } => {
                        ui.label("远端正在发送文件（sz）。选择保存目录：");
                        ui.text_edit_singleline(dir);
                        ui.horizontal(|ui| {
                            if ui.button("开始接收").clicked() {
                                action = Some(ZmodemUiAction::AcceptDir);
                            }
                            if ui.button("取消").clicked() {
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
                        ui.horizontal(|ui| {
                            if ui.button("开始发送").clicked() {
                                action = Some(ZmodemUiAction::AcceptFiles);
                            }
                            if ui.button("取消").clicked() {
                                action = Some(ZmodemUiAction::Cancel);
                            }
                        });
                    }
                    ZmodemPrompt::Request { .. } => {
                        ui.label("检测到 ZMODEM 会话，方向未知。");
                        ui.horizontal(|ui| {
                            if ui.button("接收（选择目录）").clicked() {
                                action = Some(ZmodemUiAction::ChooseDir);
                            }
                            if ui.button("发送（选择文件）").clicked() {
                                action = Some(ZmodemUiAction::ChooseFiles);
                            }
                            if ui.button("取消").clicked() {
                                action = Some(ZmodemUiAction::Cancel);
                            }
                        });
                    }
                    ZmodemPrompt::Conflict { name, dest, size, .. } => {
                        ui.label(format!("接收文件冲突: {name}（{size} 字节）"));
                        ui.label(format!("目标: {dest}"));
                        ui.horizontal(|ui| {
                            if ui.button("覆盖").clicked() {
                                action = Some(ZmodemUiAction::Conflict("overwrite"));
                            }
                            if ui.button("重命名").clicked() {
                                action = Some(ZmodemUiAction::Conflict("rename"));
                            }
                            if ui.button("跳过").clicked() {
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

fn show_sftp_panel_ui(
    ui: &mut egui::Ui,
    panel: &mut SftpPanel,
) -> (Option<SftpAction>, Option<SftpInputDialog>) {
    let mut sftp_action: Option<SftpAction> = None;
    let mut sftp_input_request: Option<SftpInputDialog> = None;
    macro_rules! sftp_dir_menu {
        ($ui:expr, $action:ident, $request:ident) => {{
            let ui = $ui;
            if ui.button("上传文件…").clicked() {
                if let Some(local) = rfd::FileDialog::new().pick_file() {
                    $action = Some(SftpAction::Upload {
                        local: local.to_string_lossy().into_owned(),
                        overwrite: true,
                    });
                }
                ui.close();
            }
            if ui.button("新建目录").clicked() {
                $request = Some(SftpInputDialog {
                    title: "新建目录".to_string(),
                    message: "目录名：".to_string(),
                    value: String::new(),
                    kind: SftpInputKind::Mkdir,
                    error: String::new(),
                    focus_pending: true,
                });
                ui.close();
            }
        }};
    }
    ui.horizontal(|ui| {
        ui.strong("SFTP");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.small_button("关闭 SFTP").clicked() {
                sftp_action = Some(SftpAction::Close);
            }
        });
    });
    let path_label = format!("\u{200E}{}", panel.path);
    let path_response = ui.add(
        egui::Label::new(
            egui::RichText::new(path_label).color(ui.visuals().weak_text_color()),
        )
        .sense(egui::Sense::click())
        .truncate(),
    );
    path_response.context_menu(|ui| {
        sftp_dir_menu!(ui, sftp_action, sftp_input_request);
    });
    if !panel.status.is_empty() {
        ui.colored_label(egui::Color32::from_rgb(255, 170, 80), &panel.status);
    }
    if !panel.progress.is_empty() {
        ui.label(&panel.progress);
    }
    ui.separator();
    egui::ScrollArea::vertical()
        .id_salt("poc-sftp-list")
        .max_height(300.0)
        .show(ui, |ui| {
            let path = panel.path.clone();
            if path != "/" {
                let parent = ui.selectable_label(false, "📁 ..");
                if parent.double_clicked() {
                    sftp_action = Some(SftpAction::Up);
                }
            }
            for entry in &panel.entries {
                let remote = remote_join(&path, &entry.name);
                let icon = if entry.is_dir { "📁" } else { "📄" };
                ui.horizontal(|ui| {
                    let name_response =
                        ui.selectable_label(false, format!("{icon} {}", entry.name));
                    if name_response.double_clicked() && entry.is_dir {
                        sftp_action = Some(SftpAction::OpenDir(remote.clone()));
                    }
                    name_response.context_menu(|ui| {
                        if !entry.is_dir && ui.button("下载").clicked() {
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
                        if ui.button("重命名").clicked() {
                            sftp_input_request = Some(SftpInputDialog {
                                title: "重命名".to_string(),
                                message: "新名称：".to_string(),
                                value: entry.name.clone(),
                                kind: SftpInputKind::Rename {
                                    remote: remote.clone(),
                                },
                                error: String::new(),
                                focus_pending: true,
                            });
                            ui.close();
                        }
                        if ui.button("删除").clicked() {
                            sftp_action = Some(SftpAction::Remove {
                                remote: remote.clone(),
                                is_dir: entry.is_dir,
                            });
                            ui.close();
                        }
                    });
                    ui.with_layout(
                        egui::Layout::right_to_left(egui::Align::Center),
                        |ui| {
                            let size = if entry.is_dir {
                                String::new()
                            } else {
                                format_size(entry.size)
                            };
                            let size_response =
                                ui.add(egui::Label::new(size).sense(egui::Sense::click()));
                            size_response.context_menu(|ui| {
                                sftp_dir_menu!(ui, sftp_action, sftp_input_request);
                            });
                        },
                    );
                });
            }
            if panel.entries.is_empty() {
                ui.label("空目录");
            }
        });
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

fn remote_join(dir: &str, name: &str) -> String {
    if dir.ends_with('/') {
        format!("{dir}{name}")
    } else {
        format!("{dir}/{name}")
    }
}

fn parent_remote_path(path: &str) -> String {
    let trimmed = path.trim_end_matches('/');
    if trimmed.is_empty() {
        return "/".to_string();
    }
    match trimmed.rfind('/') {
        Some(0) | None => "/".to_string(),
        Some(index) => trimmed[..index].to_string(),
    }
}

fn app_data_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("XTSHELL_DATA_DIR") {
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
    base.unwrap_or_else(std::env::temp_dir).join("com.rayner.xtshell")
}

fn install_fonts(ctx: &egui::Context) -> HashSet<String> {
    let mut fonts = egui::FontDefinitions::default();
    let mut loaded = HashSet::new();
    let mut cjk_key: Option<String> = None;

    let mut cjk_candidates: Vec<String> = Vec::new();
    if let Ok(path) = std::env::var("XTSHELL_CJK_FONT") {
        cjk_candidates.push(path);
    }
    #[cfg(windows)]
    cjk_candidates.push(r"C:\Windows\Fonts\simhei.ttf".to_string());
    #[cfg(not(windows))]
    cjk_candidates.push("/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf".to_string());
    for path in cjk_candidates {
        if !std::path::Path::new(&path).is_file() {
            continue;
        }
        match std::fs::read(&path) {
            Ok(bytes) => {
                let key = "cjk-fallback".to_string();
                fonts
                    .font_data
                    .insert(key.clone(), Arc::new(egui::FontData::from_owned(bytes)));
                cjk_key = Some(key);
                log::info!("已加载 CJK 字体: {path}");
                break;
            }
            Err(err) => log::warn!("读取 CJK 字体失败 {path}: {err}"),
        }
    }

    for (value, label) in FONT_OPTIONS {
        for path in font_file_candidates(label) {
            if !std::path::Path::new(&path).is_file() {
                continue;
            }
            match std::fs::read(&path) {
                Ok(bytes) => {
                    let key = format!("terminal-font-{value}");
                    fonts
                        .font_data
                        .insert(key.clone(), Arc::new(egui::FontData::from_owned(bytes)));
                    let mut family_fonts = vec![key];
                    if let Some(cjk) = &cjk_key {
                        family_fonts.push(cjk.clone());
                    }
                    fonts
                        .families
                        .insert(egui::FontFamily::Name(Arc::from(value)), family_fonts);
                    loaded.insert(value.to_string());
                    log::info!("已加载终端字体 {value}: {path}");
                    break;
                }
                Err(err) => log::warn!("读取终端字体失败 {path}: {err}"),
            }
        }
    }

    if let Some(cjk) = &cjk_key {
        for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            fonts
                .families
                .entry(family)
                .or_default()
                .push(cjk.clone());
        }
    } else {
        log::warn!("未找到 CJK 字体，中文可能无法显示");
    }
    ctx.set_fonts(fonts);
    loaded
}

fn font_file_candidates(label: &str) -> Vec<String> {
    match label {
        "Cascadia Mono" => vec![
            r"C:\Windows\Fonts\CascadiaMono.ttf".to_string(),
            r"C:\Windows\Fonts\CascadiaCode.ttf".to_string(),
            "/usr/share/fonts/truetype/cascadia-code/CascadiaMono.ttf".to_string(),
        ],
        "Consolas" => vec![r"C:\Windows\Fonts\consola.ttf".to_string()],
        "Courier New" => vec![r"C:\Windows\Fonts\cour.ttf".to_string()],
        "JetBrains Mono" => vec![
            "/usr/share/fonts/truetype/jetbrains-mono/JetBrainsMono-Regular.ttf".to_string(),
            r"C:\Windows\Fonts\JetBrainsMono-Regular.ttf".to_string(),
        ],
        "Fira Code" => vec![
            "/usr/share/fonts/truetype/firacode/FiraCode-Regular.ttf".to_string(),
            r"C:\Windows\Fonts\FiraCode-Regular.ttf".to_string(),
        ],
        "DejaVu Sans Mono" => vec![
            "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf".to_string(),
            r"C:\Windows\Fonts\DejaVuSansMono.ttf".to_string(),
        ],
        _ => Vec::new(),
    }
}

fn decoder_for_encoding(encoding: &str) -> Option<encoding_rs::Decoder> {
    if encoding == "utf-8" {
        return None;
    }
    let encoding = encoding_rs::Encoding::for_label(encoding.as_bytes())
        .unwrap_or(encoding_rs::UTF_8);
    Some(encoding.new_decoder_without_bom_handling())
}

fn terminal_font_family(value: &str, loaded: &HashSet<String>) -> egui::FontFamily {
    if loaded.contains(value) {
        egui::FontFamily::Name(Arc::from(value))
    } else {
        egui::FontFamily::Monospace
    }
}

fn terminal_theme_for(scheme: &str) -> TerminalTheme {
    TerminalTheme::new(Box::new(terminal_palette(scheme)))
}

fn terminal_palette(scheme: &str) -> ColorPalette {
    let mut palette = ColorPalette::default();
    match scheme {
        "light" => {
            palette.background = "#ffffff".into();
            palette.foreground = "#2e3436".into();
            palette.black = "#000000".into();
            palette.red = "#cc0000".into();
            palette.green = "#4e9a06".into();
            palette.yellow = "#c4a000".into();
            palette.blue = "#3465a4".into();
            palette.magenta = "#75507b".into();
            palette.cyan = "#06989a".into();
            palette.white = "#d3d7cf".into();
            palette.bright_black = "#555753".into();
            palette.bright_red = "#ef2929".into();
            palette.bright_green = "#8ae234".into();
            palette.bright_yellow = "#fce94f".into();
            palette.bright_blue = "#729fcf".into();
            palette.bright_magenta = "#ad7fa8".into();
            palette.bright_cyan = "#34e2e2".into();
            palette.bright_white = "#eeeeec".into();
            palette.bright_foreground = None;
            palette.dim_foreground = "#555753".into();
        }
        "solarized-dark" => {
            palette.background = "#002b36".into();
            palette.foreground = "#839496".into();
            palette.black = "#073642".into();
            palette.red = "#dc322f".into();
            palette.green = "#859900".into();
            palette.yellow = "#b58900".into();
            palette.blue = "#268bd2".into();
            palette.magenta = "#d33682".into();
            palette.cyan = "#2aa198".into();
            palette.white = "#eee8d5".into();
            palette.bright_black = "#002b36".into();
            palette.bright_red = "#cb4b16".into();
            palette.bright_green = "#586e75".into();
            palette.bright_yellow = "#657b83".into();
            palette.bright_blue = "#839496".into();
            palette.bright_magenta = "#6c71c4".into();
            palette.bright_cyan = "#93a1a1".into();
            palette.bright_white = "#fdf6e3".into();
            palette.bright_foreground = Some("#fdf6e3".into());
            palette.dim_foreground = "#586e75".into();
        }
        "solarized-light" => {
            palette.background = "#fdf6e3".into();
            palette.foreground = "#657b83".into();
            palette.black = "#073642".into();
            palette.red = "#dc322f".into();
            palette.green = "#859900".into();
            palette.yellow = "#b58900".into();
            palette.blue = "#268bd2".into();
            palette.magenta = "#d33682".into();
            palette.cyan = "#2aa198".into();
            palette.white = "#eee8d5".into();
            palette.bright_black = "#002b36".into();
            palette.bright_red = "#cb4b16".into();
            palette.bright_green = "#586e75".into();
            palette.bright_yellow = "#657b83".into();
            palette.bright_blue = "#839496".into();
            palette.bright_magenta = "#6c71c4".into();
            palette.bright_cyan = "#93a1a1".into();
            palette.bright_white = "#eee8d5".into();
            palette.bright_foreground = Some("#002b36".into());
            palette.dim_foreground = "#93a1a1".into();
        }
        _ => {}
    }
    palette
}
