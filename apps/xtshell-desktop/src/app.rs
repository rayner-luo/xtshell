use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::sync::Arc;

use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use xtshell_core::events::{AuthFailedEvent, EventSink};
use xtshell_core::profile::{
    PortForward, ProfileFolder, ProfileSessionView, ProfileStore, ProfilesTree,
    SaveProfileRequest, SharedProfiles, Socks5Config, TerminalAppearance,
};
use xtshell_core::netstatus::{NetworkState, SessionNetworkStatus};
use xtshell_core::protocol::ssh::HostKeyPrompt;
use xtshell_core::runtime::CoreRuntime;
use xtshell_core::session::manager::{SessionConfig, SessionManager, SharedManager};
use xtshell_core::sftp::SftpEntryDto;
use xtshell_terminal::{
    ColorPalette, FontSettings, PtyEvent, TerminalBackend, TerminalFont, TerminalTheme,
    TerminalView,
};
use xtshell_rdp::RdpCertPrompt;


mod dialogs;
mod diagnostics;
mod i18n;
mod events;
mod menu;
mod profile_form;
mod rdp;
mod session;
mod settings;
mod sftp;
mod sidebar;
mod terminal;
mod theme;
mod zmodem;

use rdp::RdpTab;
use theme::{app_data_dir, configure_style, decoder_for_encoding, install_fonts, ToolbarIcons};
use i18n::{set_language, tf, tr, Language};

