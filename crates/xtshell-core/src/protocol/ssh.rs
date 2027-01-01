use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use russh::client;
use russh::keys::{PrivateKeyWithHashAlg, PublicKeyOrCertificate};
use russh::{Preferred, cipher as ssh_cipher, kex as ssh_kex, mac as ssh_mac};
use serde::Serialize;

use crate::error::{AppError, AppResult};
use crate::protocol::{ClosedSignal, OutputSink, TerminalStream};

/// 等待前端确认的主机密钥（首次连接，或已保存的密钥发生变更）。
#[derive(Clone, Serialize)]
pub struct HostKeyPrompt {
    pub session_id: String,
    pub host: String,
    pub port: u16,
    pub key_type: String,
    pub fingerprint: String,
    pub known_hosts: String,
    /// 已保存的主机密钥与当前服务器密钥不同（同 IP 更换设备/密钥）。
    pub changed: bool,
    /// 已保存密钥的指纹，仅 `changed` 为 true 时提供。
    pub previous_fingerprint: Option<String>,
}

/// 主机密钥确认的等待槽：SSH 握手任务在这里挂起，前端通过
/// `ssh_hostkey_decision` 命令投递接受/拒绝。
#[derive(Default)]
pub struct HostKeyGate {
    pending: Mutex<HashMap<String, tokio::sync::oneshot::Sender<bool>>>,
}

impl HostKeyGate {
    fn register(&self, id: &str) -> tokio::sync::oneshot::Receiver<bool> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        self.pending.lock().unwrap().insert(id.to_string(), tx);
        rx
    }

    /// 投递确认结果；返回是否命中了一个等待中的请求。
    pub fn resolve(&self, id: &str, accept: bool) -> bool {
        match self.pending.lock().unwrap().remove(id) {
            Some(tx) => tx.send(accept).is_ok(),
            None => false,
        }
    }

    /// 会话被关闭时取消仍在等待的确认（按拒绝处理）。
    pub fn cancel(&self, id: &str) {
        self.resolve(id, false);
    }
}

/// 主机密钥确认提示回调（由宿主/EventSink 注入，core 不依赖任何 UI 框架）。
pub type HostKeyPromptFn = Arc<dyn Fn(&HostKeyPrompt) + Send + Sync + 'static>;

/// 主机密钥校验上下文：known_hosts 路径、用于弹确认框的通道。
pub struct HostKeyCheck {
    pub known_hosts: std::path::PathBuf,
    pub session_id: String,
    pub gate: Arc<HostKeyGate>,
    pub prompt: HostKeyPromptFn,
}

/// 覆盖某个 host:port 在 known_hosts 中的旧密钥。
///
/// 先删除该主机所有匹配的旧条目，再追加新密钥；其它主机的条目、注释和空行保持不变。
fn replace_known_hosts_key(
    host: &str,
    port: u16,
    public_key: &russh::keys::PublicKey,
    path: &std::path::Path,
) -> Result<(), String> {
    let old_entries = russh::keys::known_hosts::known_host_keys_path(host, port, path)
        .map_err(|e| e.to_string())?;
    if old_entries.is_empty() {
        return russh::keys::known_hosts::learn_known_hosts_path(host, port, public_key, path)
            .map_err(|e| e.to_string());
    }

    let remove_lines: HashSet<usize> = old_entries.into_iter().map(|(line, _)| line).collect();
    let content = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let mut updated = String::new();
    // `known_host_keys_path` numbers non-comment lines only (comment lines are
    // skipped without incrementing its counter), so map those numbers back to
    // the real file lines the same way instead of using the enumerate index.
    let mut logical_line = 1usize;
    for line in content.lines() {
        if line.as_bytes().first() == Some(&b'#') {
            updated.push_str(line);
            updated.push('\n');
            continue;
        }
        if !remove_lines.contains(&logical_line) {
            updated.push_str(line);
            updated.push('\n');
        }
        logical_line += 1;
    }
    std::fs::write(path, updated).map_err(|e| e.to_string())?;
    russh::keys::known_hosts::learn_known_hosts_path(host, port, public_key, path)
        .map_err(|e| e.to_string())
}

