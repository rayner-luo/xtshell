use std::collections::{BTreeSet, HashMap};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::theme::{dialog_button, dialog_footer};
use super::*;

const DIAGNOSTIC_CONCURRENCY: usize = 64;
const DIAGNOSTIC_DEFAULT_TIMEOUT_MS: u64 = 1000;
const DIAGNOSTIC_MIN_TIMEOUT_MS: u64 = 100;
const DIAGNOSTIC_MAX_TIMEOUT_MS: u64 = 10_000;
const DIAGNOSTIC_INPUT_WIDTH: f32 = 360.0;
const DIAGNOSTIC_RESULTS_HEIGHT: f32 = 280.0;
const RESULT_COL_PORT: f32 = 68.0;
const RESULT_COL_STATUS: f32 = 84.0;
const RESULT_COL_ELAPSED: f32 = 88.0;
const RESULT_COL_DETAIL: f32 = 300.0;

#[derive(Clone, Debug, PartialEq, Eq)]
enum PortStatus {
    Pending,
    Open,
    Closed,
    Timeout,
    Error(String),
}

struct PortResult {
    port: u16,
    status: PortStatus,
    elapsed_ms: Option<u64>,
}

enum DiagEvent {
    Result {
        port: u16,
        status: PortStatus,
        elapsed_ms: u64,
    },
    Finished {
        cancelled: bool,
        error: Option<String>,
    },
}

pub(super) struct DiagnosticsDialog {
    target: String,
    ports_input: String,
    timeout_ms: String,
    entries: Vec<PortResult>,
    port_indices: HashMap<u16, usize>,
    completed: usize,
    total: usize,
    running: bool,
    cancelled: bool,
    error: Option<String>,
    receiver: Option<Receiver<DiagEvent>>,
    cancel_tx: Option<tokio::sync::watch::Sender<bool>>,
}

impl DiagnosticsDialog {
    pub(super) fn new() -> Self {
        Self {
            target: String::new(),
            ports_input: String::new(),
            timeout_ms: DIAGNOSTIC_DEFAULT_TIMEOUT_MS.to_string(),
            entries: Vec::new(),
            port_indices: HashMap::new(),
            completed: 0,
            total: 0,
            running: false,
            cancelled: false,
            error: None,
            receiver: None,
            cancel_tx: None,
        }
    }

    fn poll_events(&mut self) {
        let mut finished = None;
        if let Some(receiver) = self.receiver.as_ref() {
            while let Ok(event) = receiver.try_recv() {
                match event {
                    DiagEvent::Result {
                        port,
                        status,
                        elapsed_ms,
                    } => {
                        if let Some(index) = self.port_indices.get(&port).copied() {
                            if let Some(entry) = self.entries.get_mut(index) {
                                if entry.status == PortStatus::Pending {
                                    entry.status = status;
                                    entry.elapsed_ms = Some(elapsed_ms);
                                    self.completed = self.completed.saturating_add(1);
                                }
                            }
                        }
                    }
                    DiagEvent::Finished { cancelled, error } => {
                        finished = Some((cancelled, error));
                    }
                }
            }
        }
        if let Some((cancelled, error)) = finished {
            self.running = false;
            self.cancelled = cancelled;
            self.receiver = None;
            self.cancel_tx = None;
            if let Some(error) = error {
                self.error = Some(error);
                self.entries.clear();
                self.port_indices.clear();
                self.completed = 0;
                self.total = 0;
            }
        }
    }

    fn stop(&mut self) {
        if !self.running {
            return;
        }
        // Absorb any results already queued before switching the button back
        // to Start, then detach the old scan. Its tasks still observe the
        // cancellation signal and wind down in the background.
        self.poll_events();
        if !self.running {
            return;
        }
        if let Some(cancel) = self.cancel_tx.take() {
            let _ = cancel.send(true);
        }
        self.receiver = None;
        self.running = false;
        self.cancelled = true;
    }

