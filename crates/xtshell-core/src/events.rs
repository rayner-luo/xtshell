//! Host-agnostic event sink. The UI layer (Tauri commands, egui app, MCP tests) implements
//! this trait to translate core notifications into its own event bus / channels.

use serde::Serialize;

use crate::protocol::ssh::HostKeyPrompt;
use crate::sftp::SftpProgress;
use crate::zmodem::{ZmodemConflict, ZmodemProgress};

#[derive(Clone, Debug, Serialize)]
pub struct AuthFailedEvent {
    pub session_id: String,
    pub profile_id: String,
    pub message: String,
}

/// All callbacks must be fast and non-blocking: they may be invoked from protocol reader
/// tasks and must never take the SessionManager lock synchronously.
pub trait EventSink: Send + Sync + 'static {
    fn sessions_changed(&self);
    fn profiles_changed(&self);
    fn session_output(&self, session_id: &str, data: &[u8]);
    fn session_state(&self, session_id: &str, state: &str);
    fn session_error(&self, session_id: &str, message: &str);
    fn session_auth_failed(&self, session_id: &str, event: &AuthFailedEvent);
    fn host_key_prompt(&self, prompt: &HostKeyPrompt);
    fn zmodem_ask_dir(&self, session_id: &str);
    fn zmodem_ask_files(&self, session_id: &str);
    fn zmodem_request(&self, session_id: &str);
    fn zmodem_progress(&self, session_id: &str, progress: &ZmodemProgress);
    fn zmodem_conflict(&self, session_id: &str, conflict: &ZmodemConflict);
    fn sftp_progress(&self, session_id: &str, progress: &SftpProgress);
}