/// Configuration for an SSH X11 forwarding session.
///
/// The server opens "x11" channels when a remote X11 client connects; each
/// channel carries raw X11 protocol bytes which are bridged to the local X
/// server described by [DISPLAY](std::env::var).
#[derive(Clone, Debug)]
struct X11ForwardConfig {
    display: u32,
    screen: u32,
    protocol: String,
    cookie: String,
    #[cfg_attr(not(unix), allow(dead_code))]
    unix_paths: Vec<std::path::PathBuf>,
    tcp_targets: Vec<(String, u16)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct X11DisplaySpec {
    display: u32,
    screen: u32,
    unix_path: Option<std::path::PathBuf>,
    host: Option<String>,
}

fn parse_x11_display(raw: &str) -> Option<X11DisplaySpec> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    // XQuartz on macOS uses a launchd socket path as DISPLAY, e.g.
    // /private/tmp/com.apple.launchd.xxx/org.xquartz:0
    if raw.starts_with('/') {
        let (_, tail) = raw.rsplit_once(':')?;
        let (display, screen) = parse_x11_display_number(tail)?;
        return Some(X11DisplaySpec {
            display,
            screen,
            unix_path: Some(std::path::PathBuf::from(raw)),
            host: None,
        });
    }
    let (host_part, tail) = raw.rsplit_once(':')?;
    let (display, screen) = parse_x11_display_number(tail)?;
    let host = host_part.trim();
    let host = if host.is_empty()
        || host.eq_ignore_ascii_case("unix")
        || host.ends_with("/unix")
    {
        None
    } else {
        Some(host.trim_matches(|c| c == '[' || c == ']').to_string())
    };
    Some(X11DisplaySpec {
        display,
        screen,
        unix_path: None,
        host,
    })
}

fn parse_x11_display_number(tail: &str) -> Option<(u32, u32)> {
    let mut parts = tail.split('.');
    let display: u32 = parts.next()?.parse().ok()?;
    let screen: u32 = match parts.next() {
        Some(value) => value.parse().ok()?,
        None => 0,
    };
    if parts.next().is_some() {
        return None;
    }
    Some((display, screen))
}

fn is_local_x11_host(host: &str) -> bool {
    matches!(host, "localhost" | "127.0.0.1" | "::1" | "[::1]" | "unix")
}

impl X11ForwardConfig {
    fn from_env() -> Self {
        let raw = std::env::var("DISPLAY").unwrap_or_default();
        let spec = parse_x11_display(&raw).unwrap_or_else(|| {
            crate::applog::info(
                "X11 转发：DISPLAY 未设置或无效，将尝试连接本机显示 :0（127.0.0.1:6000）",
            );
            X11DisplaySpec {
                display: 0,
                screen: 0,
                unix_path: None,
                host: None,
            }
        });
        let cookie = match x11_cookie_for_display(spec.display) {
            Some(cookie) => cookie,
            None => {
                crate::applog::info(
                    "X11 转发：未读取到当前显示的 Xauthority cookie，使用随机 MIT-MAGIC-COOKIE-1（本地 X Server 需允许访问）",
                );
                random_x11_cookie()
            }
        };
        let mut unix_paths = Vec::new();
        if let Some(path) = spec.unix_path {
            unix_paths.push(path);
        }
        let mut tcp_targets = Vec::new();
        let port = u16::try_from(spec.display)
            .ok()
            .and_then(|display| 6000u16.checked_add(display));
        match spec.host.as_deref() {
            Some(host) if !is_local_x11_host(host) => {
                if let Some(port) = port {
                    tcp_targets.push((host.to_string(), port));
                }
            }
            host => {
                let default_socket = std::path::PathBuf::from(format!(
                    "/tmp/.X11-unix/X{}",
                    spec.display
                ));
                if !unix_paths.contains(&default_socket) {
                    unix_paths.push(default_socket);
                }
                if let Some(port) = port {
                    let host = host
                        .filter(|host| !host.eq_ignore_ascii_case("unix"))
                        .unwrap_or("127.0.0.1");
                    tcp_targets.push((host.to_string(), port));
                }
            }
        }
        Self {
            display: spec.display,
            screen: spec.screen,
            protocol: "MIT-MAGIC-COOKIE-1".to_string(),
            cookie: encode_hex(&cookie),
            unix_paths,
            tcp_targets,
        }
    }
}

fn random_x11_cookie() -> Vec<u8> {
    use rand::RngCore;
    let mut cookie = vec![0u8; 16];
    rand::thread_rng().fill_bytes(&mut cookie);
    cookie
}

fn encode_hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut result = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(result, "{byte:02x}");
    }
    result
}

