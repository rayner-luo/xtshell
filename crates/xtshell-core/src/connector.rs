use std::sync::Arc;

use crate::error::{AppError, AppResult};
use crate::events::{AuthFailedEvent, EventSink};
use crate::profile::SharedProfiles;
use crate::protocol::{local, serial, ssh, telnet, ClosedSignal, OutputSink, TerminalStream};
use crate::runtime::CoreRuntime;
use crate::session::manager::{SessionConfig, SessionId, SharedManager};
use crate::zmodem::ZmodemState;

/// Connects a session with the transport selected by `cfg` and attaches the stream.
/// Events are delivered through the runtime's EventSink; host key prompts go through
/// the same sink and decisions are resolved via `runtime.host_key_gate`.
pub async fn connect_session(
    runtime: Arc<CoreRuntime>,
    mgr: SharedManager,
    id: SessionId,
    cfg: SessionConfig,
) {
    let events = runtime.events.clone();
    let base_sink = make_output_sink(events.clone(), mgr.clone(), id.clone());
    let sink = make_zmodem_sink(runtime.clone(), base_sink, id.clone());
    let closed = make_closed_signal(runtime.clone(), mgr.clone(), id.clone());

    let prompt_events = events.clone();
    let host_key = ssh::HostKeyCheck {
        known_hosts: runtime.known_hosts.clone(),
        session_id: id.clone(),
        gate: runtime.host_key_gate.clone(),
        prompt: Arc::new(move |prompt| prompt_events.host_key_prompt(prompt)),
    };

    if cfg.protocol == "ssh" {
        runtime
            .network
            .register_config(&id, &cfg.forwards, cfg.socks5.as_ref());
        runtime.publish_network_status(&id);
    }

    let result: Result<Box<dyn TerminalStream>, AppError> = match cfg.protocol.as_str() {
        "ssh" => match ssh::SshStream::connect(
            &cfg.host.clone().unwrap_or_default(),
            cfg.port.unwrap_or(22),
            &cfg.username.clone().unwrap_or_default(),
            cfg.password.clone(),
            cfg.private_key.clone(),
            cfg.private_key_passphrase.clone(),
            80,
            24,
            sink,
            closed,
            host_key,
            cfg.x11_forwarding,
        )
        .await
        {
            Ok(stream) => {
                // SFTP：注入句柄槽位（在既有 SSH 连接上开 sftp subsystem channel）
                let slot = stream.handle_slot();
                runtime.sftp.register_handle(&id, slot);
                // 本地端口转发（仅 SSH）：连接成功后启动本地监听
                stream.start_forwards(id.clone(), cfg.forwards.clone(), runtime.clone());
                // SOCKS5 动态代理（仅 SSH，仅回环监听）
                if let Some(socks5) = cfg.socks5.clone() {
                    stream.start_socks5(id.clone(), socks5, runtime.clone());
                }
                Ok(Box::new(stream))
            }
            Err(e) => Err(e),
        },
        "telnet" => telnet::TelnetStream::connect(
            &cfg.host.clone().unwrap_or_default(),
            cfg.port.unwrap_or(23),
            cfg.username.clone(),
            cfg.password.clone(),
            sink,
            closed,
        )
        .await
        .map(|s| Box::new(s) as Box<dyn TerminalStream>),
        "serial" => {
            // Windows 串口驱动（尤其蓝牙虚拟 COM）的 CreateFile/SetCommState
            // 可能长时间阻塞。不能把它直接放在 Tokio worker 上：阻塞两个 worker
            // 后，egui 线程里的 rt.block_on(档案启动) 也会卡住，表现为程序无响应。
            // 放到 blocking 线程池，并给 UI 一个明确的超时错误。
            let path = cfg.serial_port.clone().unwrap_or_default();
            let task_path = path.clone();
            let baud = cfg.baud_rate.unwrap_or(9600);
            let data_bits = cfg.data_bits;
            let stop_bits = cfg.stop_bits;
            let parity = cfg.parity.clone();
            let opened = tokio::time::timeout(
                std::time::Duration::from_secs(10),
                tokio::task::spawn_blocking(move || {
                    serial::SerialConn::open(
                        &task_path,
                        baud,
                        data_bits,
                        stop_bits,
                        parity.as_deref(),
                        sink,
                        closed,
                    )
                }),
            )
            .await;
            match opened {
                Ok(Ok(result)) => {
                    result.map(|s| Box::new(s) as Box<dyn TerminalStream>)
                }
                Ok(Err(err)) => Err(AppError::Connection(format!(
                    "串口打开任务失败: {err}"
                ))),
                Err(_) => Err(AppError::Connection(format!(
                    "打开串口 {path} 超时（10 秒）"
                ))),
            }
        }
        "local" => local::LocalPtyStream::open(
            cfg.shell.as_deref(),
            cfg.shell_args.as_deref(),
            80,
            24,
            sink,
            closed,
        )
        .map(|s| Box::new(s) as Box<dyn TerminalStream>),
        other => Err(AppError::UnsupportedProtocol(other.to_string())),
    };

    match result {
        Ok(stream) => {
            let mut guard = mgr.lock().await;
            let _ = guard.attach_stream(&id, stream);
            drop(guard);
            events.session_connected(&id);
            events.sessions_changed();
        }
        Err(e) => {
            let mut guard = mgr.lock().await;
            let _ = guard.inject_output_no_sink(&id, format!("{}\r\n", e).as_bytes());
            let _ = guard.mark_closed(&id);
            drop(guard);
            if runtime.network.mark_session_failed(&id, &e.to_string()) {
                runtime.publish_network_status(&id);
            }
            events.session_error(&id, &e.to_string());
            // 认证失败且凭据来自档案：额外通知前端重输（其余错误不回弹输入框）
            if let AppError::AuthFailed(message) = &e {
                if let Some(profile_id) = cfg.profile_id.clone() {
                    events.session_auth_failed(
                        &id,
                        &AuthFailedEvent {
                            session_id: id.clone(),
                            profile_id,
                            message: message.clone(),
                        },
                    );
                }
            }
            events.sessions_changed();
        }
    }
}

