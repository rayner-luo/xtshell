# xtshell 2.0 / egui POC (P0 + P2 progress)

This directory is the isolated POC branch for replacing Tauri/WebView with egui.
It does not modify or depend on the 1.x Tauri app. The egui POC now depends on
`crates/xtshell-core` for sessions, transports, profiles and known_hosts handling.

## Run

```bash
cd poc/egui-poc
cargo run
```

Requires a desktop session (X11/Wayland). On Linux the POC uses the system font
`/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf`; on Windows it uses
`C:\Windows\Fonts\simhei.ttf`. Override with `XTSHELL_CJK_FONT=/path/to/font.ttf`.

POC data (profiles, `secret.key`, `known_hosts`, zmodem temp) defaults to the platform
data dir plus `xtshell-poc` (for example `~/.local/share/xtshell-poc` or
`%APPDATA%\xtshell-poc`). Override with `POC_DATA_DIR=/path`.

Automation hooks used by the POC:

- `POC_TITLE=...` overrides the window title.
- `POC_DATA_DIR=...` overrides the POC data directory.
- `POC_SSH_HOST/PORT/USER/PASSWORD` pre-opens one SSH tab at startup.
- `POC_AUTO_ACCEPT_HOSTKEY=1` resolves host-key prompts automatically; otherwise a modal shows host/port/key/fingerprint.
- `POC_PROFILE_ID=<id>` pre-launches a saved profile from `sessions.yaml` at startup.

## Current status

Verified in this POC:

- eframe 0.38 + `xtshell-terminal` (egui 0.38 / alacritty_terminal 0.26) builds and runs on Linux and native Windows.
- P2 core integration: the POC uses `xtshell-core` `SessionManager` + `connector` + `CoreRuntime`,
  an `EventSink` implementation (`EguiEventSink`) feeding a Tokio channel, core input/resize handling,
  SSH known_hosts / host-key prompt through `HostKeyGate`, and core profiles (list + launch).
  The previous hand-written POC PTY/SSH transport code was removed.
- Local Shell via core local PTY: Windows cmd.exe prompt, typing/echo, CJK font rendering.
- SSH via core: mock-server validation for connect, password auth, PTY, output feed, input write,
  `window-change` resize, and known_hosts writing. Native Windows visual check passed.
- Microsoft Pinyin on Windows: inline preedit overlay + candidate window observed; Enter committed
  composition text to the SSH session (mock server received `ABC` + CR).
- Profile launch via core `launch_from_profile` (visual check: a saved local profile opens a second tab).
- SFTP side panel in the POC: remote path, refresh/up, directory/file list, mkdir, upload (local path + overwrite flag)
  and download controls, wired to core SFTP; progress and result events update the panel. Visual check:
  the panel opens and reports an error for a non-SSH session. End-to-end SFTP operations against a real SFTP
  server are not yet tested.
- ZMODEM dialogs: ask-dir, ask-files, unknown-direction and conflict prompts are wired to core ZMODEM.
  A mock SSH server injects a ZRQINIT needle: the POC shows the unknown-direction prompt, and choosing
  receive opens the directory prompt. Real lrzsz receive/send/conflict transfers are not yet tested.

Not yet done / remaining:

- SFTP end-to-end test against a real SFTP server (browse/mkdir/upload/download/progress); delete/rename UI is not wired yet.
- ZMODEM end-to-end lrzsz transfer/conflict test, and cleanup of cancelled transfers.
- Profile CRUD/editor and credential re-entry flow (POC lists and launches existing profiles only).
- Manual host-key prompt accept/reject button test (auto-accept path verified).
- Linux fcitx/ibus IME verification; Windows clipboard copy/paste automation; release throughput benchmarks;
  wgpu vs glow comparison.

## Layout

- `xtshell-terminal/` - forked egui terminal widget with external byte feed.
- `egui-poc/` - eframe demo backed by `crates/xtshell-core` (local PTY + SSH tabs, host-key prompt, profile launcher).
