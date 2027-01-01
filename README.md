<p align="center">
  <img src="src-tauri/icons/128x128@2x.png" alt="xtshell" width="112">
</p>

<h1 align="center">xtshell</h1>

<p align="center">
  <b>A native desktop terminal and remote desktop manager for SSH, Telnet, serial consoles, local shells, and RDP.</b><br>
  Built in Rust with egui/eframe — no WebView or Electron. SFTP, ZMODEM, port forwarding, SOCKS5, X11 forwarding, diagnostics, a local MCP server, and CPU software rendering are built in.
</p>

<p align="center">
  <a href="https://github.com/rayner-luo/xtshell/releases/latest"><img src="https://img.shields.io/github/v/release/rayner-luo/xtshell?style=flat-square&color=0B7285&label=release" alt="Latest release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-0B7285?style=flat-square" alt="MIT license"></a>
  <img src="https://img.shields.io/badge/Rust-stable-orange?style=flat-square&logo=rust&logoColor=white" alt="Rust stable">
  <img src="https://img.shields.io/badge/Windows%20%7C%20macOS%20%7C%20Linux-4D6BFE?style=flat-square" alt="Windows, macOS and Linux">
  <img src="https://img.shields.io/badge/Linux%20glibc-%E2%89%A5%202.31-0B7285?style=flat-square" alt="Linux packages require glibc 2.31 or newer">
</p>

<p align="center">
  <a href="https://github.com/rayner-luo/xtshell/releases/latest">Download</a> ·
  <a href="#install-and-quick-start">Quick start</a> ·
  <a href="#supported-platforms-and-protocols">Platforms &amp; protocols</a> ·
  <a href="#core-capabilities">Capabilities</a> ·
  <a href="#faq">FAQ</a> ·
  <a href="#further-documentation">Docs</a> ·
  <a href="README.zh-CN.md">中文文档</a>
</p>

`xtshell` is an MIT-licensed native desktop application written in Rust. It brings SSH, Telnet, serial consoles, local shells, and IronRDP-backed graphical RDP sessions into one workspace, with a terminal widget built on `alacritty_terminal` and an interface rendered by `egui`/`eframe` — no WebView, Electron, or separate browser runtime.

The UI-independent `xtshell-core` crate owns connection protocols, sessions, profiles, SFTP, and ZMODEM; `xtshell-terminal` provides the terminal widget; and `xtshell-rdp` contains the embedded RDP backend. Profiles, encrypted credentials, `known_hosts`, and settings stay on the local machine. xtshell 2.x reuses the 1.x `com.rayner.xtshell` data directory, so existing sessions and host records remain available after upgrading.

The current release is **2.1.0**. GitHub Actions builds the Windows and macOS packages. Linux `.deb`/`.rpm` packages are built locally in Docker (Ubuntu 20.04, glibc 2.31 baseline), use standard file names, and are uploaded to the same Release.

<p align="center">
  <img src="docs/screenshots/main.png" alt="xtshell main window with the session tree in the left sidebar and a terminal workspace on the right" width="920">
</p>

<p align="center">
  <sub>Main window: sessions, SFTP, and collapse controls live in the left vertical rail. The established layout shown here is carried into 2.1.0.</sub>
</p>

## Install and quick start