fn x11_cookie_for_display(display: u32) -> Option<Vec<u8>> {
    let mut candidates = Vec::new();
    if let Some(path) = std::env::var_os("XAUTHORITY") {
        candidates.push(std::path::PathBuf::from(path));
    }
    if let Ok(home) = std::env::var("HOME") {
        candidates.push(std::path::PathBuf::from(home).join(".Xauthority"));
    }
    if let Ok(home) = std::env::var("USERPROFILE") {
        candidates.push(std::path::PathBuf::from(home).join(".Xauthority"));
    }
    for path in candidates {
        let Ok(data) = std::fs::read(path) else {
            continue;
        };
        if let Some(cookie) = parse_x11_cookie(&data, display) {
            return Some(cookie);
        }
    }
    None
}

fn xauth_next_u16(data: &[u8], pos: &mut usize) -> Option<u16> {
    let end = pos.checked_add(2)?;
    let bytes = data.get(*pos..end)?;
    *pos = end;
    Some(u16::from_be_bytes([bytes[0], bytes[1]]))
}

fn xauth_next_field<'a>(data: &'a [u8], pos: &mut usize) -> Option<&'a [u8]> {
    let length = usize::from(xauth_next_u16(data, pos)?);
    let end = pos.checked_add(length)?;
    let field = data.get(*pos..end)?;
    *pos = end;
    Some(field)
}

/// Parse an Xauthority file and return the MIT-MAGIC-COOKIE-1 for the display.
///
/// Entry format: 16-bit family, then length-prefixed address, display number,
/// auth name and auth data (all big-endian, two-byte lengths).
fn parse_x11_cookie(data: &[u8], display: u32) -> Option<Vec<u8>> {
    let mut pos = 0usize;
    let mut fallback = None;
    while pos < data.len() {
        let _family = xauth_next_u16(data, &mut pos)?;
        let _address = xauth_next_field(data, &mut pos)?;
        let number = xauth_next_field(data, &mut pos)?;
        let name = xauth_next_field(data, &mut pos)?;
        let cookie = xauth_next_field(data, &mut pos)?;
        if name != b"MIT-MAGIC-COOKIE-1" || cookie.is_empty() {
            continue;
        }
        let number = String::from_utf8_lossy(number);
        let number = number.trim();
        let exact = number == display.to_string()
            || number == format!(":{display}")
            || number.ends_with(&format!(":{display}"));
        if exact {
            return Some(cookie.to_vec());
        }
        if fallback.is_none() {
            fallback = Some(cookie.to_vec());
        }
    }
    fallback
}

enum LocalX11Stream {
    #[cfg(unix)]
    Unix(tokio::net::UnixStream),
    Tcp(tokio::net::TcpStream),
}

impl tokio::io::AsyncRead for LocalX11Stream {
    fn poll_read(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &mut tokio::io::ReadBuf<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        match &mut *self {
            #[cfg(unix)]
            Self::Unix(stream) => std::pin::Pin::new(stream).poll_read(cx, buf),
            Self::Tcp(stream) => std::pin::Pin::new(stream).poll_read(cx, buf),
        }
    }
}

impl tokio::io::AsyncWrite for LocalX11Stream {
    fn poll_write(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &[u8],
    ) -> std::task::Poll<std::io::Result<usize>> {
        match &mut *self {
            #[cfg(unix)]
            Self::Unix(stream) => std::pin::Pin::new(stream).poll_write(cx, buf),
            Self::Tcp(stream) => std::pin::Pin::new(stream).poll_write(cx, buf),
        }
    }

    fn poll_flush(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        match &mut *self {
            #[cfg(unix)]
            Self::Unix(stream) => std::pin::Pin::new(stream).poll_flush(cx),
            Self::Tcp(stream) => std::pin::Pin::new(stream).poll_flush(cx),
        }
    }

    fn poll_shutdown(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        match &mut *self {
            #[cfg(unix)]
            Self::Unix(stream) => std::pin::Pin::new(stream).poll_shutdown(cx),
            Self::Tcp(stream) => std::pin::Pin::new(stream).poll_shutdown(cx),
        }
    }
}

async fn connect_local_x11(config: &X11ForwardConfig) -> std::io::Result<LocalX11Stream> {
    let mut last_error = None;
    #[cfg(unix)]
    for path in &config.unix_paths {
        match tokio::net::UnixStream::connect(path).await {
            Ok(stream) => return Ok(LocalX11Stream::Unix(stream)),
            Err(error) => last_error = Some(error),
        }
    }
    for (host, port) in &config.tcp_targets {
        match tokio::net::TcpStream::connect((host.as_str(), *port)).await {
            Ok(stream) => return Ok(LocalX11Stream::Tcp(stream)),
            Err(error) => last_error = Some(error),
        }
    }
    Err(last_error.unwrap_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::ConnectionRefused,
            "没有可用的本地 X11 显示连接地址",
        )
    }))
}

