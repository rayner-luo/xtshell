use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

use russh::client;
use tokio::sync::mpsc as tokio_mpsc;

struct AcceptAllHostKeys;

impl client::Handler for AcceptAllHostKeys {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        _server_public_key: &russh::keys::PublicKey,
    ) -> Result<bool, Self::Error> {
        // POC only: host key verification / known_hosts is not wired yet.
        Ok(true)
    }
}

pub struct SshTransport {
    pub input_tx: Sender<Vec<u8>>,
    pub output_rx: Receiver<Vec<u8>>,
    pub status_rx: Receiver<String>,
    pub resize_tx: tokio_mpsc::UnboundedSender<(u32, u32)>,
    pub _runtime: tokio::runtime::Runtime,
}

impl SshTransport {
    pub fn connect(
        ctx: egui::Context,
        host: String,
        port: u16,
        username: String,
        password: String,
    ) -> Result<Self, String> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .map_err(|e| format!("创建 SSH runtime 失败: {e}"))?;

        let (input_tx, input_rx) = mpsc::channel::<Vec<u8>>();
        let (output_tx, output_rx) = mpsc::channel::<Vec<u8>>();
        let (status_tx, status_rx) = mpsc::channel::<String>();
        let (tokio_in_tx, mut tokio_in_rx) = tokio_mpsc::unbounded_channel::<Vec<u8>>();
        let (resize_tx, mut resize_rx) = tokio_mpsc::unbounded_channel::<(u32, u32)>();

        std::thread::Builder::new()
            .name("ssh-input-bridge".to_string())
            .spawn(move || {
                for bytes in input_rx {
                    if tokio_in_tx.send(bytes).is_err() {
                        break;
                    }
                }
            })
            .map_err(|e| format!("启动 SSH 输入桥接线程失败: {e}"))?;

        runtime.spawn(async move {
            let config = Arc::new(client::Config {
                inactivity_timeout: None,
                keepalive_interval: Some(Duration::from_secs(30)),
                ..Default::default()
            });
            let connect_result =
                client::connect(config, (host.as_str(), port), AcceptAllHostKeys).await;
            let mut handle = match connect_result {
                Ok(handle) => handle,
                Err(err) => {
                    let _ = status_tx.send(format!("SSH 连接失败: {err}"));
                    return;
                }
            };
            match handle
                .authenticate_password(username.as_str(), password.as_str())
                .await
            {
                Ok(auth) if auth.success() => {}
                Ok(_) => {
                    let _ = status_tx.send("SSH 认证失败".to_string());
                    return;
                }
                Err(err) => {
                    let _ = status_tx.send(format!("SSH 认证失败: {err}"));
                    return;
                }
            }
            let channel = match handle.channel_open_session().await {
                Ok(channel) => channel,
                Err(err) => {
                    let _ = status_tx.send(format!("SSH 打开会话失败: {err}"));
                    return;
                }
            };
            if let Err(err) = channel
                .request_pty(false, "xterm-256color", 80, 24, 0, 0, &[])
                .await
            {
                let _ = status_tx.send(format!("SSH 请求 PTY 失败: {err}"));
                return;
            }
            if let Err(err) = channel.request_shell(false).await {
                let _ = status_tx.send(format!("SSH 启动 shell 失败: {err}"));
                return;
            }

            let (mut read_half, write_half) = channel.split();

            let read_ctx = ctx.clone();
            let read_status = status_tx.clone();
            tokio::spawn(async move {
                while let Some(msg) = read_half.wait().await {
                    match msg {
                        russh::ChannelMsg::Data { data }
                        | russh::ChannelMsg::ExtendedData { data, .. } => {
                            if output_tx.send(data.to_vec()).is_err() {
                                break;
                            }
                            read_ctx.request_repaint();
                        }
                        russh::ChannelMsg::ExitStatus { .. }
                        | russh::ChannelMsg::Eof
                        | russh::ChannelMsg::Close => break,
                        _ => {}
                    }
                }
                let _ = read_status.send("SSH 连接已断开".to_string());
                read_ctx.request_repaint();
            });

            tokio::spawn(async move {
                loop {
                    tokio::select! {
                        Some(bytes) = tokio_in_rx.recv() => {
                            if write_half.data(&bytes[..]).await.is_err() {
                                break;
                            }
                        }
                        Some((cols, rows)) = resize_rx.recv() => {
                            if write_half.window_change(cols, rows, 0, 0).await.is_err() {
                                break;
                            }
                        }
                        else => break,
                    }
                }
            });

            log::info!("SSH connected {username}@{host}:{port}");
            let _ = status_tx.send(format!("SSH 已连接 {username}@{host}:{port}"));
            // Keep the russh handle alive for the lifetime of the runtime.
            std::future::pending::<()>().await;
            drop(handle);
        });

        Ok(Self {
            input_tx,
            output_rx,
            status_rx,
            resize_tx,
            _runtime: runtime,
        })
    }
}
