<p align="center">
  <img src="src-tauri/icons/128x128@2x.png" alt="xtshell" width="112">
</p>

<h1 align="center">xtshell</h1>

<p align="center">
  <b>面向 SSH、Telnet、串口、本地 Shell 与 RDP 的原生桌面终端和远程桌面管理工具。</b><br>
  Rust + egui/eframe 原生构建，不依赖 WebView 或 Electron。内置 SFTP、ZMODEM、端口转发、SOCKS5、X11 转发、网络诊断、本地 MCP 服务与 CPU 软件渲染。
</p>

<p align="center">
  <a href="https://github.com/rayner-luo/xtshell/releases/latest"><img src="https://img.shields.io/github/v/release/rayner-luo/xtshell?style=flat-square&color=0B7285&label=release" alt="最新版本"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-0B7285?style=flat-square" alt="MIT 许可证"></a>
  <img src="https://img.shields.io/badge/Rust-stable-orange?style=flat-square&logo=rust&logoColor=white" alt="Rust stable">
  <img src="https://img.shields.io/badge/Windows%20%7C%20macOS%20%7C%20Linux-4D6BFE?style=flat-square" alt="Windows、macOS 与 Linux">
  <img src="https://img.shields.io/badge/Linux%20glibc-%E2%89%A5%202.31-0B7285?style=flat-square" alt="Linux 包要求 glibc 2.31 或更高版本">
</p>

<p align="center">
  <a href="https://github.com/rayner-luo/xtshell/releases/latest">下载最新版</a> ·
  <a href="#安装与快速上手">快速开始</a> ·
  <a href="#支持的平台与协议">平台与协议</a> ·
  <a href="#核心能力">核心功能</a> ·
  <a href="#常见问题">常见问题</a> ·
  <a href="#深入文档">文档</a> ·
  <a href="README.md">English</a>
</p>

`xtshell` 是一个 MIT 协议开源、使用 Rust 编写的原生桌面应用。它把 SSH、Telnet、串口控制台、本地 Shell 和基于 IronRDP 的图形 RDP 会话集中到同一个工作区；终端控件基于 `alacritty_terminal`，界面由 `egui`/`eframe` 原生渲染——不需要 WebView、Electron 或额外浏览器运行时。

无 UI 依赖的 `xtshell-core` 负责连接协议、会话、档案、SFTP 与 ZMODEM；`xtshell-terminal` 提供终端控件；`xtshell-rdp` 提供内嵌 RDP 后端。档案、加密凭据、`known_hosts` 与设置全部保存在本机。xtshell 2.x 直接复用 1.x 的 `com.rayner.xtshell` 数据目录，升级后原有会话和主机记录仍可使用。

当前版本为 **2.1.0**。GitHub Actions 构建 Windows 与 macOS 包；Linux `.deb`/`.rpm` 包在本地 Docker（Ubuntu 20.04，glibc 2.31 基线）中构建，使用统一的标准文件名，并上传到同一个 Release。

<p align="center">
  <img src="docs/screenshots/main.png" alt="xtshell 主界面：左侧为会话目录树，右侧为终端工作区" width="920">
</p>

<p align="center">
  <sub>主界面：会话、SFTP 与收起按钮集中在左侧竖栏；图中布局在 2.1.0 中继续沿用。</sub>
</p>

## 安装与快速上手

