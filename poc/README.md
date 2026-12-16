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
- Profile/sidebar tree (1.0 SessionSidebar): the left sidebar has a 会话/SFTP panel strip (the SFTP tab is
  enabled only for an active SSH session; the toolbar SFTP icon / 工具→SFTP connects and switches to it). The sessions tab
  shows a folder/profile tree sorted by name, with expand/collapse carets, child counts, folder context menu
  (新建连接/新建目录/重命名/删除), profile context menu (连接/编辑/重命名/删除), double-click folder name to
  inline-rename, double-click profile to connect, and a root/empty-area context menu (新建连接/新建目录).
  New connections opened from a folder are saved into that folder. Folders/profiles can be dragged onto a
  folder row or the root blank area to move them (egui DnD payload, wired to core move_folder/move_session).
  The sidebar `«` button collapses it to a 26px vertical 会话 strip; clicking the strip expands it, and opening
  SFTP via the toolbar expands the sidebar. The old 会话档案 dialog and `档案…` top button were removed. The
  SFTP panel moved from a right drawer into the sidebar SFTP tab. Verified visually on Windows with seeded
  folders/profiles (Work count 2, Root SSH); drag/drop and collapse clicks were compile-checked, not automated.
- Profile editor dialog: opened from the sidebar (`新建连接`/`新建目录` or profile `编辑`); the form covers name,
  protocol (ssh/telnet/serial/local), host/port/user/password, remember-password (a blank password preserves a
  stored secret), SSH private key + passphrase, serial settings, local shell + args, terminal appearance
  (encoding/font/size/color) and SSH forward/SOCKS5 settings, preserving folder on edit. Creating a local profile
  through the UI was verified in `sessions.yaml` (`profile saved: ...`); edit/delete are wired to the same store
  but were not separately clicked through.
- 1.0 component-type parity for the session/profile form: 常规/终端/转发 tabs; protocol, serial port/baud/data
  bits/stop bits/parity, encoding/font/color are ComboBox dropdowns; SSH auth mode is a 密码/私钥 segment toggle
  with conditional fields; remember-password is a checkbox with the 1.0 wording; local Shell/args are inputs
  with 浏览…/清除 buttons (native file picker via rfd); SOCKS5 is a checkbox + port; port forwarding is a table
  with + 添加/✕. New-profile defaults match 1.0 (ssh, remember-password off, utf-8, dark, 13px). The
  `新建` menu/toolbar action opens the same 1.0-style dialog for any protocol (ssh/telnet/serial/local), connects with the
  submitted config and saves the profile like 1.0; the previous compact manual SSH dialog was removed. Verified
  visually on Windows and the hook-created SSH session/profile were checked via logs and sessions.yaml.
- 1.0 MenuBar/Toolbar and terminal tab bar: 文件/编辑/会话/设置/工具/帮助 menus with the 1.0 item set
  (新建, 退出, 复制, 粘贴, 断开, 重连, 日志, 字体, 编码, 配色, 主题→深色/浅色, 默认设置, SFTP, MCP, 关于);
  compact glyph icon buttons with the 1.0 hover titles; tabs show state icons (✓/◌/✗) and a per-tab close button;
  Ctrl+N opens 新建会话; About/MCP/启动日志 dialogs and light/dark app theme switching are wired. Added
  encoding/font/color/defaults dialogs (see below); verified main window and font/defaults dialogs via Windows
  screenshots.
- Session appearance/encoding/log/clipboard: per-tab font family/size, color scheme and encoding overrides;
  profile-launched tabs inherit and persist changes back to their profile (updates via ProfileStore);
  encoding uses encoding_rs decoding for GBK/GB18030/Big5/Latin-1; color schemes map to terminal palettes
  (dark/light/solarized-dark/solarized-light) with system fonts loaded as named egui families when available
  (Consolas/Courier New/DejaVu etc.; unavailable fonts fall back to monospace). Fonts/encoding/配色 dialogs
  follow 1.0 layout (font dialog saves to profile-only; encoding applies to current session; appearance saves to
  profile); 默认设置 dialog covers font/size/encoding/color/local Shell+args and updates the active session's
  encoding and profile appearance. 断开 closes the active tab; 重连 is enabled for closed tabs and uses core
  `take_closed` with a short race retry, preserving title/protocol/profile/appearance; 复制/粘贴 use the
  terminal selection and system clipboard (arboard); session 日志 starts/stops core logs via a native save
  dialog.
- Core robustness fix: the closed-signal callback no longer calls `tokio::spawn` unconditionally; when the
  local PTY waiter thread closes a session outside a Tokio runtime it falls back to a tiny current-thread
  runtime before `mark_closed`, avoiding a panic. Core tests: 77 pass.
- Credential re-entry: a profile launched without a stored credential raises `SSH 认证失败` with the profile name
  and error; entering the password and pressing 重试 opens a new connected SSH tab (mock server logged auth ok,
  PTY and window-change; tab titled `SSH 档案 <name>`).
- Keyboard focus fix: the terminal only takes focus when clicked/new tab, instead of surrendering/stealing
  focus every frame; dialog and panel text fields keep keyboard focus (verified by pasting paths into SFTP fields).
- SFTP panel (in the sidebar SFTP tab) uses 1.0 interaction types: read-only path label; entry list with double-click directories
  and a `..` parent row; right-click an entry name for 下载/重命名/删除; right-click the path or size area for
  上传文件…/新建目录; in-app input dialog for new directory/rename; native file pickers (rfd) for upload/download.
  Delete/rename are wired to core SFTP. E2E verified against a local Node ssh2 SFTP server: listing, and renaming
  `/docs` to `/docs2` through the right-click + input dialog (server logged the rename and refreshed the list).
  The context menu and input dialog were visually checked on Windows. A non-SSH session reports the expected error.
  Upload/download native pickers compile for Windows; their dialogs were not automated.
- ZMODEM dialogs: ask-dir, ask-files, unknown-direction and conflict prompts are wired to core ZMODEM.
  A mock SSH server injects a ZRQINIT needle: the POC shows the unknown-direction prompt, and choosing
  receive opens the directory prompt.
- ZMODEM receive E2E with real lrzsz (core-level probe `poc/egui-poc/examples/zmodem_probe.rs`):
  local PTY + `sz -b` sent a 100,000-byte binary file, the core receiver auto-started on the ask-dir
  event, progress events fired, and the saved file matched byte-for-byte (`ZMODEM_RX_OK`).
  ZMODEM send (rz peer), conflict resolution and cancellation are not yet tested end-to-end.

Not yet done / remaining:

- Verification still pending: SFTP upload/download native dialog click automation; sidebar DnD/collapse,
  SFTP-tab layout, disconnect/reconnect and clipboard UI click-throughs; ZMODEM send-direction /
  conflict-resolution / cancelled-transfer end-to-end tests; manual host-key accept/reject button test;
  Linux fcitx/ibus IME; Windows clipboard copy/paste automation; release throughput benchmarks; wgpu vs glow
  comparison.
- POC 默认设置目前仅保存在内存中，重启后回到内置值（1.0 使用 localStorage 持久化）。

## Layout

- `xtshell-terminal/` - forked egui terminal widget with external byte feed.
- `egui-poc/` - eframe demo backed by `crates/xtshell-core` (local PTY + SSH tabs, host-key/auth prompts,
  profile editor, SFTP panel, ZMODEM dialogs).
