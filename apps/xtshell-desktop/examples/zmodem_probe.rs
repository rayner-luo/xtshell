//! Manual ZMODEM receive probe using real lrzsz through the core local PTY.
//!
//! Setup (Linux):
//!   apt-get download lrzsz && dpkg-deb -x lrzsz_*.deb /tmp/lrzsz
//!   head -c 100000 /dev/urandom > /tmp/zmodem-src.bin
//!   cargo run --example zmodem_probe
//!
//! Env overrides: XTSHELL_LRZSZ_BIN (default /tmp/lrzsz/usr/bin), XTSHELL_ZMODEM_FILE,
//! XTSHELL_ZMODEM_DEST (default /tmp/zmodem-dest). Requires a local bash shell and a
//! working lrzsz `sz` binary. The probe starts the local session, runs
//! `sz -b <file>` in the shell, auto-starts the core ZMODEM receiver on the
//! ask-dir event, and reports ZMODEM_RX_OK when the received bytes match.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::mpsc::{unbounded_channel, UnboundedSender};
use xtshell_core::events::{AuthFailedEvent, EventSink};
use xtshell_core::protocol::ssh::HostKeyPrompt;
use xtshell_core::runtime::CoreRuntime;
use xtshell_core::session::manager::{SessionConfig, SessionManager, SharedManager};
use xtshell_core::zmodem::{ZmodemConflict, ZmodemProgress};

enum Ev {
    AskDir(String),
    AskFiles(String),
    Request(String),
    Progress(String),
}

struct Sink {
    tx: UnboundedSender<Ev>,
}

impl Sink {
    fn send(&self, ev: Ev) {
        let _ = self.tx.send(ev);
    }
}

impl EventSink for Sink {
    fn sessions_changed(&self) {}
    fn profiles_changed(&self) {}
    fn session_output(&self, _id: &str, _data: &[u8]) {}
    fn session_state(&self, id: &str, state: &str) {
        println!("state {id}: {state}");
    }
    fn session_error(&self, id: &str, message: &str) {
        eprintln!("session_error {id}: {message}");
    }
    fn session_auth_failed(&self, _id: &str, _event: &AuthFailedEvent) {}
    fn host_key_prompt(&self, _prompt: &HostKeyPrompt) {}
    fn zmodem_ask_dir(&self, id: &str) {
        self.send(Ev::AskDir(id.to_string()));
    }
    fn zmodem_ask_files(&self, id: &str) {
        self.send(Ev::AskFiles(id.to_string()));
    }
    fn zmodem_request(&self, id: &str) {
        self.send(Ev::Request(id.to_string()));
    }
    fn zmodem_progress(&self, id: &str, p: &ZmodemProgress) {
        self.send(Ev::Progress(format!(
            "{id} {} {} {}/{}",
            p.kind, p.name, p.done, p.total
        )));
    }
    fn zmodem_conflict(&self, _id: &str, c: &ZmodemConflict) {
        eprintln!("conflict {} -> {}", c.name, c.dest);
    }
    fn sftp_progress(&self, _id: &str, _p: &xtshell_core::sftp::SftpProgress) {}
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let src_path = std::env::var("XTSHELL_ZMODEM_FILE").unwrap_or_else(|_| "/tmp/zmodem-src.bin".into());
    let dest_dir = std::env::var("XTSHELL_ZMODEM_DEST").unwrap_or_else(|_| "/tmp/zmodem-dest".into());
    let lrzsz_bin = std::env::var("XTSHELL_LRZSZ_BIN").unwrap_or_else(|_| "/tmp/lrzsz/usr/bin".into());
    let data_dir = std::env::temp_dir().join("xtshell-zmodem-probe");
    let _ = std::fs::remove_dir_all(&data_dir);
    let _ = std::fs::remove_dir_all(&dest_dir);
    std::fs::create_dir_all(&data_dir)?;
    std::fs::create_dir_all(&dest_dir)?;
    let src_size = std::fs::metadata(&src_path)?.len();
    let src_bytes = std::fs::read(&src_path)?;
    let file_name = std::path::Path::new(&src_path).file_name().unwrap().to_string_lossy().into_owned();
    let dest_path = PathBuf::from(&dest_dir).join(&file_name);

    let (tx, mut rx) = unbounded_channel::<Ev>();
    let sink = Arc::new(Sink { tx });
    let core = Arc::new(CoreRuntime::new(sink, data_dir.clone()));
    let mgr: SharedManager = Arc::new(tokio::sync::Mutex::new(SessionManager::new(1 << 20)));
    let config = SessionConfig {
        protocol: "local".to_string(),
        ..Default::default()
    };
    let id = xtshell_core::connector::create_session(core.clone(), mgr.clone(), config).await;
    println!("created local session {id}");

    let mut attached = false;
    for _ in 0..100 {
        let is_attached = {
            let g = mgr.lock().await;
            g.get(&id).map(|s| s.stream.is_some()).unwrap_or(false)
        };
        if is_attached {
            attached = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    if !attached {
        return Err("local session did not attach".into());
    }
    tokio::time::sleep(Duration::from_millis(300)).await;

    // Add lrzsz to PATH first (no zmodem hint), then run sz with the hint parser armed.
    let path_cmd = format!("PATH={lrzsz_bin}:$PATH\r");
    mgr.lock().await.send_input(&id, path_cmd.as_bytes()).await?;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let sz_cmd = format!("sz -b {src_path}\r");
    xtshell_core::zmodem::note_input(&id, &sz_cmd);
    mgr.lock().await.send_input(&id, sz_cmd.as_bytes()).await?;
    println!("sent sz command for {src_path} ({src_size} bytes)");

    let deadline = tokio::time::Instant::now() + Duration::from_secs(25);
    let mut started = false;
    loop {
        tokio::select! {
            _ = tokio::time::sleep_until(deadline) => {
                eprintln!("timeout waiting for zmodem receive");
                break;
            }
            ev = rx.recv() => {
                match ev {
                    Some(Ev::AskDir(sid)) => {
                        println!("ask dir for {sid}; starting receiver into {dest_dir}");
                        xtshell_core::zmodem::start_receiver(
                            core.events.clone(),
                            core.data_dir.clone(),
                            mgr.clone(),
                            &core.zmodem,
                            &sid,
                            Some(dest_dir.clone()),
                        )?;
                        started = true;
                    }
                    Some(Ev::AskFiles(sid)) => {
                        println!("unexpected ask files for {sid}");
                    }
                    Some(Ev::Request(sid)) => {
                        println!("unexpected unknown-direction request for {sid}");
                    }
                    Some(Ev::Progress(p)) => println!("progress {p}"),
                    None => break,
                }
                if started && dest_path.exists() {
                    if let Ok(bytes) = std::fs::read(&dest_path) {
                        if bytes.len() as u64 == src_size && bytes == src_bytes {
                            println!("ZMODEM_RX_OK {src_size} bytes -> {}", dest_path.display());
                            return Ok(());
                        }
                    }
                }
            }
        }
    }
    Err("zmodem receive did not complete".into())
}
