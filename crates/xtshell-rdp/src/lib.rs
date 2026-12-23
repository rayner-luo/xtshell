//! RDP client backend built on IronRDP.
//!
//! This crate deliberately does not depend on egui or xtshell-core: the desktop
//! app supplies a wake callback and renders the latest RGBA framebuffer itself.

use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use std::path::PathBuf;

use ironrdp::client::config::{ClipboardType, ConfigBuilder, Destination};
use ironrdp::client::output_channel::output_channel;
use ironrdp::client::rdp::{RdpClient, RdpInputEvent, RdpInputSender, RdpOutputEvent};
use ironrdp::input::{Database, MouseButton, MousePosition, Operation, Scancode, WheelRotations};
use ironrdp::pdu::rdp::capability_sets::MajorPlatformType;
use ironrdp_cliprdr::backend::{ClipboardMessage, ClipboardMessageProxy, CliprdrBackendFactory};
use ironrdp_tls::{CertificateValidation, CertificateValidationCallback};
use sha2::{Digest, Sha256};
use tokio::sync::mpsc as tokio_mpsc;

fn log_error(message: &str) {
    eprintln!("{message}");
}

#[derive(Clone, Debug)]
pub struct RdpConnectOptions {
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: String,
    pub domain: Option<String>,
    pub width: u16,
    pub height: u16,
    pub clipboard: bool,
    pub drives: Vec<String>,
    pub printers: bool,
}