    fn clear(&mut self) {
        if self.running {
            return;
        }
        self.entries.clear();
        self.port_indices.clear();
        self.completed = 0;
        self.total = 0;
        self.cancelled = false;
        self.error = None;
        self.receiver = None;
        self.cancel_tx = None;
    }

    fn start(&mut self, ctx: &egui::Context, runtime: &tokio::runtime::Runtime) {
        if self.running {
            return;
        }
        self.error = None;
        self.cancelled = false;
        let target = normalize_target(&self.target);
        if target.is_empty() {
            self.error = Some(tr("请输入目标 IP 地址或主机名").to_string());
            return;
        }
        let ports = match parse_ports(&self.ports_input) {
            Ok(ports) => ports,
            Err(error) => {
                self.error = Some(error);
                return;
            }
        };
        let timeout_ms: u64 = match self.timeout_ms.trim().parse() {
            Ok(value)
                if (DIAGNOSTIC_MIN_TIMEOUT_MS..=DIAGNOSTIC_MAX_TIMEOUT_MS).contains(&value) =>
            {
                value
            }
            _ => {
                self.error = Some(tf(
                    "超时时间应为 {min}-{max} 毫秒",
                    &[
                        ("min", DIAGNOSTIC_MIN_TIMEOUT_MS.to_string()),
                        ("max", DIAGNOSTIC_MAX_TIMEOUT_MS.to_string()),
                    ],
                ));
                return;
            }
        };

        self.entries = ports
            .iter()
            .map(|&port| PortResult {
                port,
                status: PortStatus::Pending,
                elapsed_ms: None,
            })
            .collect();
        self.port_indices = ports
            .iter()
            .enumerate()
            .map(|(index, &port)| (port, index))
            .collect();
        self.completed = 0;
        self.total = ports.len();
        self.running = true;
        let (sender, receiver) = mpsc::channel::<DiagEvent>();
        let (cancel_tx, cancel_rx) = tokio::sync::watch::channel(false);
        self.receiver = Some(receiver);
        self.cancel_tx = Some(cancel_tx);
        let wake_ctx = ctx.clone();
        let error_ctx = ctx.clone();
        runtime.spawn(async move {
            scan_ports(target, ports, timeout_ms, sender, wake_ctx, cancel_rx).await;
            error_ctx.request_repaint();
        });
    }

    fn show(&mut self, ctx: &egui::Context, runtime: &tokio::runtime::Runtime) -> bool {
        self.poll_events();

        let mut open = true;
        let mut toggle_clicked = false;
        let mut clear_clicked = false;
        let have_results = !self.entries.is_empty();

        egui::Window::new(tr("诊断"))
            .collapsible(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .resizable(true)
            .default_width(640.0)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_min_width(600.0);
                ui.spacing_mut().item_spacing.y = 7.0;
                egui::Grid::new("xtshell-diagnostics-input-grid")
                    .num_columns(2)
                    .spacing([10.0, 8.0])
                    .show(ui, |ui| {
                        ui.label(tr("目标地址"));
                        ui.add_enabled(
                            !self.running,
                            egui::TextEdit::singleline(&mut self.target)
                                .hint_text("192.168.1.1 或 hostname")
                                .desired_width(DIAGNOSTIC_INPUT_WIDTH),
                        );
                        ui.end_row();
                        ui.label(tr("目标端口"));
                        ui.add_enabled(
                            !self.running,
                            egui::TextEdit::singleline(&mut self.ports_input)
                                .hint_text("22,80,443,8000-8010")
                                .desired_width(DIAGNOSTIC_INPUT_WIDTH),
                        );
                        ui.end_row();
                        ui.label(tr("超时 (ms)"));
                        ui.add_enabled(
                            !self.running,
                            egui::TextEdit::singleline(&mut self.timeout_ms)
                                .desired_width(90.0),
                        );
                        ui.end_row();
                    });
                ui.weak(tr("多个端口用逗号分隔，端口范围用 - 连接，例如：22,80,443,8000-8010"));
                ui.add_space(2.0);

                if let Some(error) = self.error.as_deref() {
                    ui.colored_label(egui::Color32::from_rgb(230, 105, 105), error);
                }

                if self.running && self.total > 0 {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(tf(
                            "已探测 {done}/{total}",
                            &[
                                ("done", self.completed.to_string()),
                                ("total", self.total.to_string()),
                            ],
                        ));
                    });
                    let fraction = self.completed as f32 / self.total as f32;
                    ui.add(
                        egui::ProgressBar::new(fraction.clamp(0.0, 1.0))
                            .show_percentage()
                            .desired_width(600.0),
                    );
                }