pub struct ClientHandler {
    host: String,
    port: u16,
    check: HostKeyCheck,
    /// 校验失败的具体原因（russh 只回 UnknownKey，需要单独带回给用户）
    rejection: Arc<Mutex<Option<String>>>,
    x11: Option<X11ForwardConfig>,
}

impl client::Handler for ClientHandler {
    type Error = russh::Error;

    async fn server_channel_open_x11(
        &mut self,
        channel: russh::Channel<client::Msg>,
        originator_address: &str,
        originator_port: u32,
        reply: client::ChannelOpenHandle,
        _session: &mut client::Session,
    ) -> Result<(), Self::Error> {
        let Some(config) = self.x11.clone() else {
            reply
                .reject(russh::ChannelOpenFailure::AdministrativelyProhibited)
                .await;
            return Ok(());
        };
        let origin = format!("{originator_address}:{originator_port}");
        crate::applog::info(&format!("收到 X11 转发通道 {origin}，连接本地 X Server"));
        reply.accept().await;
        tokio::spawn(async move {
            let mut local = match connect_local_x11(&config).await {
                Ok(stream) => stream,
                Err(error) => {
                    crate::applog::error(&format!(
                        "X11 转发连接本地 X Server 失败（{origin}）: {error}"
                    ));
                    let mut stream = channel.into_stream();
                    let _ = tokio::io::AsyncWriteExt::shutdown(&mut stream).await;
                    return;
                }
            };
            let mut remote = channel.into_stream();
            if let Err(error) = tokio::io::copy_bidirectional(&mut local, &mut remote).await {
                crate::applog::error(&format!("X11 转发通道结束（{origin}）: {error}"));
            }
        });
        Ok(())
    }

    async fn check_server_key(
        &mut self,
        server_public_key: &PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        let server_public_key = server_public_key.public_key();
        let mut changed = false;
        match russh::keys::check_known_hosts_path(
            &self.host,
            self.port,
            &server_public_key,
            &self.check.known_hosts,
        ) {
            Ok(true) => return Ok(true),
            Ok(false) => {} // 未知主机：走一次用户确认（TOFU）
            Err(russh::keys::Error::KeyChanged { .. }) => {
                // 同 IP 更换设备/密钥：仍然弹确认框，由用户决定是否覆盖旧条目。
                changed = true;
            }
            Err(e) => {
                *self.rejection.lock().unwrap() =
                    Some(format!("读取 known_hosts 失败：{e}"));
                return Ok(false);
            }
        }

        let fingerprint = server_public_key
            .fingerprint(russh::keys::ssh_key::HashAlg::Sha256)
            .to_string();
        let previous_fingerprint = if changed {
            russh::keys::known_hosts::known_host_keys_path(
                &self.host,
                self.port,
                &self.check.known_hosts,
            )
            .ok()
            .and_then(|keys| keys.into_iter().next())
            .map(|(_, key)| {
                key.fingerprint(russh::keys::ssh_key::HashAlg::Sha256)
                    .to_string()
            })
        } else {
            None
        };
        let rx = self.check.gate.register(&self.check.session_id);
        let prompt = HostKeyPrompt {
            session_id: self.check.session_id.clone(),
            host: self.host.clone(),
            port: self.port,
            key_type: server_public_key.algorithm().as_str().to_string(),
            fingerprint,
            known_hosts: self.check.known_hosts.display().to_string(),
            changed,
            previous_fingerprint,
        };
        (self.check.prompt)(&prompt);

        let accepted = match tokio::time::timeout(Duration::from_secs(120), rx).await {
            Ok(Ok(accept)) => accept,
            _ => {
                // 超时/通道断开：清掉槽位，避免残留 sender
                self.check.gate.cancel(&self.check.session_id);
                false
            }
        };

        if !accepted {
            *self.rejection.lock().unwrap() =
                Some("已取消主机密钥确认，连接中止".to_string());
            return Ok(false);
        }

        let write_result: Result<(), String> = if changed {
            replace_known_hosts_key(
                &self.host,
                self.port,
                &server_public_key,
                &self.check.known_hosts,
            )
        } else {
            russh::keys::known_hosts::learn_known_hosts_path(
                &self.host,
                self.port,
                &server_public_key,
                &self.check.known_hosts,
            )
            .map_err(|e| e.to_string())
        };
        if let Err(e) = write_result {
            *self.rejection.lock().unwrap() =
                Some(format!("写入 known_hosts 失败：{e}"));
            return Ok(false);
        }
        Ok(true)
    }
}

