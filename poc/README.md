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

Not yet done:

- Real IME preedit rendering (the `ImeEvent::Commit` path is wired; fcitx/ibus and Windows IME
  still need manual testing).
- Visual confirmation of the SSH tab on a clean desktop (the WSLg RDP window got stuck during
  the SSH visual check; local PTY rendering was confirmed visually, and SSH data/input/resize
  were confirmed via the mock server).
- Windows build/run of the POC (cross-build and native WebView-free test).
- Release-mode throughput/latency benchmarks; wgpu vs glow comparison.
- Host-key verification/known_hosts, key auth, and SFTP/ZMODEM are out of P0 scope.

## Layout

- `xtshell-terminal/` - forked egui terminal widget with external byte feed.
- `egui-poc/` - eframe demo with local PTY and SSH tabs.
