# xtshell 2.0 / egui POC (P0)

This directory is the isolated POC branch for replacing Tauri/WebView with egui.
It does not modify or depend on the 1.x Tauri app.

## Run

```bash
cd poc/egui-poc
cargo run
```

Requires a desktop session (X11/Wayland). On Linux the POC uses the system font
`/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf`; on Windows it uses
`C:\Windows\Fonts\simhei.ttf`. Override with `XTSHELL_CJK_FONT=/path/to/font.ttf`.

Automation hooks used by the POC:

- `POC_TITLE=...` overrides the window title (useful when WSLg keeps a stale RDP window).
- `POC_SSH_HOST/PORT/USER/PASSWORD` pre-opens one SSH tab at startup.
- `POC_SSH_AUTO_INPUT=1` was used during validation; it is not part of the current source.

## Current P0 status

Verified in this POC:

- eframe 0.38 + `xtshell-terminal` (egui 0.38 / alacritty_terminal 0.26) builds and runs.
- Local PTY tabs via `portable-pty`, using the transport-agnostic `feed()` path.
- Shell input/output, `echo`, `vim` alternate screen, resize (PTY `stty size` follows the window).
- CJK font rendering and committed CJK text; scrollback; copy/paste; `seq 1 20000` rough check.
- SSH tab: password auth, PTY + shell, output feed, input write, resize (window-change).
  Verified against a local Node `ssh2` mock server (connect/auth/data/input echo/resize).
  Host key verification is intentionally accept-all and authentication is password-only for POC.
- Native Windows release build (via `cargo xwin build --release --target x86_64-pc-windows-msvc`)
  runs on Windows: cmd.exe ConPTY, CJK `simhei.ttf` font, ASCII input/echo, UNC cwd guard.
- IME: terminal sets egui `IMEOutput` (`IMEPurpose::Terminal`), accepts `ImeEvent::Commit`,
  and draws a basic inline preedit overlay.

Not yet done:

- Manual real-IME verification under Microsoft Pinyin and Linux fcitx/ibus (the automated WSLg /
  SendKeys runs are not a reliable IME-composition test). Preedit overlay is minimal.
- Clipboard copy/paste on native Windows was not reliably automated (Linux copy/paste was verified).
- Release-mode throughput/latency benchmarks; wgpu vs glow comparison.
- SSH visual verification on native Windows (transport is shared and was verified on Linux).
- Host-key verification/known_hosts, key auth, and SFTP/ZMODEM are out of P0 scope.

## Layout

- `xtshell-terminal/` - forked egui terminal widget with external byte feed.
- `egui-poc/` - eframe demo with local PTY and SSH tabs.