/// 将 russh 连接错误映射为友好提示：底层 IO 超时（WSA 10060 / Linux 110）统一为
/// AppError::ConnectTimeout（"连接超时，请重试"），其余保留原文。
fn connect_err(e: russh::Error, host: &str) -> AppError {
    match e {
        russh::Error::IO(io) => AppError::map_connect_io(io, host),
        other => AppError::Connection(other.to_string()),
    }
}

/// SSH client 句柄共享槽位：终端流与 SFTP 通道共用（close 时取走并断开）
pub type SshHandleSlot = std::sync::Arc<tokio::sync::Mutex<Option<client::Handle<ClientHandler>>>>;

pub struct SshStream {
    write_half: Option<russh::ChannelWriteHalf<russh::client::Msg>>,
    session: SshHandleSlot,
}

impl SshStream {
    #[allow(clippy::too_many_arguments)]
    pub async fn connect(
        host: &str,
        port: u16,
        username: &str,
        password: Option<String>,
        private_key: Option<String>,
        private_key_passphrase: Option<String>,
        cols: u32,
        rows: u32,
        on_output: OutputSink,
        on_closed: ClosedSignal,
        host_key: HostKeyCheck,
        x11_forwarding: bool,
    ) -> AppResult<Self> {
        let mut preferred = Preferred::default();
        preferred.kex.to_mut().extend([
            ssh_kex::DH_G14_SHA1,
            ssh_kex::DH_GEX_SHA1,
            ssh_kex::DH_G1_SHA1,
        ]);
        preferred.cipher.to_mut().extend([
            ssh_cipher::AES_192_CBC,
            ssh_cipher::AES_128_CBC,
            ssh_cipher::AES_256_CBC,
            ssh_cipher::TRIPLE_DES_CBC,
        ]);
        preferred
            .mac
            .to_mut()
            .extend([ssh_mac::HMAC_SHA1_ETM, ssh_mac::HMAC_SHA1]);
        let config = std::sync::Arc::new(client::Config {
            preferred,
            inactivity_timeout: Some(Duration::from_secs(60)),
            keepalive_interval: Some(Duration::from_secs(30)),
            ..Default::default()
        });
        let rejection = Arc::new(Mutex::new(None));
        let x11 = x11_forwarding.then(X11ForwardConfig::from_env);
        let handler = ClientHandler {
            host: host.to_string(),
            port,
            check: host_key,
            rejection: rejection.clone(),
            x11: x11.clone(),
        };
        let mut handle = match client::connect(config, (host, port), handler).await {
            Ok(handle) => handle,
            Err(e) => {
                // 主机密钥校验失败时带回具体原因（russh 只报 UnknownKey）
                return Err(match rejection.lock().unwrap().take() {
                    Some(reason) => AppError::Connection(reason),
                    None => connect_err(e, host),
                });
            }
        };

        Self::authenticate(&mut handle, username, password, private_key, private_key_passphrase).await?;

        let channel = handle.channel_open_session().await
            .map_err(|e| AppError::Connection(e.to_string()))?;
        channel.request_pty(false, "xterm-256color", cols, rows, 0, 0, &[]).await
            .map_err(|e| AppError::Connection(e.to_string()))?;
        if let Some(x11) = x11.as_ref() {
            channel
                .request_x11(
                    false,
                    false,
                    &x11.protocol,
                    &x11.cookie,
                    x11.screen,
                )
                .await
                .map_err(|e| AppError::Connection(e.to_string()))?;
            crate::applog::info(&format!(
                "X11 转发已启用（本地显示 :{}，屏幕 {}）",
                x11.display, x11.screen
            ));
        }
        channel.request_shell(false).await
            .map_err(|e| AppError::Connection(e.to_string()))?;

        let (mut read_half, write_half) = channel.split();
        tokio::spawn(async move {
            loop {
                let msg = read_half.wait().await;
                match msg {
                    // ExtendedData is stderr; merge it into terminal output.
                    Some(russh::ChannelMsg::Data { data })
                    | Some(russh::ChannelMsg::ExtendedData { data, .. }) => on_output(&data),
                    Some(russh::ChannelMsg::ExitStatus { .. })
                    | Some(russh::ChannelMsg::Eof)
                    | Some(russh::ChannelMsg::Close) => break,
                    Some(_) => {}
                    None => break,
                }
            }
            on_closed();
        });

        Ok(SshStream {
            write_half: Some(write_half),
            session: std::sync::Arc::new(tokio::sync::Mutex::new(Some(handle))),
        })
    }

