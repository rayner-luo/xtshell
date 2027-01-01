# xtshell

**SSH / Telnet / Serial / Local Shell / RDP 原生桌面终端与远程桌面管理工具。**

xtshell 2.0 使用 Rust 与 `egui`/`eframe` 原生渲染，不依赖 WebView 或 Electron；无可用图形适配器时支持切换 CPU 软件渲染；终端控件基于 `alacritty_terminal`（Rust 版）。
连接协议、会话、档案、SFTP、ZMODEM 等能力集中在无 UI 依赖的 `xtshell-core` 中，由原生应用、终端控件和核心库分层实现。

当前版本：**2.0.5** · [下载最新版](https://github.com/rayner-luo/xtshell/releases/latest) · [全部 Releases](https://github.com/rayner-luo/xtshell/releases) · [MIT 许可证](LICENSE)

> **版本选择**：Windows Server 2016 / 仅有基本显示器的 RDP 云主机可使用 2.0 的 CPU 软件渲染模式（启动参数 `--software` 或环境变量 `XTSHELL_RENDERER=software`）；也可以使用 [1.x 版本](https://github.com/rayner-luo/xtshell/releases/tag/v1.3.3)（Tauri + WebView2）。

## 界面预览

![xtshell 1.3.2 主界面](docs/screenshots/main.png)

*左侧目录树与 2.0.5 一致，会话、SFTP 和收起按钮集中在左侧竖栏。*

## 功能

### 多协议终端

- **RDP**：基于 IronRDP 的内嵌图形远程桌面标签，支持密码/NLA 认证、首次证书指纹确认、键盘/鼠标/滚轮输入、剪贴板重定向（Windows/macOS 支持文件传输，Linux 支持文本/图片）、磁盘目录重定向和默认打印机重定向。新建/编辑档案时可选择桌面分辨率，默认 1280x800；Windows 支持多个目录并启用 Easy Print，macOS/Linux 当前将第一个目录作为共享目录。暂不包含音频和摄像头重定向。
- **SSH**：支持密码认证、私钥认证及私钥口令；内置 `known_hosts` 主机密钥校验，首次连接弹窗确认指纹，密钥变更时给出风险提示；转发标签页支持本地/远程端口转发、SOCKS5 动态代理和 X11 转发（需本机运行 X Server 并提供 `DISPLAY`）。
- **终端**：`设置 → 默认 → 终端滚动条 → 显示滚动条` 可开关终端右侧滚动条；开启后支持拖动滚动条浏览回滚历史。
- **Telnet**：跨数据块处理 IAC 协商序列，避免控制命令泄漏到终端输出。
- **Serial**：支持配置串口、波特率、数据位、停止位和校验位。
- **Local Shell**：在本机伪终端中运行 Shell，可分别配置可执行文件路径和启动参数。

### 会话与配置管理

- 多会话标签页，支持切换、关闭、断开、重连、重命名和克隆。
- 会话档案以文件夹树管理，支持新建、编辑、删除、拖拽整理和目录双击内联重命名。
- 档案支持 SSH、Telnet、Serial、Local、RDP 五种协议，包含终端外观和 SSH 转发配置。
- 密码与私钥口令使用 AES-256-GCM 加密后保存到本地。
- 界面支持简体中文、繁體中文和 English，提供深色/浅色主题及多种终端配色方案。

### 文件与传输

- **SFTP**：在当前 SSH 会话上打开 SFTP 面板，支持目录浏览、上传、下载、新建目录、重命名和递归删除。
- **SSH 本地端口转发**：本地监听端口经会话转发到远端目标。
- **SOCKS5 动态代理**：等价于 `ssh -D`，仅监听 `127.0.0.1`、无需认证，随会话启停。
- **ZMODEM**：支持远端 `sz`/`rz` 双向传输；同名冲突可覆盖、跳过或自动改名。
- 提供 SFTP 和端口转发状态展示。

### 网络诊断

- **端口诊断**：从「工具 → 诊断」或工具栏诊断按钮打开，可探测目标 IP/主机名的单个端口、多个端口或端口范围，例如 `22,80,443,8000-8010`；显示开放、关闭、超时、错误状态及耗时，支持并发探测、停止和清空结果。

### 终端体验

- 终端字体、字号、配色、编码可按会话调整；支持 UTF-8、GBK、GB18030、Big5、Latin-1 等编码。
- 鼠标选中自动复制；终端内右键粘贴。
- 会话日志记录，显示输出时自动剥离 ANSI 控制序列。
- 标签栏过长时可左右滚动，并自动把当前标签滚入可见区域。

### 内置 MCP 服务

- 应用内置本地 MCP Streamable HTTP 服务，默认地址为 `http://127.0.0.1:9567/mcp`，仅监听回环地址。
- 默认端口被占用时自动顺延，实际地址可在「工具 → MCP」中查看；也可通过 `XTSHELL_MCP_PORT` 指定起始端口。
- 提供 7 个工具：`create_session`、`close_session`、`list_sessions`、`list_profiles`、`connect_profile`、`send_input`、`get_output`。
- 支持 MCP 的客户端可直接连接该地址，用外部 Agent 创建、操作和读取 xtshell 会话。

## 下载与安装

最新版本：**2.0.5**。文件可从 [Releases 页面](https://github.com/rayner-luo/xtshell/releases/latest) 下载，各文件命名如下（`<version>` 为版本号）：

| 平台 | 文件 | 说明 |
| --- | --- | --- |
| Windows 10/11 x64 | `xtshell-<version>-win64-upx.exe` | UPX 便携版，免安装 |
| macOS 12+ Apple Silicon | `xtshell_<version>_aarch64.dmg` | DMG，ad-hoc 签名，未公证 |
| macOS 12+ Intel | `xtshell_<version>_x64.dmg` | DMG，ad-hoc 签名，未公证 |
| Ubuntu / Debian x64 | `xtshell_<version>_amd64.deb` | 适用于 Ubuntu 22.04 及更新的 glibc 兼容系统 |
| Ubuntu / Debian arm64 | `xtshell_<version>_arm64.deb` | 适用于 Ubuntu 22.04 及更新的 glibc 兼容系统 |
| RHEL / Fedora x64 | `xtshell-<version>-1.x86_64.rpm` | glibc ≥ 2.35 |
| RHEL / Fedora arm64 | `xtshell-<version>-1.aarch64.rpm` | glibc ≥ 2.35 |
| openKylin / 麒麟 V10 x64（glibc 2.31） | `xtshell_<version>-openKylin_amd64.deb` | Ubuntu 20.04 容器编译，依赖 `libc6 (>= 2.31)` |
| openKylin / 麒麟 V10 arm64（glibc 2.31） | `xtshell_<version>-openKylin_arm64.deb` | Ubuntu 20.04 容器交叉编译，依赖 `libc6 (>= 2.31)` |

- Windows 便携版是单个 exe，不需要单独安装运行时。Windows 默认使用 DirectX 12 渲染；主渲染后端启动失败时，程序会在新进程中自动回退到 CPU 软件渲染（winit + egui + softbuffer）。也可在启动时显式添加 `--software`（或 `--renderer=software`，或设置 `XTSHELL_RENDERER=software`）直接使用 CPU 软件渲染；设置 `WGPU_BACKEND=gl` 仍可强制使用 GPU OpenGL 路径。启动失败时会弹出错误提示，详细信息写入数据目录下的 `xtshell.log`。
- 无图形适配器的 Windows Server 2016 RDP 云主机 / 基本显示器环境，请使用 CPU 软件渲染模式；该模式不依赖 DirectX 12、Vulkan 或 OpenGL，适合纯终端与基本界面使用，内嵌 RDP 大画面帧率会受 CPU 性能限制。
- Linux 包要求 **glibc ≥ 2.35**（Ubuntu 22.04+、Debian 12+、Fedora 36+ 等）；运行环境需有可用的 X11 或 Wayland 桌面会话。
- 如需在 **麒麟 V10 / openKylin / Ubuntu 20.04 等 glibc 2.31 系统**上安装，请使用 **openKylin** 命名的兼容包（同时提供 `xtshell-<version>-openKylin-1.x86_64.rpm` / `xtshell-<version>-openKylin-1.aarch64.rpm`）。它由 Ubuntu 20.04 容器重新编译，生成的 `.deb` 依赖 `libc6 (>= 2.31)`，不会与标准 glibc ≥ 2.35 包混淆。
- 本地重新生成兼容包：x86_64 执行 [build-linux-ubuntu2004.sh](apps/xtshell-desktop/scripts/build-linux-ubuntu2004.sh)；在 x86_64 WSL/主机上交叉编译 ARM64（鲲鹏）执行 [build-linux-ubuntu2004-arm64.sh](apps/xtshell-desktop/scripts/build-linux-ubuntu2004-arm64.sh)。脚本使用 Ubuntu 20.04 容器（ARM64 使用 `aarch64-linux-gnu` 交叉工具链与 glibc 2.31 sysroot），产物输出到 `apps/xtshell-desktop/dist/`。
- macOS 包仅做 ad-hoc 签名、未经过 Apple 公证；首次运行如被拦截，请在 Finder 中右键选择「打开」。
- 每个 Release 附带 `SHA256SUMS.txt`，可用于核对下载文件的 SHA-256。

## 数据目录与 1.0 兼容

xtshell 2.0 默认复用 1.0 的数据目录，已有会话档案、密钥和主机记录可直接继续使用，无需导入或转换：

| 平台 | 默认目录 |
| --- | --- |
| Windows | `%APPDATA%\com.rayner.xtshell` |
| macOS | `~/Library/Application Support/com.rayner.xtshell` |
| Linux | `$XDG_DATA_HOME/com.rayner.xtshell`，默认 `~/.local/share/com.rayner.xtshell` |

目录中的主要文件：`sessions.yaml`（会话档案与文件夹）、`secret.key`（本地凭据加密密钥）、`known_hosts`（SSH 主机密钥）、`settings.json`（2.0 界面与终端设置）。**请像保护密码一样保护整个数据目录**，尤其是 `secret.key`。

临时测试或隔离运行时，可设置 `XTSHELL_DATA_DIR=/path/to/data` 覆盖数据目录；2.0 的完整调试环境变量见 [apps/xtshell-desktop/README.md](apps/xtshell-desktop/README.md)。

## 快速开始（从源码运行）

要求 Rust stable（建议 1.89+）和可用的本地桌面环境。

```bash
cd apps/xtshell-desktop
cargo run --release --bin xtshell2
# 无 GPU / 基本显示器 / Windows Server 2016 RDP 环境
cargo run --release --bin xtshell2 -- --software
```

Linux 上构建需要以下系统依赖（Ubuntu 22.04/24.04）：

```bash
sudo apt-get update
sudo apt-get install -y build-essential cmake pkg-config \
  libssl-dev libudev-dev libwayland-dev libxkbcommon-dev \
  libx11-dev libxcb1-dev libxcb-render0-dev libxcb-shm0-dev \
  libxcursor-dev libxrandr-dev libxi-dev libgl1-mesa-dev libfontconfig1-dev
```

Windows 需要安装 **Visual Studio Build Tools（C++/MSVC）** 与 Rust 的 `x86_64-pc-windows-msvc` 目标；macOS 需要 Xcode Command Line Tools。

### 检查与测试

```bash
# 2.0 原生应用
cd apps/xtshell-desktop
cargo check

# 核心库单元测试
cd ../../crates/xtshell-core
cargo test
```

### 发布新版本

推送 `v2.*` 格式的标签会触发 [Release](.github/workflows/release.yml) 工作流：依次构建 Windows x64、Linux x64/arm64、macOS x64/arm64 的产物，所有构建任务完成后自动创建或更新 GitHub Release，并生成 `SHA256SUMS.txt`。标签版本必须与 `apps/xtshell-desktop/Cargo.toml` 中的 `version` 一致。

```bash
git tag -a v2.0.5 -m 'Release v2.0.5'
git push origin v2.0.5
```

Windows 交叉构建、脚本打包和发布产物命名的细节见 [2.0 应用开发文档](apps/xtshell-desktop/README.md)。

## 仓库结构

```text
apps/xtshell-desktop/     2.0 原生桌面应用（egui / eframe + CPU 软件渲染回退）
crates/xtshell-core/      无 UI 依赖的核心库：会话、协议、档案、SFTP、ZMODEM
crates/xtshell-terminal/  基于 alacritty_terminal 的 egui 终端控件
src/                     1.x Tauri + Vue 旧版源码（保留）
src-tauri/                1.x Tauri 后端源码（保留）
.github/workflows/        2.0 多平台发布工作流
docs/                     设计文档与截图
```

2.0 应用源码位于 `apps/xtshell-desktop/src/app/`，按功能拆分为菜单、侧栏、终端、对话框、SFTP、设置、主题等模块；详细架构与已实现功能清单见 [应用开发文档](apps/xtshell-desktop/README.md)。

## 最近更新（2.0.5）

- 修复 macOS 等平台上左侧栏边界无法向右拉伸的问题：改用独立的顶层拖拽条，避免终端区域抢占边界输入；同时支持向左收窄和宽度范围限制。
- 修复连接 RDP 桌面后，在远端编辑文字时方向键失灵/焦点跑到 RDP 桌面外的问题：RDP 聚焦时锁定方向键、Tab 和 Escape，不再被界面焦点导航吞掉。
- 新增 glibc 2.31 兼容包并统一使用 openKylin 命名：`xtshell_2.0.5-openKylin_amd64.deb`、`xtshell_2.0.5-openKylin_arm64.deb`（另有同名 openKylin RPM），由 Ubuntu 20.04 容器编译，适用于麒麟 V10 / openKylin 等 glibc 2.31 系统。
- 版本号升级为 2.0.5；标准 Linux 包仍要求 glibc ≥ 2.35。

更多变更与历史版本见 [Releases](https://github.com/rayner-luo/xtshell/releases)。

## 许可证

本项目采用 [MIT 许可证](LICENSE)。`crates/xtshell-terminal` 基于 MIT 许可的 [egui_term](https://github.com/kemokempo/egui_term) 修改，原版权与许可声明予以保留。
