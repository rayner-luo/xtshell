# xtshell-core

Transport-agnostic core extracted from the Tauri backend in P1.
It has no dependency on Tauri, winit, egui or any UI toolkit.

## Modules

- `session` — `SessionManager`, ordered output buffer, per-session logging, ring buffer.
- `protocol` — `TerminalStream` abstraction and SSH / Telnet / Serial / Local PTY streams.
  SSH includes host-key verification (`known_hosts`), port forwarding and SOCKS5 proxy.
- `connector` — connects a session, wires output through ZMODEM filtering, and emits lifecycle events.
- `runtime` — `CoreRuntime`: event sink, data dir, known_hosts path, host-key gate, SFTP and ZMODEM registries.
- `events` — `EventSink` trait implemented by the host UI (Tauri or future egui frontend).
- `profile` — session profiles, folders, encrypted secrets and YAML persistence.
- `sftp` — SFTP session reuse, browsing and streaming upload/download on top of an SSH session.
- `zmodem` — ZMODEM detection, receive/send pumps, progress and conflict reporting.
- `applog` — small cross-platform application log used by core modules.

## Host integration

Create one `Arc<CoreRuntime>` from an `Arc<dyn EventSink>` and a data directory, then pass it to
connector/zmodem/sftp operations. The Tauri adapter lives in `src-tauri/src/events.rs` and implements
`EventSink` using the existing event names (`sessions-changed`, `session-output-{id}`, ...).
All async APIs expect a Tokio runtime context.

## Test

```bash
cd crates/xtshell-core
cargo test
```

On Linux without NASM, `crates/xtshell-core/.cargo/config.toml` sets
`AWS_LC_SYS_PREBUILT_NASM=1` for the `aws-lc-sys` dependency.