/// Creates a session and starts its connector task. Used by Tauri commands and MCP.
pub async fn create_session(
    runtime: Arc<CoreRuntime>,
    mgr: SharedManager,
    config: SessionConfig,
) -> SessionId {
    let id = mgr.lock().await.create(config.clone());
    runtime.events.sessions_changed();
    let id2 = id.clone();
    tokio::spawn(connect_session(runtime, mgr, id2, config));
    id
}

/// 从已保存 profile 启动会话（Tauri command 与 MCP 共用）。
/// 已保存凭据由 build_session_config 自动解密；显式参数仅作覆盖。
pub async fn launch_from_profile(
    runtime: Arc<CoreRuntime>,
    profiles: SharedProfiles,
    mgr: SharedManager,
    id: String,
    password: Option<String>,
    passphrase: Option<String>,
    private_key: Option<String>,
) -> AppResult<SessionId> {
    let mut config = profiles
        .lock()
        .await
        .build_session_config(&id)?;
    if password.is_some() {
        config.password = password;
    }
    if passphrase.is_some() {
        config.private_key_passphrase = passphrase;
    }
    if private_key.is_some() {
        config.private_key = private_key;
    }
    Ok(create_session(runtime, mgr, config).await)
}

fn make_output_sink(events: Arc<dyn EventSink>, mgr: SharedManager, id: SessionId) -> OutputSink {
    // 每个 chunk 单独 spawn 去抢 manager 锁会让落盘顺序与到达顺序脱钩：
    // 终端事件在读任务里同步发出（顺序正确），而缓冲/日志由并发任务写入，
    // 谁先拿到锁不确定。改为一条有序队列 + 单一消费者：sink 只投递（不取锁，
    // 仍满足回调契约），由消费者按到达顺序落缓冲与日志。
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Vec<u8>>();
    let mgr2 = mgr.clone();
    let id2 = id.clone();
    tokio::spawn(async move {
        while let Some(owned) = rx.recv().await {
            let mut g = mgr2.lock().await;
            let _ = g.inject_output_no_sink(&id2, &owned);
        }
    });
    Arc::new(move |data: &[u8]| {
        events.session_output(&id, data);
        let _ = tx.send(data.to_vec());
    })
}

/// ZMODEM 预过滤：检测起始序列并分流；透传部分交给基础 sink
fn make_zmodem_sink(runtime: Arc<CoreRuntime>, base: OutputSink, id: SessionId) -> OutputSink {
    let events = runtime.events.clone();
    Arc::new(move |data: &[u8]| {
        let entry = ZmodemState::entry(&runtime.zmodem, &id);
        let (passthrough, detected) = entry.lock().unwrap().feed(data);
        if detected {
            crate::zmodem::on_detected(&*events, &id);
        }
        if !passthrough.is_empty() {
            base(&passthrough);
        }
    })
}

fn make_closed_signal(
    runtime: Arc<CoreRuntime>,
    mgr: SharedManager,
    id: SessionId,
) -> ClosedSignal {
    let events = runtime.events.clone();
    Box::new(move || {
        events.session_state(&id, "closed");
        events.sessions_changed();
        // 会话关闭：复位 zmodem 模式并终止泵；SFTP 会话一并失效
        crate::zmodem::reset_on_close(&runtime.zmodem, &id);
        crate::sftp::reset_on_close(&runtime.sftp, &id);
        runtime.network.remove_session(&id);
        // 若主机密钥确认仍在等待，按拒绝收敛
        runtime.host_key_gate.cancel(&id);
        let mgr2 = mgr.clone();
        let id2 = id.clone();
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn(async move {
                let mut g = mgr2.lock().await;
                let _ = g.mark_closed(&id2);
            });
        } else {
            // Local PTY closed callbacks can run on a dedicated waiter thread
            // outside any Tokio runtime; spawn a tiny runtime for the mark.
            std::thread::spawn(move || {
                if let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    runtime.block_on(async move {
                        let mut g = mgr2.lock().await;
                        let _ = g.mark_closed(&id2);
                    });
                }
            });
        }
    })
}