                self.show_results_panel(ui);

                dialog_footer(ui, |ui| {
                    let toggle_label = if self.running {
                        tr("停止")
                    } else {
                        tr("开始")
                    };
                    if dialog_button(ui, toggle_label, !self.running, true).clicked() {
                        toggle_clicked = true;
                    }
                    if dialog_button(
                        ui,
                        tr("清空"),
                        false,
                        !self.running && (have_results || self.error.is_some()),
                    )
                    .clicked()
                    {
                        clear_clicked = true;
                    }
                });
            });

        if !open {
            self.stop();
            return false;
        }
        if clear_clicked {
            self.clear();
        }
        if toggle_clicked {
            if self.running {
                self.stop();
            } else {
                self.start(ctx, runtime);
            }
        }
        true
    }

    fn show_results_panel(&self, ui: &mut egui::Ui) {
        let (open, closed, timeout, error, pending) = self.counts();
        egui::Frame::new()
            .fill(ui.visuals().faint_bg_color)
            .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
            .corner_radius(egui::CornerRadius::same(4))
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                if self.entries.is_empty() {
                    ui.weak(tr("暂无探测结果"));
                } else if self.running {
                    ui.label(tf(
                        "开放 {open}，关闭 {closed}，超时 {timeout}，错误 {error}，等待 {pending}",
                        &[
                            ("open", open.to_string()),
                            ("closed", closed.to_string()),
                            ("timeout", timeout.to_string()),
                            ("error", error.to_string()),
                            ("pending", pending.to_string()),
                        ],
                    ));
                } else {
                    let text = if self.cancelled {
                        tf(
                            "已停止：开放 {open}，关闭 {closed}，超时 {timeout}，错误 {error}",
                            &[
                                ("open", open.to_string()),
                                ("closed", closed.to_string()),
                                ("timeout", timeout.to_string()),
                                ("error", error.to_string()),
                            ],
                        )
                    } else {
                        tf(
                            "探测完成：开放 {open}，关闭 {closed}，超时 {timeout}，错误 {error}",
                            &[
                                ("open", open.to_string()),
                                ("closed", closed.to_string()),
                                ("timeout", timeout.to_string()),
                                ("error", error.to_string()),
                            ],
                        )
                    };
                    ui.label(text);
                }
                ui.add_space(4.0);
                ui.separator();
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [RESULT_COL_PORT, 20.0],
                        egui::Label::new(egui::RichText::new(tr("端口")).strong()),
                    );
                    ui.add_sized(
                        [RESULT_COL_STATUS, 20.0],
                        egui::Label::new(egui::RichText::new(tr("状态")).strong()),
                    );
                    ui.add_sized(
                        [RESULT_COL_ELAPSED, 20.0],
                        egui::Label::new(egui::RichText::new(tr("耗时")).strong()),
                    );
                    ui.add_sized(
                        [RESULT_COL_DETAIL, 20.0],
                        egui::Label::new(egui::RichText::new(tr("说明")).strong()),
                    );
                });
                ui.add_space(2.0);
                let scroll = egui::ScrollArea::vertical()
                    .id_salt("xtshell-diagnostics-results-scroll")
                    .max_height(DIAGNOSTIC_RESULTS_HEIGHT)
                    .auto_shrink([false, false]);
                if self.entries.is_empty() {
                    scroll.show(ui, |_ui| {});
                } else {
                    scroll.show_rows(ui, 21.0, self.entries.len(), |ui, row_range| {
                        for index in row_range {
                            let entry = &self.entries[index];
                            let (label, color) = status_style(&entry.status, ui);
                            ui.horizontal(|ui| {
                                ui.add_sized(
                                    [RESULT_COL_PORT, 20.0],
                                    egui::Label::new(
                                        egui::RichText::new(entry.port.to_string()).monospace(),
                                    ),
                                );
                                ui.add_sized(
                                    [RESULT_COL_STATUS, 20.0],
                                    egui::Label::new(
                                        egui::RichText::new(label).color(color),
                                    ),
                                );
                                ui.add_sized(
                                    [RESULT_COL_ELAPSED, 20.0],
                                    egui::Label::new(
                                        entry
                                            .elapsed_ms
                                            .map(|ms| format!("{ms} ms"))
                                            .unwrap_or_else(|| "-".to_string()),
                                    ),
                                );
                                let detail = match &entry.status {
                                    PortStatus::Pending => "",
                                    PortStatus::Open => tr("端口开放"),
                                    PortStatus::Closed => tr("连接被拒绝"),
                                    PortStatus::Timeout => tr("连接超时"),
                                    PortStatus::Error(message) => message.as_str(),
                                };
                                ui.add_sized(
                                    [RESULT_COL_DETAIL, 20.0],
                                    egui::Label::new(detail).truncate(),
                                );
                            });
                        }
                    });
                }
            });
    }

    fn counts(&self) -> (usize, usize, usize, usize, usize) {
        let mut open = 0;
        let mut closed = 0;
        let mut timeout = 0;
        let mut error = 0;
        let mut pending = 0;
        for entry in &self.entries {
            match entry.status {
                PortStatus::Pending => pending += 1,
                PortStatus::Open => open += 1,
                PortStatus::Closed => closed += 1,
                PortStatus::Timeout => timeout += 1,
                PortStatus::Error(_) => error += 1,
            }
        }
        (open, closed, timeout, error, pending)
    }
}

