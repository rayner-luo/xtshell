//! Headless MCP probe for the 2.0 app: starts the MCP server with an empty
//! session manager and prints MCP_READY, allowing curl-based tool checks.
//!
//! Run with `XTSHELL_MCP_PORT=19567 cargo run --example mcp_probe`.

#[path = "../src/mcp.rs"]
mod mcp;

use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::sync::Arc;

use xtshell_core::events::{AuthFailedEvent, EventSink};
use xtshell_core::profile::ProfileStore;
use xtshell_core::protocol::ssh::HostKeyPrompt;
use xtshell_core::runtime::CoreRuntime;
use xtshell_core::sftp::SftpProgress;
use xtshell_core::session::manager::SessionManager;
use xtshell_core::zmodem::{ZmodemConflict, ZmodemProgress};

struct NullSink;

impl EventSink for NullSink {
    fn sessions_changed(&self) {}
    fn profiles_changed(&self) {}
    fn session_output(&self, _session_id: &str, _data: &[u8]) {}
    fn session_state(&self, _session_id: &str, _state: &str) {}
    fn session_error(&self, _session_id: &str, _message: &str) {}
    fn session_auth_failed(&self, _session_id: &str, _event: &AuthFailedEvent) {}
    fn host_key_prompt(&self, _prompt: &HostKeyPrompt) {}
    fn zmodem_ask_dir(&self, _session_id: &str) {}
    fn zmodem_ask_files(&self, _session_id: &str) {}
    fn zmodem_request(&self, _session_id: &str) {}
    fn zmodem_progress(&self, _session_id: &str, _progress: &ZmodemProgress) {}
    fn zmodem_conflict(&self, _session_id: &str, _conflict: &ZmodemConflict) {}
    fn sftp_progress(&self, _session_id: &str, _progress: &SftpProgress) {}
}

#[tokio::main]
async fn main() {
    let port = std::env::var("XTSHELL_MCP_PORT")
        .ok()
        .and_then(|value| value.parse::<u16>().ok())
        .unwrap_or(19567);
    let data_dir = std::env::var("XTSHELL_DATA_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| {
            std::env::temp_dir().join(format!("xtshell-mcp-probe-{}", std::process::id()))
        });
    let _ = std::fs::create_dir_all(&data_dir);
    let mgr = Arc::new(tokio::sync::Mutex::new(SessionManager::new(64 * 1024)));
    let profiles = Arc::new(tokio::sync::Mutex::new(
        ProfileStore::open(&data_dir).expect("open profile store"),
    ));
    let runtime = Arc::new(CoreRuntime::new(Arc::new(NullSink), data_dir));
    let ready = Arc::new(AtomicBool::new(false));
    let ready_for_task = ready.clone();
    let actual_port = Arc::new(AtomicU16::new(port));
    let actual_for_task = actual_port.clone();
    tokio::spawn(async move {
        if let Err(err) = mcp::serve_mcp(
            mgr,
            profiles,
            runtime,
            port,
            ready_for_task,
            actual_for_task,
        )
        .await
        {
            eprintln!("MCP_SERVE_FAILED {err}");
            std::process::exit(1);
        }
    });
    loop {
        if ready.load(Ordering::SeqCst) {
            println!(
                "MCP_READY http://127.0.0.1:{}/mcp",
                actual_port.load(Ordering::SeqCst)
            );
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    let _ = tokio::signal::ctrl_c().await;
}
