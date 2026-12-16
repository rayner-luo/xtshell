//! Session-level status for SSH local port forwards and the SOCKS5 dynamic proxy.

use std::collections::HashMap;
use std::sync::Mutex;

use serde::Serialize;

use crate::profile::{PortForward, Socks5Config};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NetworkState {
    Starting,
    Listening,
    Failed,
    Stopped,
}

#[derive(Clone, Debug, Serialize)]
pub struct ForwardStatus {
    pub local: String,
    pub remote: String,
    pub state: NetworkState,
    pub message: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Socks5Status {
    pub listen: String,
    pub state: NetworkState,
    pub message: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct SessionNetworkStatus {
    pub forwards: Vec<ForwardStatus>,
    pub socks5: Option<Socks5Status>,
}

impl SessionNetworkStatus {
    /// Called by the UI when the session closes; anything still marked running becomes Stopped.
    pub fn mark_stopped(&mut self) {
        for forward in &mut self.forwards {
            if matches!(forward.state, NetworkState::Starting | NetworkState::Listening) {
                forward.state = NetworkState::Stopped;
            }
        }
        if let Some(socks5) = &mut self.socks5 {
            if matches!(socks5.state, NetworkState::Starting | NetworkState::Listening) {
                socks5.state = NetworkState::Stopped;
            }
        }
    }
}

#[derive(Default)]
pub struct NetworkStatusRegistry {
    sessions: Mutex<HashMap<String, SessionNetworkStatus>>,
}

impl NetworkStatusRegistry {
    /// Register the configured forwards/SOCKS5 as Starting before the SSH handshake.
    /// Invalid/disabled entries are not tracked. Returns the resulting snapshot.
    pub fn register_config(
        &self,
        session_id: &str,
        forwards: &[PortForward],
        socks5: Option<&Socks5Config>,
    ) -> SessionNetworkStatus {
        let forwards = forwards
            .iter()
            .filter(|forward| forward.is_valid())
            .map(|forward| {
                let (host, port) = forward.target();
                ForwardStatus {
                    local: forward.listen_addr(),
                    remote: format!("{host}:{port}"),
                    state: NetworkState::Starting,
                    message: None,
                }
            })
            .collect();
        let socks5 = socks5.and_then(|cfg| {
            cfg.listen_addr().map(|listen| Socks5Status {
                listen,
                state: NetworkState::Starting,
                message: None,
            })
        });
        let status = SessionNetworkStatus { forwards, socks5 };
        let mut guard = self.sessions.lock().unwrap();
        if status.forwards.is_empty() && status.socks5.is_none() {
            guard.remove(session_id);
        } else {
            guard.insert(session_id.to_string(), status.clone());
        }
        status
    }

    pub fn set_forward_state(
        &self,
        session_id: &str,
        index: usize,
        state: NetworkState,
        message: Option<String>,
    ) -> bool {
        let mut guard = self.sessions.lock().unwrap();
        let Some(status) = guard.get_mut(session_id) else {
            return false;
        };
        let Some(forward) = status.forwards.get_mut(index) else {
            return false;
        };
        forward.state = state;
        forward.message = message;
        true
    }

    pub fn set_socks5_state(
        &self,
        session_id: &str,
        state: NetworkState,
        message: Option<String>,
    ) -> bool {
        let mut guard = self.sessions.lock().unwrap();
        let Some(status) = guard.get_mut(session_id) else {
            return false;
        };
        let Some(socks5) = status.socks5.as_mut() else {
            return false;
        };
        socks5.state = state;
        socks5.message = message;
        true
    }

    /// Mark all still-starting entries as failed with a shared message.
    pub fn mark_session_failed(&self, session_id: &str, message: &str) -> bool {
        let mut guard = self.sessions.lock().unwrap();
        let Some(status) = guard.get_mut(session_id) else {
            return false;
        };
        let mut changed = false;
        for forward in &mut status.forwards {
            if forward.state == NetworkState::Starting {
                forward.state = NetworkState::Failed;
                forward.message = Some(message.to_string());
                changed = true;
            }
        }
        if let Some(socks5) = &mut status.socks5 {
            if socks5.state == NetworkState::Starting {
                socks5.state = NetworkState::Failed;
                socks5.message = Some(message.to_string());
                changed = true;
            }
        }
        changed
    }

    pub fn mark_session_stopped(&self, session_id: &str) -> bool {
        let mut guard = self.sessions.lock().unwrap();
        let Some(status) = guard.get_mut(session_id) else {
            return false;
        };
        status.mark_stopped();
        true
    }

    pub fn get(&self, session_id: &str) -> Option<SessionNetworkStatus> {
        self.sessions.lock().unwrap().get(session_id).cloned()
    }

    pub fn remove_session(&self, session_id: &str) {
        self.sessions.lock().unwrap().remove(session_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn forward(port: u16) -> PortForward {
        PortForward {
            local_addr: String::new(),
            local_port: port,
            remote_addr: "10.0.0.5".into(),
            remote_port: 80,
        }
    }

    #[test]
    fn tracks_forward_and_socks5_lifecycle() {
        let registry = NetworkStatusRegistry::default();
        let socks = Socks5Config { enabled: true, local_port: 1080 };
        let status = registry.register_config("s1", &[forward(8080), forward(0)], Some(&socks));
        assert_eq!(status.forwards.len(), 1);
        assert_eq!(status.forwards[0].local, "127.0.0.1:8080");
        assert_eq!(status.forwards[0].remote, "10.0.0.5:80");
        assert_eq!(status.forwards[0].state, NetworkState::Starting);
        assert_eq!(status.socks5.as_ref().unwrap().listen, "127.0.0.1:1080");

        assert!(registry.set_forward_state("s1", 0, NetworkState::Listening, None));
        assert!(registry.set_socks5_state("s1", NetworkState::Listening, None));
        let snap = registry.get("s1").unwrap();
        assert_eq!(snap.forwards[0].state, NetworkState::Listening);
        assert_eq!(snap.socks5.as_ref().unwrap().state, NetworkState::Listening);

        let mut stopped = snap;
        stopped.mark_stopped();
        assert_eq!(stopped.forwards[0].state, NetworkState::Stopped);
        assert_eq!(stopped.socks5.unwrap().state, NetworkState::Stopped);
        registry.remove_session("s1");
        assert!(registry.get("s1").is_none());
    }

    #[test]
    fn marks_starting_entries_failed() {
        let registry = NetworkStatusRegistry::default();
        registry.register_config("s2", &[forward(9000)], None);
        assert!(registry.mark_session_failed("s2", "认证失败"));
        let snap = registry.get("s2").unwrap();
        assert_eq!(snap.forwards[0].state, NetworkState::Failed);
        assert_eq!(snap.forwards[0].message.as_deref(), Some("认证失败"));
        // already failed => no change
        assert!(!registry.mark_session_failed("s2", "again"));
        // no valid entries => nothing registered
        assert!(registry.register_config("s3", &[forward(0)], None).forwards.is_empty());
        assert!(registry.get("s3").is_none());
    }
}
