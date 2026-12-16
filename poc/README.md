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
- Profile editor dialog: `档案…` now lists profiles with 启动/编辑/删除 and 新建档案…; the form covers name,
  protocol (ssh/telnet/serial/local), host/port/user/password, remember-password (a blank password preserves a
  stored secret), SSH private key + passphrase, serial settings, local shell + args, terminal appearance
  (encoding/font/size/color) and SSH forward/SOCKS5 settings, preserving folder on edit. Creating a local profile
  through the UI was verified in `sessions.yaml` (`profile saved: ...`); edit/delete are wired to the same store
  but were not separately clicked through.
- 1.0 component-type parity for the session/profile form: 常规/终端/转发 tabs; protocol, serial port/baud/data
  bits/stop bits/parity, encoding/font/color are ComboBox dropdowns; SSH auth mode is a 密码/私钥 segment toggle
  with conditional fields; remember-password is a checkbox with the 1.0 wording; local Shell/args are inputs;
  SOCKS5 is a checkbox + port; port forwarding is a table with + 添加/✕. New-profile defaults match 1.0 (ssh,
  remember-password off, utf-8, dark, 13px). The manual SSH dialog uses the same auth segment and conditional
  fields. Verified visually on Windows (new-session form and SSH dialog).
- Credential re-entry: a profile launched without a stored credential raises `SSH 认证失败` with the profile name
  and error; entering the password and pressing 重试 opens a new connected SSH tab (mock server logged auth ok,
  PTY and window-change; tab titled `SSH 档案 <name>`).
- Keyboard focus fix: the terminal only takes focus when clicked/new tab, instead of surrendering/stealing
  focus every frame; dialog and panel text fields keep keyboard focus (verified by pasting paths into SFTP fields).
- SFTP side panel E2E verified against a local Node ssh2 SFTP server: connect/list root, enter `/docs`,
  mkdir `newdir`, upload a 19-byte local file (server file matches), download it back (byte-identical),
  with progress/status events updating the panel. A non-SSH session reports the expected error.
  Delete/rename UI is not wired yet.
- ZMODEM dialogs: ask-dir, ask-files, unknown-direction and conflict prompts are wired to core ZMODEM.
  A mock SSH server injects a ZRQINIT needle: the POC shows the unknown-direction prompt, and choosing
  receive opens the directory prompt.
- ZMODEM receive E2E with real lrzsz (core-level probe `poc/egui-poc/examples/zmodem_probe.rs`):
  local PTY + `sz -b` sent a 100,000-byte binary file, the core receiver auto-started on the ask-dir
  event, progress events fired, and the saved file matched byte-for-byte (`ZMODEM_RX_OK`).
  ZMODEM send (rz peer), conflict resolution and cancellation are not yet tested end-to-end.

Not yet done / remaining:

- UI interaction parity still to do: the SFTP panel uses POC inline path/upload/download fields instead of
  1.0's read-only path label, double-click list, right-click context menus, input dialogs and native file
  pickers; the profile list is still a dialog with row buttons instead of the 1.0 sidebar tree with
  double-click/context-menu actions; the manual SSH dialog has no 终端/转发 tabs; the profile editor lacks the
  1.0 Shell browse/clear buttons.
- SFTP delete/rename UI.
- ZMODEM send-direction / conflict-resolution / cancelled-transfer end-to-end tests.
- Manual host-key prompt accept/reject button test (auto-accept path verified).
- Linux fcitx/ibus IME verification; Windows clipboard copy/paste automation; release throughput benchmarks;
  wgpu vs glow comparison.

## Layout

- `xtshell-terminal/` - forked egui terminal widget with external byte feed.
- `egui-poc/` - eframe demo backed by `crates/xtshell-core` (local PTY + SSH tabs, host-key/auth prompts,
  profile editor, SFTP panel, ZMODEM dialogs).