    /// 句柄槽位（供 SFTP 等子系统在既有 SSH 连接上开新 channel）
    /// 句柄槽位（供 SFTP 等子系统在既有 SSH 连接上开新 channel）
    pub fn handle_slot(&self) -> SshHandleSlot {
        self.session.clone()
    }

    /// 启动 SOCKS5 动态代理（仅 127.0.0.1，无认证）：会话关闭后自动停止。
    pub fn start_socks5(
        &self,
        session_id: String,
        cfg: crate::profile::Socks5Config,
        runtime: Arc<crate::runtime::CoreRuntime>,
    ) {
        crate::protocol::socks5::start(self.session.clone(), session_id, cfg, runtime);
    }

    /// 启动 SSH 本地端口转发：为每条转发在本地监听，收到连接后经既有 SSH
    /// 连接开 direct-tcpip 通道，再双向转发字节。绑定/开通道失败写入应用日志。
    pub fn start_forwards(
        &self,
        session_id: String,
        forwards: Vec<crate::profile::PortForward>,
        runtime: Arc<crate::runtime::CoreRuntime>,
    ) {
        for (index, f) in forwards
            .into_iter()
            .filter(|f| f.is_valid())
            .enumerate()
        {
            let slot = self.session.clone();
            let listen = f.listen_addr();
            let (target_host, target_port) = f.target();
            let runtime = runtime.clone();
            let session_id = session_id.clone();
            tokio::spawn(async move {
                use crate::netstatus::NetworkState;
                let listener = match tokio::net::TcpListener::bind(&listen).await {
                    Ok(listener) => listener,
                    Err(e) => {
                        let message = format!("监听失败: {e}");
                        crate::applog::error(&format!("端口转发监听失败 {listen}: {e}"));
                        if runtime.network.set_forward_state(
                            &session_id,
                            index,
                            NetworkState::Failed,
                            Some(message),
                        ) {
                            runtime.publish_network_status(&session_id);
                        }
                        return;
                    }
                };
                if runtime.network.set_forward_state(
                    &session_id,
                    index,
                    NetworkState::Listening,
                    None,
                ) {
                    runtime.publish_network_status(&session_id);
                }
                crate::applog::info(&format!("端口转发已启动 {listen} -> {target_host}:{target_port}"));
                loop {
                    let (mut inbound, peer) = match listener.accept().await {
                        Ok(pair) => pair,
                        Err(e) => {
                            crate::applog::error(&format!("端口转发接受连接失败 {listen}: {e}"));
                            if runtime.network.set_forward_state(
                                &session_id,
                                index,
                                NetworkState::Failed,
                                Some(format!("接受连接失败: {e}")),
                            ) {
                                runtime.publish_network_status(&session_id);
                            }
                            break;
                        }
                    };
                    let slot = slot.clone();
                    let host = target_host.clone();
                    let origin_addr = peer.ip().to_string();
                    let origin_port = peer.port() as u32;
                    tokio::spawn(async move {
                        // russh 的 Handle 不可 clone，只在开通道期间短暂持锁
                        let opened = {
                            let guard = slot.lock().await;
                            match guard.as_ref() {
                                Some(handle) => handle
                                    .channel_open_direct_tcpip(
                                        host.clone(),
                                        target_port as u32,
                                        origin_addr,
                                        origin_port,
                                    )
                                    .await,
                                None => return,
                            }
                        };
                        let channel = match opened {
                            Ok(channel) => channel,
                            Err(e) => {
                                crate::applog::error(&format!("端口转发打开通道失败 {host}:{target_port}: {e}"));
                                return;
                            }
                        };
                        let mut outbound = channel.into_stream();
                        let _ = tokio::io::copy_bidirectional(&mut inbound, &mut outbound).await;
                    });
                }
            });
        }
    }

    async fn authenticate(
        handle: &mut client::Handle<ClientHandler>,
        username: &str,
        password: Option<String>,
        private_key: Option<String>,
        private_key_passphrase: Option<String>,
    ) -> AppResult<()> {
        if let Some(key_path) = private_key {
            let key = russh::keys::load_secret_key(&key_path, private_key_passphrase.as_deref())
                .map_err(|e| AppError::AuthFailed(e.to_string()))?;
            let result = handle
                .authenticate_publickey(username, PrivateKeyWithHashAlg::new(std::sync::Arc::new(key), None))
                .await
                .map_err(|e| AppError::Connection(e.to_string()))?;
            if !result.success() {
                return Err(AppError::AuthFailed("public key authentication failed".into()));
            }
            return Ok(());
        }
        if let Some(password) = password {
            let result = handle.authenticate_password(username, password).await
                .map_err(|e| AppError::Connection(e.to_string()))?;
            if !result.success() {
                return Err(AppError::AuthFailed("password authentication failed".into()));
            }
            return Ok(());
        }
        Err(AppError::AuthFailed("no auth method provided".into()))
    }
}

