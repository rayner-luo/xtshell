//! Transport-agnostic xtshell core.
//!
//! Contains session management, terminal protocol streams (SSH/Telnet/Serial/Local),
//! profile persistence, SFTP and ZMODEM support. It does not depend on Tauri or any UI.

pub mod applog;
pub mod connector;
pub mod error;
pub mod events;
pub mod netstatus;
pub mod profile;
pub mod protocol;
pub mod runtime;
pub mod session;
pub mod sftp;
pub mod zmodem;

pub use error::{ApiError, AppError, AppResult};
pub use events::{AuthFailedEvent, EventSink};
pub use runtime::CoreRuntime;
