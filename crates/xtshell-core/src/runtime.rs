use std::path::PathBuf;
use std::sync::Arc;

use crate::events::EventSink;
use crate::netstatus::NetworkStatusRegistry;
use crate::protocol::ssh::HostKeyGate;
use crate::sftp::SftpRegistry;
use crate::zmodem::ZmodemRegistry;

/// Shared runtime services needed by connectors and core operations.
/// The host application creates one and hands it to commands/connectors.
pub struct CoreRuntime {
    pub events: Arc<dyn EventSink>,
    pub data_dir: PathBuf,
    pub known_hosts: PathBuf,
    pub host_key_gate: Arc<HostKeyGate>,
    pub sftp: Arc<SftpRegistry>,
    pub zmodem: Arc<ZmodemRegistry>,
    pub network: Arc<NetworkStatusRegistry>,
}

impl CoreRuntime {
    pub fn new(events: Arc<dyn EventSink>, data_dir: PathBuf) -> Self {
        let known_hosts = data_dir.join("known_hosts");
        Self {
            events,
            data_dir,
            known_hosts,
            host_key_gate: Arc::new(HostKeyGate::default()),
            sftp: Arc::new(SftpRegistry::default()),
            zmodem: Arc::new(ZmodemRegistry::default()),
            network: Arc::new(NetworkStatusRegistry::default()),
        }
    }

    /// Push the latest per-session forward/SOCKS5 snapshot through the event sink.
    pub fn publish_network_status(&self, session_id: &str) {
        if let Some(status) = self.network.get(session_id) {
            self.events.network_status(session_id, &status);
        }
    }

    pub fn data_dir(&self) -> &std::path::Path {
        &self.data_dir
    }
}