从 [Releases](https://github.com/rayner-luo/xtshell/releases/latest) 下载对应平台的包。[支持的平台与协议](#支持的平台与协议) 列出了所有发布文件及依赖要求。

### 安装

- **Windows 10/11 x64：** 下载并直接运行 `xtshell-2.1.0-win64-upx.exe`。这是单个 UPX 压缩的便携 exe，无需安装器或额外运行时。
- **macOS 12+：** 打开 DMG，将应用拖入**应用程序**。构建仅做 ad-hoc 签名、未公证；首次运行被 Gatekeeper 拦截时，在 Finder 中右键应用并选择**打开**。
- **Linux x64 / arm64：** 按架构安装 `.deb` 或 `.rpm` 包。Linux 包要求 **glibc ≥ 2.31**，并需要可用的 X11 或 Wayland 桌面会话。

```sh
# Debian / Ubuntu（arm64 使用 xtshell_2.1.0_arm64.deb）
sudo apt install ./xtshell_2.1.0_amd64.deb

# RHEL / Fedora（arm64 使用 xtshell-2.1.0-1.aarch64.rpm）
sudo dnf install ./xtshell-2.1.0-1.x86_64.rpm
```

### 完成第一次连接

1. 启动 xtshell，按 `Ctrl+N`（或点击**新建会话**）。
2. 选择协议并填写连接信息，可按需调整终端或转发标签页。想快速体验本机终端时选择 **Local Shell**，Shell 路径留空即使用系统默认值（Windows `cmd.exe` / Unix `$SHELL`）。
3. 连接。首次 SSH 连接会要求确认主机密钥；首次 RDP 连接会要求确认服务器证书指纹。
4. 在左侧目录树管理保存的档案。右键可新建连接或目录、编辑、重命名、删除、连接；工具栏和菜单栏也提供常用操作。

> **无 GPU 或仅有基本显示器：** Windows 默认使用 DirectX 12 渲染；如果 GPU 初始化失败，程序会在新进程中自动切换到 CPU 软件渲染。可以显式使用 `--software`、`--renderer=software` 或 `XTSHELL_RENDERER=software` 强制该模式；`WGPU_BACKEND=gl` 仍可强制 GPU OpenGL 路径。CPU 模式不依赖 DirectX 12、Vulkan 或 OpenGL，适合 Windows Server 2016 / RDP 基本显示器上的纯终端场景；内嵌 RDP 大画面的帧率会受 CPU 性能限制。运行日志位于数据目录下的 `xtshell.log`。

## 支持的平台与协议

### 平台发布包

| 平台 | 架构 | 发布文件 | 说明 |
| --- | --- | --- | --- |
| Windows 10/11 | x64 | `xtshell-<version>-win64-upx.exe` | 单个便携 exe，UPX `--best --lzma` 压缩 |
| macOS 12+ | Apple Silicon（arm64） | `xtshell_<version>_aarch64.dmg` | DMG，ad-hoc 签名，未公证 |
| macOS 12+ | Intel（x64） | `xtshell_<version>_x64.dmg` | DMG，ad-hoc 签名，未公证 |
| Debian / Ubuntu | amd64 | `xtshell_<version>_amd64.deb` | Ubuntu 20.04 Docker 构建，glibc ≥ 2.31 |
| Debian / Ubuntu | arm64 | `xtshell_<version>_arm64.deb` | Ubuntu 20.04 Docker 构建，glibc ≥ 2.31 |
| RHEL / Fedora | x86_64 | `xtshell-<version>-1.x86_64.rpm` | Ubuntu 20.04 Docker 构建，glibc ≥ 2.31 |
| RHEL / Fedora | aarch64 | `xtshell-<version>-1.aarch64.rpm` | Ubuntu 20.04 Docker 构建，glibc ≥ 2.31 |

所有 Linux 包统一要求 **glibc ≥ 2.31**（适用于 Ubuntu 20.04+、Debian 11+、麒麟 V10、openKylin、RHEL/Fedora 9+ 等兼容发行版），并使用标准文件名——不再有单独的 openKylin 版本。Linux 包在本地 Ubuntu 20.04 Docker 中构建后上传到每个 Release；GitHub Actions 只构建 Windows 与 macOS。Release 页面会显示 GitHub 为所有资产计算的 SHA-256，工作流同时为 CI 构建的 Windows/macOS 文件附加 `SHA256SUMS.txt`。

### 协议支持

| 协议 | 能力 |
| --- | --- |
| **SSH** | 支持密码、私钥及私钥口令认证；使用 `known_hosts` 校验主机密钥，首次连接弹窗确认，密钥变更时给出警告；会话内支持本地端口转发、SOCKS5 动态代理、X11 转发、SFTP 与 ZMODEM。 |
| **RDP** | 基于 IronRDP 的内嵌图形会话：支持密码/NLA 认证、首次连接确认证书指纹、键盘/鼠标/滚轮输入、剪贴板重定向（Windows/macOS 支持文件传输，Linux 支持文本与图片）、磁盘目录重定向和默认打印机重定向。默认分辨率 1280×800，可按档案配置。暂不支持音频和摄像头重定向。RDP 桌面获得焦点时，方向键、Tab 与 Escape 会留在远端会话中。 |
| **Telnet** | IAC 协商可跨任意数据块处理，避免控制命令泄漏到终端输出。 |
| **Serial** | 可配置串口、波特率、数据位、停止位和校验位。 |
| **Local Shell** | 在本机伪终端中运行 Shell，可分别配置可执行文件路径与启动参数。 |

Windows 上 RDP 档案的重定向支持多个共享目录并启用 Easy Print；macOS 与 Linux 当前只共享第一个配置的目录。

## 核心能力

### 原生终端与远程桌面工作区

每个连接都是同一个原生窗口中的标签页。

- **会话控制。** 支持切换、关闭、断开、重连、重命名和克隆标签页。标签显示连接状态；标签过多时可用 ‹ / › 左右滚动，并自动把当前活动标签滚入可见区域。
- **档案树。** 使用文件夹管理 SSH、Telnet、串口、本地 Shell 和 RDP 档案，支持新建、编辑、删除、拖拽整理、目录内联重命名和右键连接。档案编辑器将设置分为**常规**、**终端**和**转发**三个标签页。
- **本地凭据。** 密码与私钥口令使用 AES-256-GCM 加密后保存到 `sessions.yaml`。记住凭据默认关闭；编辑档案时密码留空会保留此前保存的凭据。
- **SSH 信任校验。** 主机密钥通过 `known_hosts` 校验，首次连接需要人工确认，已知密钥发生变化时会给出风险警告。
- **图形 RDP。** RDP 档案可配置分辨率、剪贴板/目录/打印机重定向和认证方式，首次连接会要求确认服务器证书指纹。目前尚不支持远端音频和摄像头重定向。

### 文件、转发与网络诊断

- **侧栏 SFTP。** SSH 会话可切换到 SFTP 标签页，浏览目录、上传与下载文件、新建目录、重命名以及递归删除。右键菜单提供文件和目录操作，路径栏支持直接跳转。
- **ZMODEM 传输。** 远端 `sz`（本端接收）和 `rz`（本端发送）直接调用原生文件、目录选择框；同名冲突可覆盖、跳过或自动改名；终端输出中的协议标记和多余换行会被清理。
- **SSH 本地端口转发。** 在档案的转发标签页添加规则后，连接时会在本地地址/端口监听，并经当前 SSH 会话转发到远端目标。状态栏和状态窗口显示监听情况、远端目标与失败原因；会话关闭时转发自动停止。
- **SOCKS5 动态代理。** 等价于 `ssh -D`，仅监听 `127.0.0.1`，无需认证，仅支持 CONNECT，并随会话启动和停止。
- **X11 转发（2.1.0）。** SSH 转发标签页可请求 `x11-req`，并把服务器发来的 `x11` 通道桥接到本地 X Server。xtshell 会从 `XAUTHORITY` / `~/.Xauthority` 读取当前显示的 MIT-MAGIC-COOKIE-1；找不到 cookie 时使用随机 cookie（本地 X Server 需允许该连接）。支持 Unix socket、macOS XQuartz socket 路径和 TCP；未设置 `DISPLAY` 时尝试通过 `127.0.0.1:6000` 连接显示 `:0`。
- **端口诊断。** **工具 → 诊断** 可对目标主机或 IP 探测单个端口、多个端口或端口范围（例如 `22,80,443,8000-8010`），显示开放、关闭、超时和错误状态及耗时；支持并发探测、停止与清空结果。

### 终端体验与界面

- **字体、配色与编码。** 默认设置与会话级覆盖均可配置字体、字号、终端配色和编码。支持 UTF-8、GBK、GB18030、Big5、Latin-1 等编码；标签页内的临时调整可保存回档案。
- **可选终端滚动条。** **设置 → 默认 → 终端滚动条 → 显示滚动条** 可开启终端右侧的可拖动滚动条，用于浏览回滚历史。默认关闭，选择结果保存在 `settings.json`。
- **剪贴板与日志。** 鼠标选择文本后自动复制，终端内右键直接粘贴；会话日志在写入文本时自动剥离 ANSI 控制序列。
- **界面语言与主题。** 在**设置 → 语言**中切换简体中文、繁體中文和 English；支持深色/浅色主题与多种终端配色方案。
- **RDP 键盘焦点。** RDP 桌面获得焦点时，方向键、Tab 和 Escape 交给远端会话处理，不会把焦点移回外层界面。

### 本地 MCP 自动化

xtshell 内置本地 MCP Streamable HTTP 服务，使用无状态 JSON 响应。支持 MCP 的客户端可以直接连接，创建、操作和读取 xtshell 会话。

- **默认端点：** `http://127.0.0.1:9567/mcp`，仅监听本机回环地址。
- **端口顺延：** 默认端口被占用时自动逐个尝试后续端口。可用 `XTSHELL_MCP_PORT` 指定起始端口；**工具 → MCP** 会显示实际地址，并支持复制 URL 或客户端配置。
- **7 个工具：** `create_session`、`close_session`、`list_sessions`、`list_profiles`、`connect_profile`、`send_input`、`get_output`。
- **本地边界：** 服务不会监听外部接口，请不要把该端口转发到不受信任的网络。

### 原生渲染与软件渲染回退

桌面界面默认通过 `egui`/`eframe` 与 `wgpu` 渲染，终端控件基于 `alacritty_terminal`。GPU 初始化失败时，xtshell 会启动新进程并改用 CPU 渲染（winit + egui-winit + 自研 CPU 光栅器 + softbuffer）。CPU 模式不依赖 DirectX 12、Vulkan 或 OpenGL，支持菜单、对话框、终端输出与 RDP 帧更新；大画面 RDP 的帧率会受 CPU 性能限制。可使用 `--software` 或 `--renderer=software` 强制启用。

## 工作原理与安全边界

```text
xtshell 桌面应用（egui / eframe）
├── 终端标签：SSH · Telnet · Serial · Local Shell
├── 图形标签：RDP（IronRDP）
├── 工作区工具：档案 · SFTP · ZMODEM · 转发 · 诊断 · MCP
└── 本地数据：com.rayner.xtshell（sessions.yaml、secret.key、known_hosts、settings.json）
```

### 本地优先的数据

xtshell 复用 1.x 的数据目录，档案、密钥和主机记录可直接沿用：

| 平台 | 默认数据目录 |
| --- | --- |
| Windows | `%APPDATA%\com.rayner.xtshell` |
| macOS | `~/Library/Application Support/com.rayner.xtshell` |
| Linux | `$XDG_DATA_HOME/com.rayner.xtshell`（默认 `~/.local/share/com.rayner.xtshell`） |

- `sessions.yaml` 保存会话档案与文件夹，`secret.key` 是本地加密密钥，`known_hosts` 保存受信任的 SSH 主机密钥，`settings.json` 保存 2.x 的界面与终端默认设置。
- 可设置 `XTSHELL_DATA_DIR=/path/to/data` 使用隔离的或临时的数据目录。
- **请像保护密码一样保护整个数据目录**，尤其是 `secret.key`。密码与私钥口令使用 AES-256-GCM 加密，解密依赖本机密钥。

### 信任与网络边界

- **SSH：** 通过 `known_hosts` 校验主机密钥，首次连接需要明确确认，密钥变更会给出警告。
- **RDP：** 密码/NLA 认证，并在首次连接时确认服务器证书指纹。
- **X11 转发：** 使用本机 X Server；有当前显示的 cookie 时使用它，没有时回退为随机 cookie，只有允许该连接的 X Server 才能建立转发。
- **MCP：** 仅在本机 `127.0.0.1` 上提供 HTTP 服务，不要暴露到外部网络。
- **转发与代理：** 本地端口转发和 SOCKS5 都绑定到当前 SSH 会话，会话断开即停止；SOCKS5 只监听 `127.0.0.1`。
- **从 1.x 升级：** 2.x 直接读取已有的 `sessions.yaml`、`secret.key` 和 `known_hosts`，不需要转换；新的界面/终端设置单独保存在 `settings.json`。旧版 Tauri 应用仍可通过 [v1.3.3 Release](https://github.com/rayner-luo/xtshell/releases/tag/v1.3.3) 获取。

## 2.1.0 更新亮点

- **终端滚动条开关。** **设置 → 默认 → 终端滚动条 → 显示滚动条** 可开启可拖动的终端回滚滚动条；默认关闭，并保存在 `settings.json`。
- **SSH X11 转发。** SSH 档案的转发标签页现在可请求 `x11-req`，并把服务器的 `x11` 通道桥接到本地 X Server。
- **设置菜单细节统一。** 设置下拉菜单宽度与其他主菜单一致；**默认**项沿用与**主题**、**语言**相同的图标尺寸与对齐。
- **macOS 侧栏拉伸修复。** 侧栏边界重新支持向右拖动，同时保留向左收窄和宽度范围限制。
- **RDP 焦点修复。** RDP 桌面聚焦时，方向键、Tab 与 Escape 留在远端会话内。
- **Linux 打包流程统一。** Linux 包改由本地 Docker（Ubuntu 20.04）构建，使用标准文件名和 glibc ≥ 2.31 基线，不再单独发布 openKylin 版本；GitHub Actions 仅构建 Windows 与 macOS。

## 常见问题

### 需要安装 Electron、WebView 或额外运行时吗？

不需要。界面使用 Rust 的 `egui`/`eframe` 原生渲染。Windows 下载的是单个便携 exe，macOS 以 DMG 分发，Linux 包直接安装原生二进制文件。终端仿真基于 `alacritty_terminal`，RDP 基于 IronRDP。

### 可以在只有基本显示适配器的 Windows Server 2016 或云 RDP 主机上运行吗？

可以。Windows 默认使用 DirectX 12；GPU 初始化失败时会在新进程中自动回退到 CPU 软件渲染。也可以用 `--software`、`--renderer=software` 或 `XTSHELL_RENDERER=software` 强制开启 CPU 模式；`WGPU_BACKEND=gl` 仍可强制 GPU OpenGL 路径。CPU 模式适合基本显示器上的终端工作，内嵌 RDP 的大画面因由 CPU 渲染会较慢。

### 支持哪些 Linux 发行版？为什么不再有单独的 openKylin 包？

所有 Linux 包统一面向 **glibc ≥ 2.31**，并在 Ubuntu 20.04 Docker 环境中构建，因此同一套标准包可覆盖 Ubuntu 20.04+、Debian 11+、麒麟 V10、openKylin、RHEL/Fedora 9+ 等兼容发行版。文件名为 `xtshell_<version>_amd64.deb`、`xtshell_<version>_arm64.deb`、`xtshell-<version>-1.x86_64.rpm` 和 `xtshell-<version>-1.aarch64.rpm`。GitHub Actions 有意只构建 Windows 与 macOS；Linux 包在本地使用 Docker 构建后上传到 Release。

### 1.x 的会话、密钥和 known_hosts 还能继续使用吗？

可以。xtshell 2.x 与 1.x 使用相同的 `com.rayner.xtshell` 数据目录，会直接加载已有的 `sessions.yaml`、`secret.key` 和 `known_hosts`。2.x 的新设置单独存放在 `settings.json`。1.x 的 Tauri 版本仍可在 [v1.3.3](https://github.com/rayner-luo/xtshell/releases/tag/v1.3.3) 下载。

### RDP 支持音频或摄像头重定向吗？

暂不支持。当前 RDP 支持剪贴板重定向（Linux 为文本和图片，Windows/macOS 还支持文件传输）、磁盘目录重定向、默认打印机重定向，以及键盘、鼠标和滚轮输入；音频与摄像头重定向尚未实现。

### SSH X11 转发需要本机准备什么？

本机需要运行 X Server。`DISPLAY` 用于选择目标显示；未设置时，xtshell 会尝试通过 `127.0.0.1:6000` 连接显示 `:0`。xtshell 会从 `XAUTHORITY` 或 `~/.Xauthority` 读取当前显示的 MIT-MAGIC-COOKIE-1；找不到匹配 cookie 时生成随机 cookie，此时需要本地 X Server 允许该连接。支持 Unix socket、macOS XQuartz socket 路径和 TCP。

### 凭据如何保存？MCP 服务会暴露到网络吗？

密码与私钥口令使用 AES-256-GCM 加密，并借助本机的 `secret.key` 保存，请保护整个数据目录。MCP 服务只监听 `127.0.0.1:9567`（或从 `XTSHELL_MCP_PORT` 开始的下一个空闲端口），默认不监听外部接口。不要将它端口转发到不受信任的网络。

### xtshell 免费且开源吗？

是的。xtshell 以 [MIT 许可证](LICENSE) 开源。源码、Issue、Release 和文档都位于 [rayner-luo/xtshell](https://github.com/rayner-luo/xtshell)。

## 深入文档

| 文档 | 内容范围 |
| --- | --- |
| [Releases](https://github.com/rayner-luo/xtshell/releases) | 所有版本的下载、校验值与更新说明 |
| [应用开发文档](apps/xtshell-desktop/README.md) | 2.x 架构、自动化/调试环境变量、构建与发布细节、模块布局（中文） |
| [核心库 README](crates/xtshell-core/README.md) | 无 UI 依赖的核心模块、宿主集成与测试（英文） |
| [终端控件 README](crates/xtshell-terminal/README.md) | `egui_term` 分支说明、相对上游的改动与许可信息（英文） |
| [Release 工作流](.github/workflows/release.yml) | GitHub Actions 的 Windows/macOS 构建与 Release 发布流程 |
| [1.x 历史版本](https://github.com/rayner-luo/xtshell/releases/tag/v1.3.3) | 早期的 Tauri + Vue/WebView2 版本下载 |

### 仓库结构

```text
apps/xtshell-desktop/     2.x 原生桌面应用（egui / eframe、winit、softbuffer）
crates/xtshell-core/      无 UI 依赖的核心：会话、协议、档案、SFTP、ZMODEM
crates/xtshell-terminal/  基于 alacritty_terminal 的 egui 终端控件（egui_term 分支）
crates/xtshell-rdp/       基于 IronRDP 的内嵌 RDP 后端
src/, src-tauri/          保留的 1.x Tauri + Vue 旧版源码
docs/                     README 截图
.github/workflows/        发布工作流
```

## 开发、致谢与协议

### 从源码构建

需要 Rust stable（建议 1.89+）、Git 和可用的本地桌面环境。

- **Windows：** Visual Studio Build Tools（C++/MSVC）与 `x86_64-pc-windows-msvc` Rust 目标。
- **macOS：** Xcode Command Line Tools。
- **Linux（Ubuntu 22.04/24.04）：**

```sh
sudo apt-get update
sudo apt-get install -y build-essential cmake pkg-config \
  libssl-dev libudev-dev libwayland-dev libxkbcommon-dev \
  libx11-dev libxcb1-dev libxcb-render0-dev libxcb-shm0-dev \
  libxcursor-dev libxrandr-dev libxi-dev libgl1-mesa-dev libfontconfig1-dev
```

```sh
# 构建、测试并运行桌面应用
cd apps/xtshell-desktop
cargo build --release --locked --bin xtshell2
cargo test --locked --bin xtshell2
cargo run --release --locked --bin xtshell2   # CPU 渲染请加 "-- --software"

# 核心库测试
cd ../../crates/xtshell-core
cargo test

# 终端控件测试
cd ../xtshell-terminal
cargo test
```

Windows 交叉编译、脚本打包与自动化钩子见 [应用开发文档](apps/xtshell-desktop/README.md)。

### 使用 Docker 构建 Linux 包

Linux 包不由 GitHub Actions 构建，而是在本地 Ubuntu 20.04 容器中以 **glibc 2.31** 为基线编译：

```sh
cd apps/xtshell-desktop
bash scripts/build-linux-docker.sh
```

在 x86_64 Linux/WSL 主机上会同时构建 amd64 与 arm64 包；在 arm64 主机上构建原生 arm64 包。产物输出到 `apps/xtshell-desktop/dist/`，文件名与上面的平台表一致。`package-linux-native.sh` 默认使用 `GLIBC_MIN=2.31`，在 Debian 控制文件中写入 `libc6 (>= 2.31)`，在 RPM 依赖中写入 `glibc >= 2.31`。

### 发布流程

升级 `apps/xtshell-desktop/Cargo.toml`（以及 `Cargo.lock`）中的版本号并提交，然后推送 `v2.*` 标签（例如 `v2.1.0`）。[Release 工作流](.github/workflows/release.yml) 会构建 Windows x64 与 macOS x64/arm64，创建或更新 GitHub Release，并附加构建产物与 `SHA256SUMS.txt`。Linux `.deb`/`.rpm` 包在本地用 Docker 构建后上传到同一个 Release；工作流再次运行时不会删除手动上传的 Linux 资产。

### 致谢

xtshell 构建在 Rust 开源生态之上。感谢 [egui / eframe](https://github.com/emilk/egui)、[alacritty_terminal](https://github.com/alacritty/alacritty)、[egui_term](https://github.com/kemokempo/egui_term)、[IronRDP](https://github.com/Devolutions/IronRDP)、[russh](https://github.com/Eugeny/russh)、[russh-sftp](https://github.com/Eugeny/russh-sftp)、[rmcp](https://github.com/modelcontextprotocol/rust-sdk) 以及所有让这个项目成为可能的开源项目。`crates/xtshell-terminal` 是 `egui_term` 的分支，已保留原版权与 MIT 许可声明。

### 许可证

xtshell 以 [MIT 许可证](LICENSE) 开源。© 2026 rayner-luo。
