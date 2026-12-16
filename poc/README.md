# xtshell 2.0 / egui POC (P0)

This directory is the isolated POC branch for replacing Tauri/WebView with egui.
It does not modify or depend on the 1.x Tauri app.

## Run

```bash
cd poc/egui-poc
cargo run
```

Requires a desktop session (X11/Wayland). On WSL2, run from WSLg.
On Linux the POC uses the system font `/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf`;
on Windows it uses `C:\Windows\Fonts\simhei.ttf`. Override with `XTSHELL_CJK_FONT=/path/to/font.ttf`.

## Current P0 status

Verified in this POC:

- eframe 0.38 + `xtshell-terminal` (egui 0.38 / alacritty_terminal 0.26) builds and runs.
- Local PTY tabs via `portable-pty`, using the transport-agnostic `feed()` path.
- Shell input/output, `echo`, `vim` alternate screen, resize (PTY `stty size` follows the window).
- CJK font rendering and committed CJK text; scrollback; copy/paste.
- `seq 1 20000` completes in the debug/WSLg llvmpipe build without freezing (rough check only).

Not yet done:

- SSH tab (transport implementation and a test server/client). This is the next step.
- Real IME preedit rendering (commit path is added; fcitx/ibus and Windows IME still need testing).
- Windows build/run of the POC.
- Release-mode throughput/latency benchmarks; wgpu vs glow comparison.
- Known-host verification and SFTP/ZMODEM are out of P0 scope.

## Layout

- `xtshell-terminal/` - forked egui terminal widget with external byte feed.
- `egui-poc/` - eframe demo with local PTY tabs.