impl XtShellApp {
    pub(super) fn show_diagnostics_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.diagnostics.take() else {
            return;
        };
        let keep_open = dialog.show(ctx, &self.rt);
        if keep_open {
            self.diagnostics = Some(dialog);
        }
    }
}

fn status_style(status: &PortStatus, ui: &egui::Ui) -> (&'static str, egui::Color32) {
    match status {
        PortStatus::Pending => (tr("等待中"), ui.visuals().weak_text_color()),
        PortStatus::Open => (tr("开放"), egui::Color32::from_rgb(80, 185, 120)),
        PortStatus::Closed => (tr("关闭"), ui.visuals().text_color()),
        PortStatus::Timeout => (tr("超时"), egui::Color32::from_rgb(235, 165, 80)),
        PortStatus::Error(_) => (tr("错误"), egui::Color32::from_rgb(230, 105, 105)),
    }
}

fn normalize_target(target: &str) -> String {
    target
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_string()
}

fn parse_port_number(raw: &str, token: &str) -> Result<u16, String> {
    let value: u32 = raw
        .trim()
        .parse()
        .map_err(|_| tf("端口无效: {token}", &[("token", token.to_string())]))?;
    if value == 0 || value > 65535 {
        return Err(tf(
            "端口超出范围（1-65535）: {token}",
            &[("token", token.to_string())],
        ));
    }
    Ok(value as u16)
}