#[derive(Clone)]
struct TerminalDefaults {
    font_family: String,
    font_size: u16,
    encoding: String,
    color_scheme: String,
    local_shell: String,
    local_shell_args: String,
    show_terminal_scrollbar: bool,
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
            show_terminal_scrollbar: false,
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
struct AppSettings {
    theme: String,
    language: String,
    font_family: String,
    font_size: u16,
    encoding: String,
    color_scheme: String,
    local_shell: String,
    local_shell_args: String,
    show_terminal_scrollbar: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        let defaults = TerminalDefaults::new();
        Self {
            theme: "light".to_string(),
            language: "zh-CN".to_string(),
            font_family: defaults.font_family,
            font_size: defaults.font_size,
            encoding: defaults.encoding,
            color_scheme: defaults.color_scheme,
            local_shell: defaults.local_shell,
            local_shell_args: defaults.local_shell_args,
            show_terminal_scrollbar: defaults.show_terminal_scrollbar,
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
        if self.language != "zh-CN" && self.language != "zh-TW" && self.language != "en" {
            self.language = "zh-CN".to_string();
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
    show_terminal_scrollbar: bool,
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
    LanguageZhCn,
    LanguageZhTw,
    LanguageEn,
    Sftp,
    Mcp,
    About,
    AppLog,
    ToggleSessionLog,
    NetworkStatus,
    Diagnostics,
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
    tab_scroll_x: f32,
    tab_scroll_max_x: f32,
    tab_scroll_last_active: usize,
    tab_scroll_last_count: usize,
    focus_terminal: bool,
    terminal_focused: bool,
    next_ui_id: u64,
    local_count: u32,
    status: String,
    sidebar_tab: SidebarTab,
    sidebar_collapsed: bool,
    sidebar_width: f32,
    expanded_folders: HashSet<String>,
    sidebar_edit: Option<SidebarEdit>,
    tab_rename: Option<TabRenameState>,
    defaults: TerminalDefaults,
    toolbar_icons: ToolbarIcons,
    loaded_terminal_fonts: HashSet<String>,
    app_theme: String,
    language: Language,
    font_dialog: Option<FontDialogState>,
    encoding_dialog: Option<String>,
    appearance_dialog: Option<String>,
    defaults_dialog: Option<DefaultsDialogState>,
    about_dialog: bool,
    mcp_dialog: bool,
    mcp_ready: Arc<AtomicBool>,
    mcp_port: Arc<AtomicU16>,
    log_dialog: bool,
    network_dialog: bool,
    diagnostics: Option<diagnostics::DiagnosticsDialog>,
    profile_form: Option<ProfileForm>,
    auth_retry: Option<AuthRetry>,
    pending_password_saves: HashMap<String, PendingPasswordSave>,
    hostkey_prompts: Vec<HostKeyPrompt>,
    sftp: Option<SftpPanel>,
    zmodem_prompts: Vec<ZmodemPrompt>,
    zmodem_status: String,
    rdp_cert_tx: mpsc::Sender<RdpCertPrompt>,
    rdp_cert_rx: Receiver<RdpCertPrompt>,
    rdp_cert_prompts: Vec<RdpCertPrompt>,
    rdp_cert_active: Option<RdpCertPrompt>,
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
    SessionConnected { session_id: String },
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
    NetworkStatus {
        session_id: String,
        status: SessionNetworkStatus,
    },
}

struct EguiEventSink {
    ctx: egui::Context,
    tx: UnboundedSender<CoreEvent>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SidebarTab {
    Sessions,
    Sftp,
}

struct TabRenameState {
    session_id: String,
    value: String,
    focus_pending: bool,
    error: String,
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
    session_id: String,
    profile_id: String,
    name: String,
    password: String,
    error: String,
    remember_password: bool,
}

struct PendingPasswordSave {
    profile_id: String,
    password: String,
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
    x11_forwarding: bool,
    rdp_resolution: String,
    rdp_clipboard: bool,
    rdp_printers: bool,
    rdp_drives_enabled: bool,
    rdp_drives: Vec<String>,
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
const RDP_RESOLUTIONS: &[&str] = &[
    "800x600",
    "1024x768",
    "1280x720",
    "1280x800",
    "1366x768",
    "1440x900",
    "1600x900",
    "1600x1200",
    "1920x1080",
    "1920x1200",
    "2560x1440",
    "3840x2160",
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

fn option_label(options: &[(&str, &'static str)], value: &str) -> String {
    options
        .iter()
        .find(|(key, _)| *key == value)
        .map(|(_, label)| tr(label).to_string())
        .unwrap_or_else(|| value.to_string())
}

fn parse_rdp_resolution(value: &str) -> Option<(u16, u16)> {
    let (width, height) = value
        .split_once('x')
        .or_else(|| value.split_once('X'))?;
    let width: u16 = width.trim().parse().ok()?;
    let height: u16 = height.trim().parse().ok()?;
    if (640..=3840).contains(&width) && (480..=2160).contains(&height) {
        Some((width, height))
    } else {
        None
    }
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
            x11_forwarding: false,
            rdp_resolution: "1280x800".to_string(),
            rdp_clipboard: true,
            rdp_printers: false,
            rdp_drives_enabled: false,
            rdp_drives: Vec::new(),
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
            "rdp" => "3389",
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
            x11_forwarding: profile.x11_forwarding,
            rdp_resolution: format!(
                "{}x{}",
                profile.rdp_width.unwrap_or(1280),
                profile.rdp_height.unwrap_or(800)
            ),
            rdp_clipboard: profile.rdp_clipboard,
            rdp_printers: profile.rdp_printers,
            rdp_drives_enabled: !profile.rdp_drives.is_empty(),
            rdp_drives: profile.rdp_drives.clone(),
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
                "ssh" | "telnet" | "rdp" => non_empty(&self.host)
                    .ok_or_else(|| tr("会话名称或主机不能为空").to_string())?,
                "serial" => non_empty(&self.serial_port)
                    .ok_or_else(|| tr("会话名称或串口不能为空").to_string())?,
                "local" => non_empty(&self.shell)
                    .map(|shell| {
                        std::path::Path::new(&shell)
                            .file_name()
                            .map(|name| name.to_string_lossy().into_owned())
                            .unwrap_or(shell)
                    })
                    .unwrap_or_else(|| tr("本地 Shell").to_string()),
                _ => tr("会话").to_string(),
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
            "ssh" | "telnet" | "rdp" => {
                let host =
                    non_empty(&self.host).ok_or_else(|| tr("主机不能为空").to_string())?;
                let default_port = if protocol == "ssh" {
                    22
                } else if protocol == "telnet" {
                    23
                } else {
                    3389
                };
                let port: u16 = if self.port.trim().is_empty() {
                    default_port
                } else {
                    self.port
                        .trim()
                        .parse()
                        .map_err(|_| tf("端口无效: {}", &[("", (self.port).to_string())]))?
                };
                if port == 0 {
                    return Err(tr("端口不能为 0").to_string());
                }
                req.host = Some(host);
                req.port = Some(port);
                if protocol == "ssh" {
                    req.username = non_empty(&self.username);
                    let auth_mode = if self.auth_mode == "key" {
                        "key"
                    } else {
                        "password"
                    }
                    .to_string();
                    if auth_mode == "key" {
                        req.private_key = Some(
                            non_empty(&self.private_key)
                                .ok_or_else(|| tr("私钥路径不能为空").to_string())?,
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
                    req.username = if protocol == "rdp" {
                        Some(
                            non_empty(&self.username)
                                .ok_or_else(|| tr("用户名不能为空").to_string())?,
                        )
                    } else {
                        non_empty(&self.username)
                    };
                    req.password = non_empty(&self.password);
                }
                req.remember_password = self.remember_password;
            }
            "serial" => {
                req.serial_port = Some(
                    non_empty(&self.serial_port)
                        .ok_or_else(|| tr("串口不能为空").to_string())?,
                );
                let baud: u32 = if self.baud_rate.trim().is_empty() {
                    9600
                } else {
                    self.baud_rate
                        .trim()
                        .parse()
                        .map_err(|_| tf("波特率无效: {}", &[("", (self.baud_rate).to_string())]))?
                };
                let data_bits: u8 = if self.data_bits.trim().is_empty() {
                    8
                } else {
                    self.data_bits
                        .trim()
                        .parse()
                        .map_err(|_| tf("数据位无效: {}", &[("", (self.data_bits).to_string())]))?
                };
                let stop_bits: u8 = if self.stop_bits.trim().is_empty() {
                    1
                } else {
                    self.stop_bits
                        .trim()
                        .parse()
                        .map_err(|_| tf("停止位无效: {}", &[("", (self.stop_bits).to_string())]))?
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
            other => return Err(tf("不支持的协议: {other}", &[("other", (other).to_string())])),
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
            req.x11_forwarding = self.x11_forwarding;
        }
        if protocol == "rdp" {
            let (width, height) = parse_rdp_resolution(&self.rdp_resolution)
                .ok_or_else(|| tr("分辨率无效").to_string())?;
            req.rdp_width = Some(width);
            req.rdp_height = Some(height);
            req.rdp_clipboard = self.rdp_clipboard;
            req.rdp_printers = self.rdp_printers;
            req.rdp_drives = if self.rdp_drives_enabled {
                self.rdp_drives
                    .iter()
                    .map(|path| path.trim().to_string())
                    .filter(|path| !path.is_empty())
                    .collect()
            } else {
                Vec::new()
            };
        }
        Ok(req)
    }
}

struct SftpPanel {
    session_id: String,
    path: String,
    path_input: String,
    entries: Vec<SftpEntryDto>,
    selected: Option<String>,
    status: String,
    progress: String,
    input_dialog: Option<SftpInputDialog>,
}

impl SftpPanel {
    fn new(session_id: String, path: String) -> Self {
        Self {
            session_id,
            path: path.clone(),
            path_input: path,
            entries: Vec::new(),
            selected: None,
            status: tr("正在连接…").to_string(),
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
    #[allow(dead_code)]
    Close,
    Mkdir(String),
    Rename { old: String, new: String },
    Remove { remote: String, is_dir: bool },
    Upload { local: String, overwrite: bool },
    Download { remote: String, local: String },
}

enum ZmodemPrompt {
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
            ZmodemPrompt::Request { session_id }
            | ZmodemPrompt::Conflict { session_id, .. } => session_id,
        }
    }
}

enum ZmodemUiAction {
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
    network_status: Option<SessionNetworkStatus>,
    rdp: Option<RdpTab>,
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
        if self.rdp.is_some() {
            return;
        }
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
        if self.rdp.is_some() {
            return;
        }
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
        Self::new_with_context(&cc.egui_ctx)
    }

    pub(crate) fn new_with_context(egui_ctx: &egui::Context) -> Self {
        let loaded_terminal_fonts = install_fonts(egui_ctx);

        let data_dir = app_data_dir();
        if let Err(err) = std::fs::create_dir_all(&data_dir) {
            log::warn!("创建 2.0 数据目录失败 {}: {err}", data_dir.display());
        }
        let mut settings = AppSettings::load(&data_dir);
        settings.normalize();
        let language = Language::from_code(&settings.language);
        set_language(language);
        egui_ctx.set_visuals(if settings.theme == "dark" {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        });
        configure_style(&egui_ctx);
        xtshell_core::applog::init(&data_dir);
        log::info!("2.0 数据目录: {}", data_dir.display());

        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("create tokio runtime");

        let (event_tx, event_rx) = tokio::sync::mpsc::unbounded_channel::<CoreEvent>();
        let (rdp_cert_tx, rdp_cert_rx) = mpsc::channel::<RdpCertPrompt>();
        let sink: Arc<dyn EventSink> = Arc::new(EguiEventSink {
            ctx: egui_ctx.clone(),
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

        let mcp_start_port = std::env::var("XTSHELL_MCP_PORT")
            .ok()
            .and_then(|value| value.parse::<u16>().ok())
            .unwrap_or(9567);
        let mcp_port = Arc::new(AtomicU16::new(mcp_start_port));
        let mcp_ready = Arc::new(AtomicBool::new(false));
        {
            let mcp_mgr = mgr.clone();
            let mcp_profiles = profiles.clone();
            let mcp_core = core.clone();
            let ready = mcp_ready.clone();
            let bound_port = mcp_port.clone();
            rt.spawn(async move {
                if let Err(err) = crate::mcp::serve_mcp(
                    mcp_mgr,
                    mcp_profiles,
                    mcp_core,
                    mcp_start_port,
                    ready.clone(),
                    bound_port,
                )
                .await
                {
                    ready.store(false, Ordering::SeqCst);
                    log::error!("MCP 服务启动失败 (端口 {mcp_start_port}): {err}");
                    xtshell_core::applog::error(&format!(
                        "MCP 服务启动失败 (端口 {mcp_start_port}): {err}"
                    ));
                }
            });
        }

        let (req_tx, mut req_rx) = tokio::sync::mpsc::unbounded_channel::<UiRequest>();
        let req_mgr = mgr.clone();
        rt.spawn(async move {
            while let Some(req) = req_rx.recv().await {
                match req {
                    UiRequest::Input { session_id, data } => {
                        if data.is_empty() {
                            continue;
                        }
                        xtshell_core::zmodem::note_input(
                            &session_id,
                            &String::from_utf8_lossy(&data),
                        );
                        // 不能持有 manager 锁等待串口写入：共享 helper 只借用句柄，
                        // 取得后立即释放 manager 锁，串口卡住时关闭/重连仍可进行。
                        if let Err(err) = xtshell_core::session::manager::send_input_shared(
                            &req_mgr,
                            &session_id,
                            &data,
                        )
                        .await
                        {
                            log::debug!("send_input {session_id}: {err}");
                        }
                    }
                    UiRequest::Resize { session_id, cols, rows } => {
                        if let Err(err) = xtshell_core::session::manager::resize_shared(
                            &req_mgr,
                            &session_id,
                            cols,
                            rows,
                        )
                        .await
                        {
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
            ctx: egui_ctx.clone(),
            tabs: Vec::new(),
            active: 0,
            tab_scroll_x: 0.0,
            tab_scroll_max_x: 0.0,
            tab_scroll_last_active: usize::MAX,
            tab_scroll_last_count: usize::MAX,
            focus_terminal: true,
            terminal_focused: false,
            next_ui_id: 0,
            local_count: 0,
            status: String::new(),
            sidebar_tab: SidebarTab::Sessions,
            sidebar_collapsed: false,
            sidebar_width: 204.0,
            expanded_folders: HashSet::new(),
            sidebar_edit: None,
            tab_rename: None,
            defaults: TerminalDefaults {
                font_family: settings.font_family.clone(),
                font_size: settings.font_size,
                encoding: settings.encoding.clone(),
                color_scheme: settings.color_scheme.clone(),
                local_shell: settings.local_shell.clone(),
                local_shell_args: settings.local_shell_args.clone(),
                show_terminal_scrollbar: settings.show_terminal_scrollbar,
            },
            toolbar_icons: ToolbarIcons::load(&egui_ctx),
            loaded_terminal_fonts,
            app_theme: settings.theme.clone(),
            language,
            font_dialog: None,
            encoding_dialog: None,
            appearance_dialog: None,
            defaults_dialog: None,
            about_dialog: false,
            mcp_dialog: false,
            mcp_ready,
            mcp_port,
            log_dialog: false,
            network_dialog: false,
            diagnostics: None,
            profile_form: None,
            auth_retry: None,
            pending_password_saves: HashMap::new(),
            hostkey_prompts: Vec::new(),
            sftp: None,
            zmodem_prompts: Vec::new(),
            zmodem_status: String::new(),
            rdp_cert_tx,
            rdp_cert_rx,
            rdp_cert_prompts: Vec::new(),
            rdp_cert_active: None,
        };
        app.add_local_tab(&egui_ctx);
        // 2.0 自动化/调试 hook: pre-launch a saved profile when set.
        if let Ok(profile_id) = std::env::var("XTSHELL_PROFILE_ID") {
            if !profile_id.trim().is_empty() {
                app.add_profile_tab(&egui_ctx, profile_id, tr("档案会话").to_string());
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
                        show_terminal_scrollbar: app.defaults.show_terminal_scrollbar,
                    };
                    app.defaults_dialog = Some(state);
                }
                "about" => app.about_dialog = true,
                "mcp" => app.mcp_dialog = true,
                "log" => app.log_dialog = true,
                "network" => app.network_dialog = true,
                "diagnostics" | "diag" => {
                    app.diagnostics = Some(diagnostics::DiagnosticsDialog::new());
                }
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
            app.submit_connect_form(&egui_ctx, form);
        }
        app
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
                .ok_or_else(|| tr("档案不存在").to_string())?;
            let mut req = ProfileForm::from_view(&view).to_request()?;
            mutate(&mut req);
            store
                .upsert_session(req)
                .map(|_| ())
                .map_err(|err| err.to_string())
        })
    }
}

impl eframe::App for XtShellApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.show_ui(ui);
    }
}

impl XtShellApp {
    pub(crate) fn show_ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.bridge_clipboard_shortcuts(&ctx);
        self.drain_events();

        let req_tx = self.req_tx.clone();
        for tab in &mut self.tabs {
            tab.pump(&req_tx);
        }
        self.poll_rdp_tabs();
        self.poll_rdp_cert_prompts();
        if !self.tabs.is_empty() {
            self.active = self.active.min(self.tabs.len() - 1);
        }

        self.show_menu_and_toolbar(ui);
        self.show_sidebar(ui, &ctx);
        self.show_terminal_area(ui, &req_tx);
        self.show_settings_dialogs(&ctx);
        self.show_network_dialog(&ctx);
        self.show_diagnostics_dialog(&ctx);
        self.show_hostkey_prompt(&ctx);
        self.show_profile_form(&ctx);
        self.show_auth_retry(&ctx);
        self.show_zmodem_prompts(&ctx);
        self.show_rdp_cert_prompt(&ctx);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ClipboardShortcut {
    Copy,
    Cut,
    Paste,
}

fn clipboard_shortcut(key: egui::Key, modifiers: egui::Modifiers) -> Option<ClipboardShortcut> {
    if key == egui::Key::Cut
        || (modifiers.command_only() && key == egui::Key::X)
        || (cfg!(target_os = "windows") && modifiers.shift && key == egui::Key::Delete)
    {
        Some(ClipboardShortcut::Cut)
    } else if key == egui::Key::Copy
        || (modifiers.command_only() && key == egui::Key::C)
        || (cfg!(target_os = "windows") && modifiers.ctrl && key == egui::Key::Insert)
    {
        Some(ClipboardShortcut::Copy)
    } else if key == egui::Key::Paste
        || (modifiers.command_only() && key == egui::Key::V)
        || (cfg!(target_os = "windows") && modifiers.shift && key == egui::Key::Insert)
    {
        Some(ClipboardShortcut::Paste)
    } else {
        None
    }
}

fn raw_keyboard_surface_focused(
    is_rdp: bool,
    rdp_focused: bool,
    terminal_focused: bool,
    request_focus: bool,
) -> bool {
    if is_rdp {
        rdp_focused || request_focus
    } else {
        terminal_focused || request_focus
    }
}

impl XtShellApp {
    /// eframe clipboard shortcuts are disabled so an RDP surface can receive
    /// raw Ctrl+C/X/V (required for clipboard file paste). Terminal surfaces
    /// also need the raw key events so control codes such as Ctrl+X (0x18)
    /// reach the shell. Re-create egui Copy/Cut/Paste events for other widgets.
    fn bridge_clipboard_shortcuts(&self, ctx: &egui::Context) {
        let active_tab = self.tabs.get(self.active);
        let keyboard_surface_focused = active_tab.is_some_and(|tab| {
            raw_keyboard_surface_focused(
                tab.rdp.is_some(),
                tab.rdp.as_ref().is_some_and(|rdp| rdp.is_focused()),
                self.terminal_focused,
                self.focus_terminal,
            )
        });
        if keyboard_surface_focused {
            return;
        }
        let events = ctx.input(|input| input.events.clone());
        let mut actions = Vec::new();
        for event in &events {
            if let egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } = event
            {
                if let Some(action) = clipboard_shortcut(*key, *modifiers) {
                    actions.push(action);
                }
            }
        }
        if actions.is_empty()
            && !events.iter().any(|event| {
                matches!(
                    event,
                    egui::Event::Key { key, modifiers, .. }
                        if clipboard_shortcut(*key, *modifiers).is_some()
                )
            })
        {
            return;
        }
        let paste_text = if actions.contains(&ClipboardShortcut::Paste) {
            arboard::Clipboard::new()
                .ok()
                .and_then(|mut clipboard| clipboard.get_text().ok())
        } else {
            None
        };
        ctx.input_mut(|input| {
            input.events.retain(|event| {
                if let egui::Event::Key { key, modifiers, .. } = event {
                    if clipboard_shortcut(*key, *modifiers).is_some() {
                        return false;
                    }
                }
                true
            });
            for action in actions {
                match action {
                    ClipboardShortcut::Copy => input.events.push(egui::Event::Copy),
                    ClipboardShortcut::Cut => input.events.push(egui::Event::Cut),
                    ClipboardShortcut::Paste => {
                        if let Some(text) = paste_text.clone() {
                            input.events.push(egui::Event::Paste(text));
                        }
                    }
                }
            }
        });
    }
}

#[cfg(test)]
mod clipboard_bridge_tests {
    use super::raw_keyboard_surface_focused;

    #[test]
    fn focused_terminal_and_rdp_keep_raw_clipboard_shortcuts() {
        // Terminal focus must bypass the bridge so Ctrl+X reaches the shell as 0x18.
        assert!(raw_keyboard_surface_focused(false, false, true, false));
        assert!(raw_keyboard_surface_focused(false, false, false, true));
        assert!(raw_keyboard_surface_focused(true, true, false, false));
        assert!(raw_keyboard_surface_focused(true, false, false, true));
        assert!(!raw_keyboard_surface_focused(false, false, false, false));
        assert!(!raw_keyboard_surface_focused(true, false, false, false));
    }
}