#[async_trait]
impl TerminalStream for SshStream {
    async fn write(&mut self, data: &[u8]) -> AppResult<()> {
        let half = self.write_half.as_ref().ok_or_else(|| AppError::Connection("closed".into()))?;
        half.data(data).await
            .map_err(|e| AppError::Connection(e.to_string()))
    }

    async fn resize(&mut self, cols: u32, rows: u32) -> AppResult<()> {
        let half = self.write_half.as_ref().ok_or_else(|| AppError::Connection("closed".into()))?;
        half.window_change(cols, rows, 0, 0).await
            .map_err(|e| AppError::Connection(e.to_string()))
    }

    async fn close(&mut self) -> AppResult<()> {
        if let Some(half) = self.write_half.take() {
            let _ = half.close().await;
        }
        let mut guard = self.session.lock().await;
        if let Some(handle) = guard.take() {
            let _ = handle.disconnect(russh::Disconnect::ByApplication, "", "English").await;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_common_x11_display_forms() {
        let local = parse_x11_display(":0").unwrap();
        assert_eq!((local.display, local.screen, local.host), (0, 0, None));
        let tcp = parse_x11_display("localhost:10.2").unwrap();
        assert_eq!((tcp.display, tcp.screen), (10, 2));
        assert_eq!(tcp.host.as_deref(), Some("localhost"));
        let path = parse_x11_display("/private/tmp/com.apple.launchd.x/org.xquartz:0")
            .unwrap();
        assert_eq!(path.display, 0);
        assert_eq!(
            path.unix_path.as_deref(),
            Some(std::path::Path::new(
                "/private/tmp/com.apple.launchd.x/org.xquartz:0"
            ))
        );
        assert!(parse_x11_display("").is_none());
        assert!(parse_x11_display("localhost").is_none());
    }

    fn xauth_entry(display: &str, name: &str, cookie: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&256u16.to_be_bytes()); // FamilyLocal
        for field in [b"localhost".as_slice(), display.as_bytes(), name.as_bytes(), cookie] {
            out.extend_from_slice(&(field.len() as u16).to_be_bytes());
            out.extend_from_slice(field);
        }
        out
    }

    #[test]
    fn parses_xauthority_cookie_for_display() {
        let cookie = [0x11u8; 16];
        let mut data = xauth_entry("1", "MIT-MAGIC-COOKIE-1", &[0x22; 16]);
        data.extend(xauth_entry("0", "MIT-MAGIC-COOKIE-1", &cookie));
        assert_eq!(parse_x11_cookie(&data, 0), Some(cookie.to_vec()));
        assert_eq!(parse_x11_cookie(&data, 1), Some(vec![0x22; 16]));
        assert_eq!(parse_x11_cookie(&data[..data.len() - 2], 0), None);
        assert_eq!(parse_x11_cookie(&[], 0), None);
    }

    #[tokio::test]
    async fn connects_to_local_x11_tcp_target() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let accept = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            tokio::io::AsyncWriteExt::write_all(&mut stream, b"X11").await.unwrap();
        });
        let config = X11ForwardConfig {
            display: 0,
            screen: 0,
            protocol: "MIT-MAGIC-COOKIE-1".into(),
            cookie: "00".into(),
            unix_paths: Vec::new(),
            tcp_targets: vec![("127.0.0.1".into(), addr.port())],
        };
        let mut local = connect_local_x11(&config).await.unwrap();
        let mut buf = [0u8; 3];
        tokio::io::AsyncReadExt::read_exact(&mut local, &mut buf)
            .await
            .unwrap();
        assert_eq!(&buf, b"X11");
        accept.await.unwrap();
    }

    #[test]
    fn gate_accepts_matching_decision() {
        let gate = HostKeyGate::default();
        let mut rx = gate.register("s1");
        assert!(gate.resolve("s1", true));
        assert_eq!(rx.try_recv(), Ok(true));
    }

    #[tokio::test]
    async fn gate_delivers_rejection() {
        let gate = HostKeyGate::default();
        let rx = gate.register("s2");
        assert!(gate.resolve("s2", false));
        assert_eq!(rx.await, Ok(false));
    }

    #[test]
    fn gate_cancel_counts_as_reject() {
        let gate = HostKeyGate::default();
        let mut rx = gate.register("s3");
        gate.cancel("s3");
        assert_eq!(rx.try_recv(), Ok(false));
    }

    #[test]
    fn unknown_decision_is_ignored() {
        let gate = HostKeyGate::default();
        assert!(!gate.resolve("missing", true));
    }

    #[test]
    fn changed_host_key_replaces_old_entries_only() {
        let dir = std::env::temp_dir().join(format!(
            "xtshell-known-hosts-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("known_hosts");
        let old_key = russh::keys::PublicKey::from_openssh(
            "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIJdD7y3aLq454yWBdwLWbieU1ebz9/cu7/QEXn9OIeZJ",
        )
        .unwrap();
        let new_key = russh::keys::PublicKey::from_openssh(
            "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIA6rWI3G1sz07DnfFlrouTcysQlj2P+jpNSOEWD9OJ3X",
        )
        .unwrap();
        let other_line = format!("other.example {}\n", new_key.to_openssh().unwrap());
        let old_line = format!("[example.com]:2222 {}\n", old_key.to_openssh().unwrap());
        std::fs::write(&path, format!("{other_line}# comment\n{old_line}{old_line}")).unwrap();

        assert!(matches!(
            russh::keys::known_hosts::check_known_hosts_path(
                "example.com",
                2222,
                &new_key,
                &path
            ),
            Err(russh::keys::Error::KeyChanged { .. })
        ));
        replace_known_hosts_key("example.com", 2222, &new_key, &path).unwrap();
        assert!(russh::keys::known_hosts::check_known_hosts_path(
            "example.com",
            2222,
            &new_key,
            &path
        )
        .unwrap());
        let updated = std::fs::read_to_string(&path).unwrap();
        assert!(updated.contains("other.example "));
        assert!(updated.contains("# comment"));
        assert!(!updated.contains(&old_key.to_openssh().unwrap()));
        assert_eq!(updated.lines().count(), 3);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn changed_host_key_prompts_with_old_fingerprint_and_overwrites_on_accept() {
        use std::io::Write;

        let dir = std::env::temp_dir().join(format!(
            "xtshell-known-hosts-handler-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("known_hosts");
        let old_key = russh::keys::PublicKey::from_openssh(
            "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIJdD7y3aLq454yWBdwLWbieU1ebz9/cu7/QEXn9OIeZJ",
        )
        .unwrap();
        let new_key = russh::keys::PublicKey::from_openssh(
            "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIA6rWI3G1sz07DnfFlrouTcysQlj2P+jpNSOEWD9OJ3X",
        )
        .unwrap();
        let mut file = std::fs::File::create(&path).unwrap();
        writeln!(file, "example.com {}", old_key.to_openssh().unwrap()).unwrap();
        drop(file);

        let gate = Arc::new(HostKeyGate::default());
        let seen = Arc::new(Mutex::new(None::<HostKeyPrompt>));
        let seen_for_prompt = seen.clone();
        let prompt: HostKeyPromptFn = Arc::new(move |p| {
            *seen_for_prompt.lock().unwrap() = Some(p.clone());
        });
        let mut handler = ClientHandler {
            host: "example.com".into(),
            port: 22,
            check: HostKeyCheck {
                known_hosts: path.clone(),
                session_id: "s-changed".into(),
                gate: gate.clone(),
                prompt,
            },
            rejection: Arc::new(Mutex::new(None)),
            x11: None,
        };
        let key = PublicKeyOrCertificate::from(new_key.clone());
        let task = tokio::spawn(async move {
            <ClientHandler as client::Handler>::check_server_key(&mut handler, &key).await
        });

        for _ in 0..200 {
            if seen.lock().unwrap().is_some() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        let prompt = seen.lock().unwrap().clone().expect("host key prompt not sent");
        assert!(prompt.changed);
        assert_eq!(prompt.key_type, new_key.algorithm().as_str());
        assert_eq!(
            prompt.previous_fingerprint.as_deref(),
            Some(old_key.fingerprint(russh::keys::ssh_key::HashAlg::Sha256).to_string().as_str())
        );
        assert!(gate.resolve("s-changed", true));
        assert!(task.await.unwrap().unwrap());
        assert!(russh::keys::known_hosts::check_known_hosts_path(
            "example.com",
            22,
            &new_key,
            &path
        )
        .unwrap());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