/// Parses comma separated single ports and inclusive ranges separated by a hyphen.
/// Duplicate ports are removed and the result is ordered by port number.
fn parse_ports(input: &str) -> Result<Vec<u16>, String> {
    let normalized = input
        .replace('，', ",")
        .replace('－', "-")
        .replace('–', "-")
        .replace('—', "-");
    let mut ports = BTreeSet::new();
    for raw in normalized.split(',') {
        let token = raw.trim();
        if token.is_empty() {
            continue;
        }
        if let Some((start_raw, end_raw)) = token.split_once('-') {
            if end_raw.contains('-') {
                return Err(tf("端口范围无效: {token}", &[("token", token.to_string())]));
            }
            let start = parse_port_number(start_raw, token)?;
            let end = parse_port_number(end_raw, token)?;
            if start > end {
                return Err(tf(
                    "端口范围起始值大于结束值: {token}",
                    &[("token", token.to_string())],
                ));
            }
            for port in start..=end {
                ports.insert(port);
            }
        } else {
            ports.insert(parse_port_number(token, token)?);
        }
    }
    if ports.is_empty() {
        return Err(tr("请输入要探测的端口").to_string());
    }
    Ok(ports.into_iter().collect())
}

async fn scan_ports(
    target: String,
    ports: Vec<u16>,
    timeout_ms: u64,
    sender: mpsc::Sender<DiagEvent>,
    wake_ctx: egui::Context,
    cancel_rx: tokio::sync::watch::Receiver<bool>,
) {
    let Some(first_port) = ports.first().copied() else {
        let _ = sender.send(DiagEvent::Finished {
            cancelled: false,
            error: Some(tr("请输入要探测的端口").to_string()),
        });
        wake_ctx.request_repaint();
        return;
    };
    let mut target_ips: Vec<std::net::IpAddr> = match tokio::net::lookup_host((target.as_str(), first_port)).await {
        Ok(addresses) => {
            let mut ips = Vec::new();
            for address in addresses {
                let ip = address.ip();
                if !ips.contains(&ip) {
                    ips.push(ip);
                }
            }
            ips
        }
        Err(error) => {
            let _ = sender.send(DiagEvent::Finished {
                cancelled: false,
                error: Some(tf(
                    "解析目标地址失败: {err}",
                    &[("err", error.to_string())],
                )),
            });
            wake_ctx.request_repaint();
            return;
        }
    };
    if target_ips.is_empty() {
        let _ = sender.send(DiagEvent::Finished {
            cancelled: false,
            error: Some(tr("目标地址没有可用的 IP 地址").to_string()),
        });
        wake_ctx.request_repaint();
        return;
    }
    // Prefer IPv4 for dual-stack hostnames, then fall back to other addresses.
    target_ips.sort_by_key(|ip| ip.is_ipv6());

    let timeout = Duration::from_millis(timeout_ms);
    let semaphore = Arc::new(tokio::sync::Semaphore::new(DIAGNOSTIC_CONCURRENCY));
    let mut tasks = tokio::task::JoinSet::new();
    let mut cancel_loop = cancel_rx.clone();

    for port in ports {
        if *cancel_rx.borrow() {
            break;
        }
        let permit = tokio::select! {
            biased;
            changed = cancel_loop.changed() => {
                if changed.is_err() || *cancel_loop.borrow() {
                    break;
                }
                continue;
            }
            permit = semaphore.clone().acquire_owned() => match permit {
                Ok(permit) => permit,
                Err(_) => break,
            },
        };
        if *cancel_rx.borrow() {
            drop(permit);
            break;
        }
        let sender = sender.clone();
        let wake_ctx = wake_ctx.clone();
        let mut task_cancel = cancel_rx.clone();
        let target_ips = target_ips.clone();
        tasks.spawn(async move {
            let started = Instant::now();
            let status = if *task_cancel.borrow() {
                PortStatus::Pending
            } else {
                tokio::select! {
                    biased;
                    _ = task_cancel.changed() => PortStatus::Pending,
                    result = tokio::time::timeout(timeout, async {
                        let mut last_error: Option<std::io::Error> = None;
                        for ip in &target_ips {
                            let address = std::net::SocketAddr::new(*ip, port);
                            match tokio::net::TcpStream::connect(address).await {
                                Ok(_stream) => return Ok::<(), std::io::Error>(()),
                                Err(error) => last_error = Some(error),
                            }
                        }
                        Err(last_error.unwrap_or_else(|| {
                            std::io::Error::other("目标地址没有可用的 IP 地址")
                        }))
                    }) => {
                        match result {
                            Ok(Ok(())) => PortStatus::Open,
                            Ok(Err(error)) => classify_connect_error(error),
                            Err(_) => PortStatus::Timeout,
                        }
                    }
                }
            };
            if status != PortStatus::Pending {
                let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
                let _ = sender.send(DiagEvent::Result {
                    port,
                    status,
                    elapsed_ms,
                });
                wake_ctx.request_repaint();
            }
            drop(permit);
        });
    }

    while tasks.join_next().await.is_some() {}
    let cancelled = *cancel_rx.borrow();
    let _ = sender.send(DiagEvent::Finished {
        cancelled,
        error: None,
    });
    wake_ctx.request_repaint();
}