Download the package for your platform from [Releases](https://github.com/rayner-luo/xtshell/releases/latest). The [platform table](#supported-platforms-and-protocols) lists every release asset and its requirements.

### Install the package

- **Windows 10/11 x64:** download and run `xtshell-2.1.0-win64-upx.exe`. It is a single UPX-compressed portable executable; no installer or separate runtime is needed.
- **macOS 12+:** open the DMG and drag the app into **Applications**. Builds are ad-hoc signed and not notarized; if Gatekeeper blocks the first launch, right-click the app and choose **Open**.
- **Linux x64 / arm64:** install the `.deb` or `.rpm` package for your architecture. Linux packages require **glibc ≥ 2.31** and an X11 or Wayland desktop session.

```sh
# Debian / Ubuntu (use xtshell_2.1.0_arm64.deb on arm64)
sudo apt install ./xtshell_2.1.0_amd64.deb

# RHEL / Fedora (use xtshell-2.1.0-1.aarch64.rpm on arm64)
sudo dnf install ./xtshell-2.1.0-1.x86_64.rpm
```

### Complete your first connection

1. Launch xtshell and press `Ctrl+N` (or click **New Session**).
2. Choose the protocol, fill in the endpoint details, and optionally adjust the terminal or forwarding tabs. For a quick local test, choose **Local Shell** and leave the shell path empty to use the system default (Windows `cmd.exe` / Unix `$SHELL`).
3. Connect. The first SSH connection asks you to confirm the host key; the first RDP connection asks you to confirm the server certificate fingerprint.
4. Manage saved profiles in the left tree. Right-click to create connections or folders, edit, rename, delete, or connect; the toolbar and menu bar expose the same daily actions.

> **Basic displays and GPU-less hosts:** Windows uses DirectX 12 by default and automatically restarts in CPU software rendering mode if GPU initialization fails. You can force it with `--software`, `--renderer=software`, or `XTSHELL_RENDERER=software`; `WGPU_BACKEND=gl` still forces the GPU OpenGL path. CPU rendering needs no DirectX 12, Vulkan, or OpenGL and suits pure terminal work on Windows Server 2016 / RDP basic-display hosts, though large embedded RDP frames are limited by CPU performance. The runtime log is `xtshell.log` in the data directory.

## Supported platforms and protocols

### Platform packages

| Platform | Architecture | Release asset | Notes |
| --- | --- | --- | --- |
| Windows 10/11 | x64 | `xtshell-<version>-win64-upx.exe` | Portable single executable, UPX `--best --lzma` |
| macOS 12+ | Apple Silicon (arm64) | `xtshell_<version>_aarch64.dmg` | DMG, ad-hoc signed, not notarized |
| macOS 12+ | Intel (x64) | `xtshell_<version>_x64.dmg` | DMG, ad-hoc signed, not notarized |
| Debian / Ubuntu | amd64 | `xtshell_<version>_amd64.deb` | Built in Ubuntu 20.04 Docker, glibc ≥ 2.31 |
| Debian / Ubuntu | arm64 | `xtshell_<version>_arm64.deb` | Built in Ubuntu 20.04 Docker, glibc ≥ 2.31 |
| RHEL / Fedora | x86_64 | `xtshell-<version>-1.x86_64.rpm` | Built in Ubuntu 20.04 Docker, glibc ≥ 2.31 |
| RHEL / Fedora | aarch64 | `xtshell-<version>-1.aarch64.rpm` | Built in Ubuntu 20.04 Docker, glibc ≥ 2.31 |

All Linux packages share the **glibc ≥ 2.31** baseline (Ubuntu 20.04+, Debian 11+, Kylin V10, openKylin, RHEL/Fedora 9+, and compatible distributions) and use standard file names — there is no separate openKylin flavor. They are built locally with Docker in Ubuntu 20.04 and uploaded to each Release; GitHub Actions builds only Windows and macOS. Release pages show GitHub-computed SHA-256 digests for every asset, and the workflow attaches `SHA256SUMS.txt` for the CI-built Windows/macOS files.

### Protocol support

| Protocol | Capabilities |
| --- | --- |
| **SSH** | Password, private key, and key passphrase authentication; `known_hosts` host-key verification with a first-use prompt and change warning; local port forwarding, SOCKS5 dynamic proxy, X11 forwarding, SFTP, and ZMODEM within a session. |
| **RDP** | Embedded graphical session via IronRDP: password/NLA authentication, first-use certificate fingerprint confirmation, keyboard/mouse/wheel input, clipboard redirection (file transfer on Windows/macOS; text and images on Linux), shared folders, and default-printer redirection. Default resolution is 1280×800 and is configurable per profile. Audio and camera redirection are not included yet. While the remote desktop has focus, arrow keys, Tab, and Escape stay in the RDP session. |
| **Telnet** | IAC negotiation spans arbitrary data chunks so control bytes do not leak into terminal output. |
| **Serial** | Configurable serial port, baud rate, data bits, stop bits, and parity. |
| **Local Shell** | Runs a shell in a local PTY; the executable path and launch arguments are configured separately. |

On Windows, RDP profile redirection supports multiple shared directories and enables Easy Print; on macOS and Linux, the first configured directory is shared.

## Core capabilities

### Native terminal and remote-desktop workspace

Every connection opens as a tab in the same native window.

- **Session control.** Switch, close, disconnect, reconnect, rename, and clone tabs. Tabs show connection state, the tab strip scrolls with ‹ / › controls when it overflows, and the active tab is always kept in view.
- **Profile tree.** Organize SSH, Telnet, serial, local shell, and RDP profiles in folders. Create, edit, delete, drag-and-drop, inline-rename, and connect from context menus. The profile editor groups settings into **General**, **Terminal**, and **Forwarding** tabs.
- **Local credentials.** Passwords and private-key passphrases are encrypted with AES-256-GCM and stored in `sessions.yaml`. Remembering a secret is opt-in; submitting a blank password while editing keeps the existing stored secret.
- **SSH trust.** Host keys are verified against `known_hosts`, first connections require confirmation, and changed keys raise a warning.
- **Graphical RDP.** RDP profiles include resolution, clipboard/folder/printer redirection, and authentication settings. The first connection asks for certificate fingerprint confirmation. Remote audio and camera redirection are not supported yet.

### Files, forwarding, and diagnostics

- **SFTP in the sidebar.** For an SSH session, switch to the SFTP tab to browse directories, upload and download files, create folders, rename entries, and delete recursively. A right-click menu provides file and directory actions, and the path bar supports direct navigation.
- **ZMODEM transfers.** Remote `sz` (receive) and `rz` (send) are bridged to native file and folder pickers. Name conflicts can be overwritten, skipped, or automatically renamed. Protocol markers and trailing line breaks are cleaned from terminal output.
- **SSH local port forwarding.** Rules in a profile’s Forwarding tab listen on a local address/port and tunnel through the session to a remote target. Per-session status shows listeners, targets, and failures, and forwarding stops when the session closes.
- **SOCKS5 dynamic proxy.** Equivalent to `ssh -D`, it listens only on `127.0.0.1`, requires no authentication, supports CONNECT, and starts and stops with the session.
- **X11 forwarding (2.1.0).** The SSH Forwarding tab can request `x11-req` and bridge server `x11` channels to a local X server. xtshell reads the MIT-MAGIC-COOKIE-1 for the current display from `XAUTHORITY` / `~/.Xauthority`; if no cookie is found, it uses a random cookie (the local X server must allow that connection). Unix sockets, the macOS XQuartz socket path, and TCP are supported. With no `DISPLAY`, it tries display `:0` via `127.0.0.1:6000`.
- **Port diagnostics.** **Tools → Diagnostics** probes a single port, a list, or a range (for example `22,80,443,8000-8010`) against a host or IP. Results show open, closed, timeout, and error states with elapsed time; scans run concurrently and can be stopped or cleared.

### Terminal ergonomics and interface

- **Fonts, colors, and encodings.** Configure defaults or per-session overrides for font family, font size, terminal color scheme, and encoding. Supported encodings include UTF-8, GBK, GB18030, Big5, and Latin-1; per-tab overrides can be saved back to the profile.
- **Optional scrollbar.** **Settings → Defaults → Terminal scrollbar → Show scrollbar** enables a draggable terminal scrollbar for browsing scrollback history. It is off by default, and the choice is persisted in `settings.json`.
- **Clipboard and logs.** Selecting text copies it automatically, right-click pastes inside a terminal, and session logging strips ANSI control sequences before writing text logs.
- **Interface languages and themes.** Switch between Simplified Chinese, Traditional Chinese, and English from **Settings → Language**, and between dark and light themes with multiple terminal color schemes.
- **RDP keyboard focus.** When the RDP desktop is focused, arrow keys, Tab, and Escape are reserved for the remote session instead of moving focus into the surrounding UI.

### Local MCP automation

xtshell embeds a local MCP Streamable HTTP server with stateless JSON responses. MCP-capable clients can connect directly and create, operate, and read xtshell sessions.

- **Endpoint:** `http://127.0.0.1:9567/mcp` by default, listening only on loopback.
- **Port fallback:** if the default port is in use, xtshell tries consecutive ports until one binds. Set `XTSHELL_MCP_PORT` to choose the starting port; **Tools → MCP** shows the actual address and can copy the URL or a client configuration.
- **Seven tools:** `create_session`, `close_session`, `list_sessions`, `list_profiles`, `connect_profile`, `send_input`, and `get_output`.
- **Local scope:** the service is not exposed on external interfaces. Do not forward its port to untrusted networks.

### Native rendering with software fallback

The desktop UI uses `egui`/`eframe` with `wgpu` by default. The terminal widget is built on `alacritty_terminal`. When GPU initialization fails, xtshell starts a new process using a CPU renderer (winit + egui-winit + a custom software rasterizer + softbuffer). CPU mode does not depend on DirectX 12, Vulkan, or OpenGL and supports menus, dialogs, terminal output, and RDP frame updates; large RDP frames are slower on CPU. Run with `--software` or `--renderer=software` to force it.

## How it works and security boundaries

```text
xtshell desktop app (egui / eframe)
├── terminal tabs: SSH · Telnet · Serial · Local shell
├── graphical tab: RDP (IronRDP)
├── workspace tools: profiles · SFTP · ZMODEM · forwarding · diagnostics · MCP
└── local data: com.rayner.xtshell (sessions.yaml, secret.key, known_hosts, settings.json)
```

### Local-first data

xtshell reuses the 1.x data directory, so profiles, keys, and host records carry over directly:

| Platform | Default data directory |
| --- | --- |
| Windows | `%APPDATA%\com.rayner.xtshell` |
| macOS | `~/Library/Application Support/com.rayner.xtshell` |
| Linux | `$XDG_DATA_HOME/com.rayner.xtshell` (default `~/.local/share/com.rayner.xtshell`) |

- `sessions.yaml` stores session profiles and folders; `secret.key` is the local encryption key; `known_hosts` stores trusted SSH host keys; `settings.json` stores 2.x interface and terminal defaults.
- Set `XTSHELL_DATA_DIR=/path/to/data` to run with an isolated or temporary data directory.
- **Protect the entire data directory like a password store**, especially `secret.key`. Passwords and private-key passphrases are encrypted with AES-256-GCM, and decryption requires the local key.

### Trust and network boundaries

- **SSH:** `known_hosts` verification with explicit first-use confirmation and changed-key warnings.
- **RDP:** password/NLA authentication and a first-use server certificate fingerprint prompt.
- **X11 forwarding:** uses a local X server and the current display’s cookie when available; without a cookie it falls back to a random one, which only works if that X server permits the connection.
- **MCP:** loopback-only HTTP service on `127.0.0.1`; do not expose it externally.
- **Forwarding and proxies:** local port forwarding and SOCKS5 are session-scoped and stop when the SSH session closes. SOCKS5 binds to `127.0.0.1` only.
- **Upgrading from 1.x:** 2.x reads the existing `sessions.yaml`, `secret.key`, and `known_hosts` without a conversion step and keeps new UI/terminal settings in a separate `settings.json`. The older Tauri-based [v1.3.3 release](https://github.com/rayner-luo/xtshell/releases/tag/v1.3.3) remains available for legacy environments.

## What's new in 2.1.0

- **Terminal scrollbar toggle.** **Settings → Defaults → Terminal scrollbar → Show scrollbar** enables a draggable scrollbar for scrollback history; it is disabled by default and saved in `settings.json`.
- **SSH X11 forwarding.** The Forwarding tab of an SSH profile can now request `x11-req` and bridge server `x11` channels to a local X server.
- **Settings menu polish.** The Settings dropdown matches the width of the other top-level menus, and its **Default** row uses the same icon sizing and alignment as **Theme** and **Language**.
- **macOS sidebar resizing.** The sidebar boundary can be dragged to the right again, with left-side narrowing and width bounds preserved.
- **RDP focus fix.** When the remote desktop is focused, arrow keys, Tab, and Escape stay in the RDP session.
- **Unified Linux packaging.** Linux packages are built locally with Docker (Ubuntu 20.04), use standard file names, and share a glibc ≥ 2.31 baseline. The separate openKylin flavor was retired; GitHub Actions builds Windows and macOS only.

## FAQ

### Does xtshell require Electron, a WebView, or a separately installed runtime?

No. The interface is rendered natively with `egui`/`eframe` in Rust. The Windows download is a single portable executable, macOS is distributed as a DMG, and Linux packages install the native binary. Terminal emulation uses `alacritty_terminal`, and RDP uses IronRDP.

### Can I run xtshell on Windows Server 2016 or a cloud RDP host with only a basic display adapter?

Yes. Windows uses DirectX 12 by default and automatically falls back to CPU software rendering in a new process if GPU initialization fails. You can force CPU mode with `--software`, `--renderer=software`, or `XTSHELL_RENDERER=software`. `WGPU_BACKEND=gl` can still force the GPU OpenGL path. CPU mode is suitable for terminal work on basic-display hosts; large embedded RDP frames will be slower because they are rendered by the CPU.

### Which Linux distributions are supported, and why is there no separate openKylin package?

All Linux packages target **glibc ≥ 2.31** and are built in an Ubuntu 20.04 Docker environment, so one standard package set covers Ubuntu 20.04+, Debian 11+, Kylin V10, openKylin, RHEL/Fedora 9+, and compatible distributions. Asset names are `xtshell_<version>_amd64.deb`, `xtshell_<version>_arm64.deb`, `xtshell-<version>-1.x86_64.rpm`, and `xtshell-<version>-1.aarch64.rpm`. GitHub Actions intentionally builds only Windows and macOS; Linux packages are built locally with Docker and uploaded to the Release.

### Can I keep my 1.x sessions, keys, and known hosts?

Yes. xtshell 2.x uses the same `com.rayner.xtshell` data directory as 1.x and loads existing `sessions.yaml`, `secret.key`, and `known_hosts` directly. New 2.x settings are stored separately in `settings.json`. The 1.x Tauri release is still available at [v1.3.3](https://github.com/rayner-luo/xtshell/releases/tag/v1.3.3).

### Does RDP support audio or camera redirection?

Not yet. RDP currently supports clipboard redirection (text and images on Linux; file transfer on Windows and macOS), shared folders, and default-printer redirection, plus keyboard, mouse, and wheel input. Audio and camera redirection are not implemented.

### What do I need for SSH X11 forwarding?

The local machine needs a running X server. `DISPLAY` selects the target display; if it is unset, xtshell tries display `:0` through `127.0.0.1:6000`. xtshell reads MIT-MAGIC-COOKIE-1 from `XAUTHORITY` or `~/.Xauthority` for the current display; if no matching cookie exists, it generates a random cookie, which requires the local X server to allow that connection. Unix sockets, the macOS XQuartz socket path, and TCP are supported.

### How are credentials stored, and is the MCP server reachable from the network?

Passwords and private-key passphrases are encrypted with AES-256-GCM and stored locally using `secret.key`; protect the whole data directory. The MCP server binds only to `127.0.0.1:9567` (or the next free port from `XTSHELL_MCP_PORT`) and is not exposed to external interfaces by default. Do not port-forward it to untrusted networks.

### Is xtshell free and open source?

Yes. xtshell is released under the [MIT License](LICENSE). The source, issue tracker, releases, and documentation are hosted at [rayner-luo/xtshell](https://github.com/rayner-luo/xtshell).

## Further documentation

| Document | What it covers |
| --- | --- |
| [Releases](https://github.com/rayner-luo/xtshell/releases) | Downloadable builds, checksums, and release notes for every version |
| [Desktop app development guide](apps/xtshell-desktop/README.md) | 2.x architecture, automation/debug environment variables, build and packaging details, and module layout (Chinese) |
| [Core library README](crates/xtshell-core/README.md) | UI-independent modules, host integration, and core tests (English) |
| [Terminal widget README](crates/xtshell-terminal/README.md) | The `egui_term` fork, differences from upstream, and license notes (English) |
| [Release workflow](.github/workflows/release.yml) | GitHub Actions pipeline for Windows/macOS builds and Release publishing |
| [Legacy 1.x release](https://github.com/rayner-luo/xtshell/releases/tag/v1.3.3) | Historical Tauri + Vue/WebView2 version |

### Repository layout

```text
apps/xtshell-desktop/     2.x native desktop app (egui / eframe, winit, softbuffer)
crates/xtshell-core/      UI-independent core: sessions, protocols, profiles, SFTP, ZMODEM
crates/xtshell-terminal/  Terminal widget based on alacritty_terminal (egui_term fork)
crates/xtshell-rdp/       Embedded RDP backend built on IronRDP
src/, src-tauri/          1.x Tauri + Vue legacy source (retained)
docs/                     README screenshots
.github/workflows/        Release workflows
```

## Development, acknowledgements, and license

### Build from source

You need Rust stable (1.89+ recommended), Git, and a local desktop environment.

- **Windows:** Visual Studio Build Tools (C++/MSVC) and the `x86_64-pc-windows-msvc` Rust target.
- **macOS:** Xcode Command Line Tools.
- **Linux (Ubuntu 22.04/24.04):**

```sh
sudo apt-get update
sudo apt-get install -y build-essential cmake pkg-config \
  libssl-dev libudev-dev libwayland-dev libxkbcommon-dev \
  libx11-dev libxcb1-dev libxcb-render0-dev libxcb-shm0-dev \
  libxcursor-dev libxrandr-dev libxi-dev libgl1-mesa-dev libfontconfig1-dev
```

```sh
# Build, test, and run the desktop app
cd apps/xtshell-desktop
cargo build --release --locked --bin xtshell2
cargo test --locked --bin xtshell2
cargo run --release --locked --bin xtshell2   # add "-- --software" for CPU rendering

# Core library tests
cd ../../crates/xtshell-core
cargo test

# Terminal widget tests
cd ../xtshell-terminal
cargo test
```

Windows cross-compilation from Linux, packaging scripts, and automation hooks are documented in the [desktop app development guide](apps/xtshell-desktop/README.md).

### Build Linux packages with Docker

Linux packages are not produced by GitHub Actions. They are built locally in an Ubuntu 20.04 container with a **glibc 2.31** baseline:

```sh
cd apps/xtshell-desktop
bash scripts/build-linux-docker.sh
```

On an x86_64 Linux/WSL host this builds both amd64 and arm64 packages; on an arm64 host it builds the native arm64 packages. Outputs go to `apps/xtshell-desktop/dist/` with the standard names listed above. `package-linux-native.sh` defaults to `GLIBC_MIN=2.31` and writes `libc6 (>= 2.31)` into the Debian control file and `glibc >= 2.31` into the RPM requirements.

### Release process

Bump the version in `apps/xtshell-desktop/Cargo.toml` (and `Cargo.lock`), commit, then push a `v2.*` tag such as `v2.1.0`. The [Release workflow](.github/workflows/release.yml) builds Windows x64 and macOS x64/arm64, creates or updates the GitHub Release, and attaches the artifacts plus `SHA256SUMS.txt`. Linux `.deb`/`.rpm` packages are built locally with Docker and uploaded to the same Release; the workflow preserves manually uploaded Linux assets when it runs again.

### Acknowledgements

xtshell builds on the Rust open-source ecosystem. Thanks to [egui / eframe](https://github.com/emilk/egui), [alacritty_terminal](https://github.com/alacritty/alacritty), [egui_term](https://github.com/kemokempo/egui_term), [IronRDP](https://github.com/Devolutions/IronRDP), [russh](https://github.com/Eugeny/russh), [russh-sftp](https://github.com/Eugeny/russh-sftp), [rmcp](https://github.com/modelcontextprotocol/rust-sdk), and the other crates that make this project possible. The terminal widget in `crates/xtshell-terminal` is a fork of `egui_term`; the original copyright and MIT license notice are retained.

### License

xtshell is released under the [MIT License](LICENSE). © 2026 rayner-luo.
