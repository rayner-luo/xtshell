use tauri::{AppHandle, Emitter};

use xtshell_core::events::{AuthFailedEvent, EventSink};

/// Translates core notifications into the existing Tauri event names/payloads.
#[derive(Clone)]
pub struct TauriEventSink {
    app: AppHandle,
}

impl TauriEventSink {
    pub fn new(app: AppHandle) -> Self {
        Self { app }
    }
}

impl EventSink for TauriEventSink {
    fn sessions_changed(&self) {
        let _ = self.app.emit("sessions-changed", ());
    }

    fn profiles_changed(&self) {
        let _ = self.app.emit("profiles-changed", ());
    }

    fn session_output(&self, session_id: &str, data: &[u8]) {
        let _ = self
            .app
            .emit(&format!("session-output-{session_id}"), data.to_vec());
    }

    fn session_state(&self, session_id: &str, state: &str) {
        let _ = self
            .app
            .emit(&format!("session-state-{session_id}"), state);
    }

    fn session_error(&self, session_id: &str, message: &str) {
        let _ = self
            .app
            .emit(&format!("session-error-{session_id}"), message);
    }

    fn session_auth_failed(&self, session_id: &str, event: &AuthFailedEvent) {
        let _ = self
            .app
            .emit(&format!("session-auth-failed-{session_id}"), event);
    }

    fn host_key_prompt(&self, prompt: &xtshell_core::protocol::ssh::HostKeyPrompt) {
        let _ = self.app.emit("ssh-hostkey-prompt", prompt);
    }

    fn zmodem_ask_dir(&self, session_id: &str) {
        let _ = self
            .app
            .emit(&format!("zmodem-ask-dir-{session_id}"), ());
    }

    fn zmodem_ask_files(&self, session_id: &str) {
        let _ = self
            .app
            .emit(&format!("zmodem-ask-files-{session_id}"), ());
    }

    fn zmodem_request(&self, session_id: &str) {
        let _ = self
            .app
            .emit(&format!("zmodem-request-{session_id}"), ());
    }

    fn zmodem_progress(&self, session_id: &str, progress: &xtshell_core::zmodem::ZmodemProgress) {
        let _ = self
            .app
            .emit(&format!("zmodem-progress-{session_id}"), progress);
    }

    fn zmodem_conflict(&self, session_id: &str, conflict: &xtshell_core::zmodem::ZmodemConflict) {
        let _ = self
            .app
            .emit(&format!("zmodem-conflict-{session_id}"), conflict);
    }

    fn sftp_progress(&self, session_id: &str, progress: &xtshell_core::sftp::SftpProgress) {
        let _ = self
            .app
            .emit(&format!("sftp-progress-{session_id}"), progress);
    }

    fn network_status(
        &self,
        session_id: &str,
        status: &xtshell_core::netstatus::SessionNetworkStatus,
    ) {
        let _ = self
            .app
            .emit(&format!("session-network-status-{session_id}"), status);
    }
}