fn classify_connect_error(error: std::io::Error) -> PortStatus {
    match error.kind() {
        std::io::ErrorKind::ConnectionRefused => PortStatus::Closed,
        std::io::ErrorKind::TimedOut => PortStatus::Timeout,
        _ => match error.raw_os_error() {
            Some(10061) => PortStatus::Closed,
            Some(10060) => PortStatus::Timeout,
            _ => {
                let mut message = error.to_string();
                if message.chars().count() > 80 {
                    message = message.chars().take(80).collect::<String>() + "…";
                }
                PortStatus::Error(message)
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_single_multiple_and_ranges() {
        assert_eq!(
            parse_ports("80, 443,8000-8002, 443, ").unwrap(),
            vec![80, 443, 8000, 8001, 8002]
        );
        assert_eq!(parse_ports("8080-8080").unwrap(), vec![8080]);
        assert_eq!(parse_ports("22，8000－8001").unwrap(), vec![22, 8000, 8001]);
    }

    #[test]
    fn rejects_invalid_port_specs() {
        assert!(parse_ports("").is_err());
        assert!(parse_ports("abc").is_err());
        assert!(parse_ports("0").is_err());
        assert!(parse_ports("65536").is_err());
        assert!(parse_ports("8002-8000").is_err());
        assert!(parse_ports("1-2-3").is_err());
    }

    #[test]
    fn normalizes_ipv6_brackets() {
        assert_eq!(normalize_target(" [::1] "), "::1");
        assert_eq!(normalize_target("127.0.0.1"), "127.0.0.1");
    }

    #[test]
    fn scan_reports_open_and_closed_ports() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let open_port = listener.local_addr().unwrap().port();
        let closed_listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let closed_port = closed_listener.local_addr().unwrap().port();
        drop(closed_listener);

        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let (sender, receiver) = mpsc::channel();
        let (_cancel_tx, cancel_rx) = tokio::sync::watch::channel(false);
        let ctx = egui::Context::default();
        runtime.block_on(scan_ports(
            "127.0.0.1".to_string(),
            vec![open_port, closed_port],
            800,
            sender,
            ctx,
            cancel_rx,
        ));
        let mut statuses = HashMap::new();
        for event in receiver.try_iter() {
            if let DiagEvent::Result { port, status, .. } = event {
                statuses.insert(port, status);
            }
        }
        assert_eq!(statuses.get(&open_port), Some(&PortStatus::Open));
        assert_eq!(statuses.get(&closed_port), Some(&PortStatus::Closed));
        drop(listener);
    }

    #[test]
    fn stop_returns_button_state_to_idle_immediately() {
        let mut dialog = DiagnosticsDialog::new();
        dialog.running = true;
        dialog.stop();
        assert!(!dialog.running);
        assert!(dialog.cancelled);
        assert!(dialog.receiver.is_none());
    }
}