impl Default for RdpConnectOptions {
    fn default() -> Self {
        Self {
            host: String::new(),
            port: 3389,
            username: String::new(),
            password: String::new(),
            domain: None,
            width: 1280,
            height: 800,
            clipboard: true,
            drives: Vec::new(),
            printers: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct RdpFrame {
    pub width: u32,
    pub height: u32,
    /// 0x00RRGGBB, top-down, matching the buffer emitted by IronRDP.
    pub pixels: Vec<u32>,
}

#[derive(Clone, Debug)]
pub enum RdpEvent {
    Connected,
    LoginComplete,
    DesktopSize(u16, u16),
    Closed(String),
    Error(String),
}

#[derive(Clone, Copy, Debug)]
pub enum RdpMouseButton {
    Left,
    Right,
    Middle,
}

/// A certificate confirmation request sent from the TLS handshake thread to the UI.
pub struct RdpCertPrompt {
    pub endpoint: String,
    pub fingerprint: String,
    pub reason: String,
    pub reply: mpsc::SyncSender<bool>,
}

/// Trust-on-first-use storage plus UI prompt hook for RDP TLS certificates.
pub struct RdpCertPolicy {
    pub known_hosts_path: PathBuf,
    pub prompt_tx: mpsc::Sender<RdpCertPrompt>,
    pub wake: Arc<dyn Fn() + Send + Sync>,
}

fn sha256_hex(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    let mut output = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(output, "{byte:02x}");
    }
    output
}

enum InputCommand {
    Operation(Operation),
    ReleaseAll,
    ShortcutWithCtrl(u8),
}

fn current_platform() -> MajorPlatformType {
    if cfg!(target_os = "windows") {
        MajorPlatformType::WINDOWS
    } else if cfg!(target_os = "macos") {
        MajorPlatformType::MACINTOSH
    } else if cfg!(target_os = "linux") {
        MajorPlatformType::UNIX
    } else {
        MajorPlatformType::UNSPECIFIED
    }
}

fn split_domain(username: &str, domain: Option<String>) -> (String, Option<String>) {
    if domain.is_some() {
        return (username.to_string(), domain);
    }
    if let Some((domain, user)) = username.split_once('\\') {
        if !domain.is_empty() && !user.is_empty() {
            return (user.to_string(), Some(domain.to_string()));
        }
    }
    (username.to_string(), None)
}

#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
#[derive(Clone, Debug)]
struct ClientClipboardMessageProxy {
    tx: RdpInputSender,
}

#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
impl ClientClipboardMessageProxy {
    fn new(tx: RdpInputSender) -> Self {
        Self { tx }
    }
}

#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
impl ClipboardMessageProxy for ClientClipboardMessageProxy {
    fn send_clipboard_message(&self, message: ClipboardMessage) {
        let _ = self.tx.send_clipboard(message);
    }
}

#[cfg(windows)]
type NativeClipboard = ironrdp_cliprdr_native::WinClipboard;
#[cfg(target_os = "macos")]
type NativeClipboard = ironrdp_cliprdr_native::MacClipboard;
#[cfg(target_os = "linux")]
type NativeClipboard = ironrdp_cliprdr_native::LinuxClipboard;
#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
type NativeClipboard = ();

#[cfg(windows)]
fn ensure_ole_initialized() -> Result<(), String> {
    #[link(name = "ole32")]
    extern "system" {
        fn OleInitialize(pv_reserved: *mut core::ffi::c_void) -> i32;
    }
    let hr = unsafe { OleInitialize(std::ptr::null_mut()) };
    if hr >= 0 {
        Ok(())
    } else {
        Err(format!("OleInitialize 失败: 0x{:08x}", hr as u32))
    }
}

#[cfg(windows)]
fn create_native_clipboard(
    input_sender: RdpInputSender,
) -> Result<(Box<dyn CliprdrBackendFactory + Send>, NativeClipboard), String> {
    ensure_ole_initialized()?;
    let clipboard = ironrdp_cliprdr_native::WinClipboard::with_file_transfer(
        ClientClipboardMessageProxy::new(input_sender),
        true,
    )
    .map_err(|err| format!("初始化 Windows 剪贴板失败: {err}"))?;
    let factory = clipboard.backend_factory();
    Ok((factory, clipboard))
}

#[cfg(target_os = "macos")]
fn create_native_clipboard(
    input_sender: RdpInputSender,
) -> Result<(Box<dyn CliprdrBackendFactory + Send>, NativeClipboard), String> {
    let clipboard = ironrdp_cliprdr_native::MacClipboard::new(
        ClientClipboardMessageProxy::new(input_sender),
    )
    .map_err(|err| format!("初始化 macOS 剪贴板失败: {err}"))?;
    let factory = clipboard.backend_factory();
    Ok((factory, clipboard))
}

#[cfg(target_os = "linux")]
fn create_native_clipboard(
    input_sender: RdpInputSender,
) -> Result<(Box<dyn CliprdrBackendFactory + Send>, NativeClipboard), String> {
    if std::env::var_os("WAYLAND_DISPLAY").is_none() && std::env::var_os("DISPLAY").is_none() {
        return Err("没有可用的 X11/Wayland 图形会话".to_string());
    }
    let clipboard = ironrdp_cliprdr_native::LinuxClipboard::new(
        ClientClipboardMessageProxy::new(input_sender),
    )
    .map_err(|err| format!("初始化 Linux 剪贴板失败: {err}"))?;
    let factory = clipboard.backend_factory();
    Ok((factory, clipboard))
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
fn create_native_clipboard(
    _input_sender: RdpInputSender,
) -> Result<(Box<dyn CliprdrBackendFactory + Send>, NativeClipboard), String> {
    Err("当前平台不支持原生剪贴板重定向".to_string())
}

#[cfg(windows)]
fn attach_native_rdpdr(
    client: RdpClient,
    options: &RdpConnectOptions,
) -> Result<RdpClient, String> {
    use ironrdp_rdpdr_native::{
        RedirectedDrive, WindowsPrinterRedirection, WindowsPrinterSelection,
        WindowsRdpdrBackendFactory, FIRST_NAMED_DRIVE_DEVICE_ID,
    };

    let mut drives = Vec::new();
    for (index, raw) in options.drives.iter().enumerate() {
        let raw = raw.trim();
        if raw.is_empty() {
            continue;
        }
        let path = PathBuf::from(raw);
        let base = path
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| !name.is_empty())
            .unwrap_or("drive");
        let safe_base: String = base
            .chars()
            .map(|ch| if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' { ch } else { '_' })
            .collect();
        let display = format!(
            "RDP-{}-{}",
            if safe_base.is_empty() { "drive" } else { &safe_base },
            index + 1
        );
        let device_id = FIRST_NAMED_DRIVE_DEVICE_ID
            + u32::try_from(index).map_err(|_| "磁盘重定向目录过多".to_string())?;
        let drive = RedirectedDrive::new(device_id, display, path, false)
            .map_err(|err| format!("磁盘重定向配置无效（{raw}）: {err}"))?;
        drives.push(drive);
    }
    let mut factory = WindowsRdpdrBackendFactory::from_drives(drives)
        .map_err(|err| format!("磁盘重定向配置无效: {err}"))?;
    if options.printers {
        factory = factory.with_printer_redirection(WindowsPrinterRedirection::new(
            WindowsPrinterSelection::Default,
        ));
    }
    Ok(client.with_rdpdr_backend_factory(Box::new(factory)))
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn attach_native_rdpdr(
    client: RdpClient,
    options: &RdpConnectOptions,
) -> Result<RdpClient, String> {
    use ironrdp_rdpdr_native::backend::NixRdpdrBackendFactory;
    use ironrdp_rdpdr_native::printer::PrintTarget;

    let configured: Vec<&str> = options
        .drives
        .iter()
        .map(|path| path.trim())
        .filter(|path| !path.is_empty())
        .collect();
    if configured.len() > 1 {
        log_error("当前平台仅支持重定向第一个共享目录，其余目录已忽略");
    }
    let first = configured.first().copied();
    let base = if let Some(directory) = first {
        let canonical = std::fs::canonicalize(directory)
            .map_err(|err| format!("共享目录无效（{directory}）: {err}"))?;
        if !canonical.is_dir() {
            return Err(format!("共享目录不是文件夹: {directory}"));
        }
        canonical
    } else {
        std::env::temp_dir()
    };
    let mut factory = NixRdpdrBackendFactory::new(base.to_string_lossy().into_owned());
    if first.is_some() {
        factory = factory.with_drive(1, "xtshell".to_string());
    }
    if options.printers {
        factory = factory.with_printer("xtshell".to_string(), PrintTarget::DefaultPrinter);
    }
    Ok(client.with_rdpdr_backend_factory(Box::new(factory)))
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
fn attach_native_rdpdr(
    _client: RdpClient,
    _options: &RdpConnectOptions,
) -> Result<RdpClient, String> {
    Err("当前平台不支持 RDP 磁盘/打印机重定向".to_string())
}

fn build_config(
    options: &RdpConnectOptions,
    cert_policy: Option<RdpCertPolicy>,
) -> Result<ironrdp::client::config::Config, String> {
    let host = options.host.trim();
    if host.is_empty() {
        return Err("RDP 主机不能为空".to_string());
    }
    let width = options.width.clamp(640, 3840);
    let height = options.height.clamp(480, 2160);
    let (username, domain) = split_domain(options.username.trim(), options.domain.clone());
    let mut builder = ConfigBuilder::new()
        .with_destination(Destination::from_parts(host, options.port.max(1)))
        .with_username(username)
        .with_password(options.password.clone())
        .with_client_build(100)
        .with_client_dir("C:\\Windows\\System32\\mstscax.dll")
        .with_client_name("xtshell")
        .with_platform(current_platform())
        .with_color_depth(32)
        .with_desktop_width(width)
        .with_desktop_height(height)
        .with_connection_timeout(Duration::from_secs(20))
        .with_server_pointer(true)
        // Keep the server cursor as pointer update events instead of baking it
        // into the framebuffer. The desktop app already displays the local OS
        // cursor over the RDP surface; compositing the remote cursor as well
        // produces two visible pointers and a lagging ghost/trail effect.
        .with_pointer_software_rendering(false)
        // Legacy bitmap updates first: works on every platform and every RDP server
        // without requiring H.264/OpenH264 or a GPU EGFX path.
        .with_graphics_pipeline(false);
    let rdpdr_enabled =
        options.drives.iter().any(|path| !path.trim().is_empty()) || options.printers;
    builder = builder
        .with_clipboard(if options.clipboard {
            ClipboardType::Enable
        } else {
            ClipboardType::Disable
        })
        .with_rdpdr(rdpdr_enabled)
        .with_printers(options.printers)
        .with_ports(false);
    #[cfg(windows)]
    if options.printers {
        builder = builder.with_easy_print(true);
    }
    if let Some(domain) = domain {
        builder = builder.with_domain(domain);
    }
    if let Some(policy) = cert_policy {
        let path = policy.known_hosts_path;
        let prompt_tx = policy.prompt_tx;
        let wake = policy.wake;
        let callback: CertificateValidationCallback =
            Arc::new(move |certificate: &[u8], endpoint: &str, reason: &str| {
                let fingerprint = sha256_hex(certificate);
                let key = format!("{endpoint} {fingerprint}");
                if let Ok(content) = std::fs::read_to_string(&path) {
                    if content.lines().any(|line| line.trim() == key) {
                        return true;
                    }
                }
                let (reply_tx, reply_rx) = mpsc::sync_channel(1);
                if prompt_tx
                    .send(RdpCertPrompt {
                        endpoint: endpoint.to_string(),
                        fingerprint,
                        reason: reason.to_string(),
                        reply: reply_tx,
                    })
                    .is_err()
                {
                    return false;
                }
                wake();
                let accepted = reply_rx.recv_timeout(Duration::from_secs(120)).unwrap_or(false);
                if accepted {
                    if let Some(parent) = path.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    if let Ok(mut file) = std::fs::OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open(&path)
                    {
                        use std::io::Write;
                        let _ = writeln!(file, "{key}");
                    }
                }
                accepted
            });
        builder = builder
            .with_certificate_validation(CertificateValidation::Strict)
            .with_certificate_validation_callback(callback);
    }
    builder.build().map_err(|err| format!("RDP 配置无效: {err}"))
}

pub struct RdpSession {
    events: Receiver<RdpEvent>,
    latest_frame: Arc<Mutex<Option<RdpFrame>>>,
    input_tx: tokio_mpsc::UnboundedSender<InputCommand>,
    close_sender: RdpInputSender,
    #[allow(dead_code)]
    clipboard: Option<NativeClipboard>,
}

impl RdpSession {
    pub fn connect(
        handle: &tokio::runtime::Handle,
        options: RdpConnectOptions,
        wake: impl Fn() + Send + Sync + 'static,
        cert_policy: Option<RdpCertPolicy>,
    ) -> Result<Self, String> {
        let config = build_config(&options, cert_policy)?;
        let (output_tx, mut output_rx) = output_channel(64);
        let mut client = RdpClient::new(config, output_tx);
        let input_sender = client.input_sender();
        let native_clipboard = if options.clipboard {
            match create_native_clipboard(input_sender.clone()) {
                Ok((factory, clipboard)) => {
                    client = client.with_cliprdr_backend_factory(factory);
                    Some(clipboard)
                }
                Err(err) => {
                    log_error(&format!("RDP 剪贴板重定向不可用: {err}"));
                    None
                }
            }
        } else {
            None
        };
        if !options.drives.iter().all(|path| path.trim().is_empty()) || options.printers {
            client = attach_native_rdpdr(client, &options)?;
        }
        let close_sender = input_sender.clone();
        let (event_tx, event_rx) = mpsc::channel::<RdpEvent>();
        let (input_tx, mut input_rx) = tokio_mpsc::unbounded_channel::<InputCommand>();
        let latest_frame = Arc::new(Mutex::new(None));
        let frame_slot = latest_frame.clone();
        let wake = Arc::new(wake);

        // ironrdp-client's run() future is intentionally not Send (it holds
        // non-Send session state). Run it on a dedicated current-thread runtime,
        // like the official ironrdp-viewer host does, while the Send event loop
        // below runs on the application's multi-thread runtime.
        std::thread::Builder::new()
            .name("xtshell-rdp-client".to_string())
            .spawn(move || {
                match tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(2)
                    .enable_all()
                    .build()
                {
                    Ok(runtime) => runtime.block_on(client.run()),
                    Err(err) => log_error(&format!("创建 RDP 运行时失败: {err}")),
                }
            })
            .map_err(|err| format!("启动 RDP 线程失败: {err}"))?;
        handle.spawn(async move {
            let mut database = Database::new();
            let mut terminal_sent = false;
            let mut input_open = true;
            loop {
                tokio::select! {
                    command = input_rx.recv(), if input_open => {
                        let Some(command) = command else {
                            // All host-side input senders were dropped; close the engine
                            // and stop polling this closed channel so the loop does not spin.
                            input_open = false;
                            input_sender.request_close();
                            continue;
                        };
                        let operations: Vec<Operation> = match command {
                            InputCommand::Operation(operation) => vec![operation],
                            InputCommand::ReleaseAll => {
                                let events = database.release_all();
                                if !events.is_empty() {
                                    let _ = input_sender.try_send(RdpInputEvent::FastPath(events));
                                }
                                continue;
                            }
                            InputCommand::ShortcutWithCtrl(code) => {
                                let ctrl_left = Scancode::from_u8(false, 0x1D);
                                let ctrl_right = Scancode::from_u8(true, 0x1D);
                                let ctrl_held = database.is_key_pressed(ctrl_left)
                                    || database.is_key_pressed(ctrl_right);
                                let mut operations = Vec::with_capacity(4);
                                if !ctrl_held {
                                    operations.push(Operation::KeyPressed(ctrl_left));
                                }
                                let key = Scancode::from_u8(false, code);
                                operations.push(Operation::KeyPressed(key));
                                operations.push(Operation::KeyReleased(key));
                                if !ctrl_held {
                                    operations.push(Operation::KeyReleased(ctrl_left));
                                }
                                operations
                            }
                        };
                        let fast_path = database.apply(operations);
                        if !fast_path.is_empty() {
                            // Input is best-effort; dropping a keystroke when the bounded
                            // protocol queue is full is better than blocking the UI thread.
                            let _ = input_sender.try_send(RdpInputEvent::FastPath(fast_path));
                        }
                    }
                    event = output_rx.recv() => {
                        let Some(event) = event else {
                            if !terminal_sent {
                                let _ = event_tx.send(RdpEvent::Closed("RDP 连接已结束".to_string()));
                                wake();
                            }
                            break;
                        };
                        match event {
                            RdpOutputEvent::Connected => {
                                let _ = event_tx.send(RdpEvent::Connected);
                                wake();
                            }
                            RdpOutputEvent::LoginComplete => {
                                let _ = event_tx.send(RdpEvent::LoginComplete);
                                wake();
                            }
                            RdpOutputEvent::DesktopSize(size) => {
                                let _ = event_tx.send(RdpEvent::DesktopSize(size.width, size.height));
                                wake();
                            }
                            RdpOutputEvent::Image { buffer, width, height } => {
                                let frame = RdpFrame {
                                    width: u32::from(width.get()),
                                    height: u32::from(height.get()),
                                    pixels: buffer,
                                };
                                if let Ok(mut slot) = frame_slot.lock() {
                                    *slot = Some(frame);
                                }
                                wake();
                            }
                            RdpOutputEvent::ConnectionFailure(error) => {
                                terminal_sent = true;
                                let _ = event_tx.send(RdpEvent::Error(format!(
                                    "RDP 连接失败: {}",
                                    error.report()
                                )));
                                wake();
                                input_sender.request_close();
                            }
                            RdpOutputEvent::Terminated(result) => {
                                match result {
                                    Ok(reason) => {
                                        if !terminal_sent {
                                            let _ = event_tx.send(RdpEvent::Closed(format!("RDP 会话已结束: {reason}")));
                                        }
                                    }
                                    Err(error) => {
                                        if !terminal_sent {
                                            let _ = event_tx.send(RdpEvent::Error(format!("RDP 会话错误: {error}")));
                                        }
                                    }
                                }
                                wake();
                                break;
                            }
                            // The local OS cursor is shown by the desktop host.
                            // Server pointer updates stay separate so they are not
                            // baked into the framebuffer as a second cursor.
                            _ => {}
                        }
                    }
                }
            }
            // Ensure the connection is cancelled even if the output channel closed
            // before the engine noticed.
            input_sender.request_close();
        });

        Ok(Self {
            events: event_rx,
            latest_frame,
            input_tx,
            close_sender,
            clipboard: native_clipboard,
        })
    }

    /// Poll main-thread clipboard work. Only macOS needs this; on other
    /// platforms the native clipboard backend uses its own thread/window.
    pub fn poll_native_clipboard(&mut self) {
        #[cfg(target_os = "macos")]
        if let Some(clipboard) = self.clipboard.as_mut() {
            clipboard.poll();
        }
    }

    /// How soon the host should call poll_native_clipboard again, if needed.
    pub fn native_clipboard_poll_interval(&self) -> Option<Duration> {
        #[cfg(target_os = "macos")]
        {
            return self.clipboard.as_ref().map(|clipboard| {
                if clipboard.needs_poll() {
                    Duration::from_millis(10)
                } else {
                    Duration::from_millis(250)
                }
            });
        }
        #[cfg(not(target_os = "macos"))]
        {
            None
        }
    }

    pub fn try_recv_event(&self) -> Option<RdpEvent> {
        self.events.try_recv().ok()
    }

    pub fn take_latest_frame(&self) -> Option<RdpFrame> {
        self.latest_frame
            .lock()
            .ok()
            .and_then(|mut slot| slot.take())
    }

    pub fn close(&self) {
        self.close_sender.request_close();
    }

    pub fn release_all_input(&self) {
        let _ = self.input_tx.send(InputCommand::ReleaseAll);
    }

    pub fn key_scancode(&self, code: u8, extended: bool, pressed: bool) {
        let scancode = Scancode::from_u8(extended, code);
        let operation = if pressed {
            Operation::KeyPressed(scancode)
        } else {
            Operation::KeyReleased(scancode)
        };
        let _ = self.input_tx.send(InputCommand::Operation(operation));
    }

    pub fn unicode_key(&self, ch: char, pressed: bool) {
        let operation = if pressed {
            Operation::UnicodeKeyPressed(ch)
        } else {
            Operation::UnicodeKeyReleased(ch)
        };
        let _ = self.input_tx.send(InputCommand::Operation(operation));
    }

    /// Send Ctrl+key for clipboard shortcuts that egui consumes before Key events.
    pub fn shortcut_with_ctrl(&self, key_code: u8) {
        let _ = self.input_tx.send(InputCommand::ShortcutWithCtrl(key_code));
    }

    pub fn mouse_move(&self, x: u16, y: u16) {
        let _ = self
            .input_tx
            .send(InputCommand::Operation(Operation::MouseMove(MousePosition { x, y })));
    }

    pub fn mouse_button(&self, button: RdpMouseButton, pressed: bool) {
        let button = match button {
            RdpMouseButton::Left => MouseButton::Left,
            RdpMouseButton::Right => MouseButton::Right,
            RdpMouseButton::Middle => MouseButton::Middle,
        };
        let operation = if pressed {
            Operation::MouseButtonPressed(button)
        } else {
            Operation::MouseButtonReleased(button)
        };
        let _ = self.input_tx.send(InputCommand::Operation(operation));
    }

    pub fn wheel(&self, vertical: bool, units: i16) {
        let _ = self
            .input_tx
            .send(InputCommand::Operation(Operation::WheelRotations(
                WheelRotations {
                    is_vertical: vertical,
                    rotation_units: units,
                },
            )));
    }
}

impl Drop for RdpSession {
    fn drop(&mut self) {
        self.close_sender.request_close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn splits_explicit_domain_from_username() {
        let (user, domain) = split_domain("CONTOSO\\alice", None);
        assert_eq!(user, "alice");
        assert_eq!(domain.as_deref(), Some("CONTOSO"));
    }

    #[test]
    fn refused_connection_reports_error_event() {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        let options = RdpConnectOptions {
            host: "127.0.0.1".to_string(),
            port: 1,
            username: "user".to_string(),
            password: "pass".to_string(),
            clipboard: false,
            ..Default::default()
        };
        let session = RdpSession::connect(runtime.handle(), options, || {}, None).unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(event) = session.try_recv_event() {
                if matches!(event, RdpEvent::Error(_) | RdpEvent::Closed(_)) {
                    break;
                }
            }
            assert!(
                Instant::now() < deadline,
                "RDP backend did not report a terminal connection event"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}
