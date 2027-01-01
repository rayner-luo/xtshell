# xtshell 2.0（egui 原生桌面版）

xtshell 2.0 是替换 1.x Tauri/WebView 的原生桌面版本，使用 `eframe`/`egui` 实现界面，
业务能力复用无 UI 依赖的 `crates/xtshell-core`，终端控件为 `crates/xtshell-terminal`
（egui 0.38 / alacritty_terminal 0.26）。
POC 阶段已验证的功能已整体提升为本目录的 2.0 应用，后续功能开发直接在 2.0 上进行。

## Run

```bash
cd apps/xtshell-desktop
cargo run --bin xtshell2

# 强制 CPU 软件渲染（无 GPU / Windows Server 2016 基本显示器 RDP 环境）
cargo run --bin xtshell2 -- --software
```

默认使用 `eframe + wgpu` 的 GPU 渲染路径。若 GPU 渲染器初始化失败（例如只有基本显示器的
Windows Server 2016 云主机 / RDP 会话），`main()` 会通过新的子进程自动回退到 CPU 软件渲染
（winit + egui-winit + 自研 egui mesh CPU 光栅器 + softbuffer）；winit 每个进程只允许创建一个
EventLoop，所以回退必须是进程级重启，不能在同一进程里再次创建 eframe/winit 事件循环。

软件渲染不依赖 DirectX 12、Vulkan 或 OpenGL，支持纯色/纹理矩形快路径、裁剪、alpha 混合、
字体图集与图标纹理、RDP 帧纹理更新、按需重绘；适用于终端、菜单、设置弹窗等界面。
内嵌 RDP 等大画面场景在纯 CPU 下帧率受主机 CPU 性能限制。

### Linux glibc 2.31 兼容构建（麒麟 V10 / Ubuntu 20.04）

官方发布包在 Ubuntu 22.04 上构建，要求 glibc ≥ 2.35。需要兼容 glibc 2.31 的系统时，
在目标架构的 Linux/WSL 主机上安装 Docker 和 Rust stable 后执行：

```bash
cd apps/xtshell-desktop
bash scripts/build-linux-ubuntu2004.sh
```

脚本会构建 `scripts/ubuntu20.04.Dockerfile` 并在 Ubuntu 20.04 容器内重新编译
`xtshell2`，使用 `GLIBC_MIN=2.31` 打包，产物输出到 `dist/`。`package-linux-native.sh`
默认从构建环境探测 glibc 版本，也可用 `GLIBC_MIN` 环境变量显式指定最低版本。

如果当前 WSL/主机是 x86_64、但目标麒麟 V10 是 ARM64（鲲鹏），可直接交叉编译：

```bash
cd apps/xtshell-desktop
bash scripts/build-linux-ubuntu2004-arm64.sh
```

脚本会自动安装 Rust `aarch64-unknown-linux-gnu` target，并在 Ubuntu 20.04 容器中通过
`gcc-aarch64-linux-gnu` 与 Ubuntu 20.04 的 `libc6-dev-arm64-cross`（glibc 2.31 sysroot）编译，
产物默认带有 `openKylin` 标识，例如 `dist/xtshell_2.0.5-openKylin_arm64.deb`
（`Architecture: arm64`，依赖 `libc6 (>= 2.31)`）和
`dist/xtshell-2.0.5-openKylin-1.aarch64.rpm`；x86_64 脚本对应输出
`dist/xtshell_2.0.5-openKylin_amd64.deb` 和
`dist/xtshell-2.0.5-openKylin-1.x86_64.rpm`。

要求桌面会话（X11/Wayland/Windows）。Linux 使用系统 CJK 字体
`/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf`，Windows 使用
`C:\Windows\Fonts\simhei.ttf`；可用 `XTSHELL_CJK_FONT=/path/to/font.ttf` 覆盖。

2.0 默认使用与 1.0 相同的平台数据目录 `com.rayner.xtshell`（例如
`~/.local/share/com.rayner.xtshell` 或 `%APPDATA%\com.rayner.xtshell`），可直接复用
1.0 的 `sessions.yaml`、`secret.key`、`known_hosts`。可用 `XTSHELL_DATA_DIR=/path` 覆盖。
`settings.json` 持久化主题与默认终端设置（字体、字号、编码、配色、本地 Shell/参数、终端滚动条显示开关）。

自动化/调试环境变量：

- `XTSHELL_TITLE=...` 覆盖窗口标题。
- `XTSHELL_DATA_DIR=...` 覆盖数据目录。
- `XTSHELL_SSH_HOST/PORT/USER/PASSWORD` 启动时预连接一个 SSH 标签。
- `XTSHELL_AUTO_ACCEPT_HOSTKEY=1` 自动接受主机密钥；否则显示确认弹窗。
- `XTSHELL_PROFILE_ID=<id>` 启动时直接连接 `sessions.yaml` 中保存的档案。
- `XTSHELL_OPEN_DIALOG=font|encoding|appearance|defaults|about|mcp|log|network|new` 启动时打开对应对话框。
- `XTSHELL_PROFILE_FORM=1` / `XTSHELL_NEW_SESSION_FORM=1` 启动时打开档案表单。
- `XTSHELL_MCP_PORT=<port>` 覆盖 MCP 监听端口（默认 9567）。
- `XTSHELL_RENDERER=software` 或启动参数 `--software` / `--renderer=software` 强制使用 CPU 软件渲染。

## Current status

当前已在 2.0 上验证/实现:

- 设置 → 默认：新增「终端滚动条」开关，开启后终端右侧显示可拖动滚动条并浏览回滚历史，关闭隐藏；「默认」菜单项沿用主题/语言菜单相同的图标尺寸与对齐。
- SSH 新建/编辑会话的「转发」标签页新增 X11 转发：启用后在会话通道发送 `x11-req`，收到服务器 `x11` 通道时桥接到本地 X Server。使用 `XAUTHORITY` / `~/.Xauthority` 中当前显示的 MIT-MAGIC-COOKIE-1，找不到 cookie 时使用随机 cookie（要求本地 X Server 允许该连接）；支持 Unix socket、XQuartz 路径和 TCP（Windows 常用）。
- CPU 软件渲染回退：winit + egui-winit + CPU 光栅器 + softbuffer，支持
  `--software` / `XTSHELL_RENDERER=software` 直接启动；GPU 初始化失败时自动以新进程回退。
  已在 Xvfb 下验证窗口启动、鼠标/键盘输入、诊断弹窗探测结果绘制；代码同时通过 Linux/Windows
  CPU 目标编译检查。
- SFTP 文件浏览窗口空白区域支持右键菜单：列表条目下方未使用区域分配整宽透明交互区，右键弹出与目录相同的「上传文件… / 新建目录」菜单；空目录时点击「空目录」文字或下方空白处均可弹出；点击/右键空白会清除当前行选中。
- 右侧会话标签栏左右两端新增 ‹ / › 箭头按钮：标签总宽度超过可见区域时可左右滚动 220px 查看隐藏标签；右侧箭头相对面板右缘内缩 6px；无内容可滚时按钮禁用；新建/切换/关闭标签时自动把当前活动标签滚入可见区域（滚动条隐藏，鼠标滚轮由 ScrollArea 支持）。
- 左侧 SFTP 标签点击逻辑：只有当前选中会话为 SSH 时才可点击；点击后切换到 SFTP 面板并按当前会话建立/复用 SFTP 连接（若已有 SFTP 面板属于其他会话则按当前会话重新连接）。
- 右侧会话标签名称右键菜单：重命名（弹窗编辑标签名，校验空值）、克隆会话（复制当前会话的 SessionManager 配置新建连接，并复制标签的编码/字体/配色/profile 关联）、关闭会话；菜单图标/宽度沿用统一 context_menu_row。
- 终端标签选中背景改为包裹整个标签组（状态勾/叉/圆点 + 标题 + 关闭按钮），不再是只高亮标题的单独标签；状态图标与标题均可点击切换标签，关闭按钮仍独立响应。
- 新建/编辑会话私钥认证：私钥路径输入框右侧新增「…」按钮，按钮高度与输入框一致（按实际输入框响应高度设置），点击后打开系统文件选择框选取私钥文件并回填路径（按钮 tooltip/选择框标题已三语翻译）。
- 转发规则输入框加宽：本地地址、远端地址输入框由 100px 加宽至 160px，本地/远端端口 60px，IPv4 地址可完整显示。
- MCP 端口自动容错：启动时从默认 9567（或 XTSHELL_MCP_PORT 指定起始端口）开始绑定；遇到 AddrInUse 时逐次 +1 重试，直到成功，实际监听端口通过共享原子值显示在 MCP 服务对话框中。
- 菜单文案精简：设置菜单下的「默认设置」改为「默认」（对话框标题仍为默认设置）；会话菜单下的「转发状态」改为「状态」；三种语言翻译表已同步。
- SFTP 文件列表改用整行选择：单击/双击文件或文件夹（或右键）会在整行宽度绘制选中底色，而非只高亮名称；切换目录、目录加载错误或选中项消失时清空选择，右键菜单挂在整个行上（下载/重命名/删除 + 上传文件/新建目录），.. 行也为整行悬停且保持双击返回上级。
- 终端标签关闭按钮按 1.0 tab-close 样式实现：16x16 透明热区、10px 弱化 ✕、点击悬停时文字变亮并显示 3px 圆角浅灰底，不再使用默认 small_button。
- 多语言界面：设置 → 语言 支持简体中文（zh-CN，默认）、繁體中文（zh-TW）和 English（en），选择后立即生效并写入
  settings.json 的 language 字段；主菜单/工具栏提示、侧栏、终端标签栏、各类对话框、档案表单、SFTP 右键菜单和提示、
  ZMODEM 提示与应用状态消息均通过 i18n.rs 内嵌翻译表本地化（繁体由 OpenCC 转换生成）；新增语言图标资源 language.png。
- 下拉菜单图标：文件/编辑/会话/设置/工具/帮助菜单及主题子菜单全部使用 1.0 SVG 线性图标纹理（新增加
  exit/about/palette/theme/forward 透明 PNG 资源），按 1.0 的浅/深色 icon-accent、accent、accent-blue、danger 着色。
- 右键菜单与工具栏：左侧会话树右键菜单去掉快捷键占位列（固定 148px，仅图标+文字），SFTP 目录/文件右键菜单
  使用同一套固定宽度与图标样式；SFTP 的「..」目录恢复为双击返回上级（避免单击误触）。
- 工具栏图标改为与 1.0 一致的线性 SVG 图标（由 icons.ts 渲染为透明 PNG 资源，按 1.0 浅/深主题配色着色），
  按钮 30x30、间距 6px、工具栏高 40px，SFTP 连接面板时高亮。
- 终端黑色区域增加 5px 内边距（与 1.0 terminal-tab padding 一致），文字光标不再顶住边框；
  resize、文本选择与鼠标位置换算均扣除内边距。
- SFTP 面板：加载成功后不再显示「就绪」状态文字；文件列表 ScrollArea 去掉 300px 高度上限并撑满剩余高度；
  「..」目录条目单击即返回上级目录（原为双击）。
- 终端键盘焦点：TerminalView 获得焦点时设置 EventFilter（tab / 方向键 / escape 全部锁定），Tab/Shift+Tab
  作为 `\t` 发送给 shell 实现补全，不再把焦点切换到菜单或其他控件。
- ZMODEM 直接原生选择：远端 `sz`（本端接收）检测到后立即弹出目录选择框并开始接收；远端 `rz`（本端发送）
  立即弹出多文件选择框并开始发送；取消原生选择框会取消本次传输。方向未知的兜底弹窗按钮也直接打开对应原生
  选择框，不再出现路径文本框和「开始接收/开始发送」中间页；同名冲突裁决窗口保留。
- ZMODEM 终端显示清理与换行：检测针加入双星形式的二进制帧头并保留 rz\r 自动命令前缀，不再把首颗 *
  或 sz 的 rz\r 前缀漏到终端；取消传输或收发结束时向终端补发 CRLF，shell 提示符另起一行。
- 终端默认剪贴板行为：鼠标拖选/双击/三击选中文字后自动复制到系统剪贴板；终端内鼠标右键直接读取系统
  剪贴板并粘贴到当前会话。
- 修复选择 ZMODEM 目录/文件后程序自动退出：start_receiver/start_sender 内部调用 tokio::spawn，之前直接在
  egui UI 线程调用缺少 Tokio 运行时上下文而 panic；现在调用前用 self.rt.enter() 进入运行时上下文。
- Windows 构建使用 GUI 子系统（main.rs 的 windows_subsystem = "windows"），启动不再附带命令行窗口；
  桌面 UPX 便携包 PE Subsystem 验证为 Windows GUI（2）。

- 左侧常驻竖向标签轨：标签轨在收起/展开两种状态下都显示，不随内容隐藏；自上而下依次为「«/»」收缩按钮、
  「会话」、「SFTP」；标签图标和文字均向左旋转 90°（egui TextShape angle = -π/2，居中锚点），文字在上、图标在下；
  点击会话/SFTP 会切换并展开面板，收起按钮切换「«/»」。标签轨宽 44px、内容 panel 默认宽 204px，
  收起再展开仍恢复此前内容宽度。
- SFTP / 终端头部：SFTP 面板去掉「SFTP」标题行和「关闭 SFTP」按钮，顶部改为全宽路径输入框（显示当前路径，
  回车跳转、失焦未回车还原）；右侧终端标签栏上边距由 8px 减为 2px、改用自绘底部分割线并把终端画布顶部
  间距从 10px 缩到 2px（Windows 像素测量：右侧分割线 y 136→119，终端黑区起点 y 147→121）。

- 弹窗/菜单第二轮对齐（Windows 自动化验证）：弹窗按钮统一 1.0 尺寸（标准 28px 高、12px 字、6/18 内边距；
  picker 28px/11px、small 24px、删除按钮 26x26），`dialog_footer` 用横向行包裹右对齐布局，修复 About/MCP
  分割线被撑高、线到按钮间距过大的问题；目录树右键菜单固定 196px 宽并预留图标列与快捷键列，右侧当前为空白
  快捷键占位；侧栏收起使用独立 panel id 并记录展开宽度（基础 256px → 收起 42px → 展开恢复 256px，
  含边框测量）。

- eframe 0.38 + `xtshell-terminal` (egui 0.38 / alacritty_terminal 0.26) builds and runs on Linux and native Windows.
- P2 core integration: the 2.0 uses `xtshell-core` `SessionManager` + `connector` + `CoreRuntime`,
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
- 会话级转发 / SOCKS5 状态展示：核心新增 `netstatus::NetworkStatusRegistry` 并在 `CoreRuntime` 中维护，
  SSH 连接前登记 Starting，监听成功/绑定失败/接受连接失败/会话关闭分别更新为 Listening/Failed/Stopped，
  通过新增的 `EventSink::network_status`（默认空实现，兼容旧宿主）推送到 UI。2.0 在底部状态栏显示
  「转发 N 个（M 监听）/ SOCKS5 地址 · 状态」，并在「会话 → 转发状态」打开详情对话框（状态、本地监听、
  远端目标、失败原因）。已用 mock SSH 服务器 + 带端口转发 18080 与 SOCKS5 11080 的档案做 Windows E2E：
  两个本地端口均实际监听，对话框与日志显示「监听中」。核心单测 79 个通过（新增 netstatus 2 个）。
- 2.0 图标与打包：窗口/任务栏图标通过 eframe 加载 `src-tauri/icons/icon.png`；Windows 可执行文件
  通过 `build.rs` + tauri-winres 嵌入 `icon.ico`（已用 llvm-readobj 确认存在 ICON 资源，6 个图标）。
  提供 `scripts/package-linux.sh`（release 二进制 + 图标 + `xtshell2.desktop` + README/LICENSE 打成
  `dist/xtshell2-<version>-linux-<arch>.tar.gz`）与 `scripts/package-windows.sh`（cargo-xwin 交叉构建后
  打便携包，有 zip 用 zip，否则 tar.gz），桌面入口模板在 `packaging/xtshell2.desktop`。
  GitHub Release 由 `.github/workflows/release.yml` 负责：推送 `v2.*` 标签后，发布与 1.0 同命名方式的产物：
  Windows x64（`xtshell-<ver>-win64-upx.exe`，`upx --best --lzma` 便携 exe）、macOS x86_64/arm64
  （`xtshell_<ver>_<arch>.dmg`，arch 为 `x64` / `aarch64`）、Linux x86_64/arm64
  （`xtshell_<ver>_<deb_arch>.deb` 与 `xtshell-<ver>-1.<rpm_arch>.rpm`，由 `scripts/package-linux-native.sh`
  生成，Ubuntu 22.04 上 glibc >= 2.35）。两个 macOS 目标均在 macos-15-intel runner 上构建
  （arm64 交叉编译）。所有构建 job 完成后自动创建或更新 GitHub Release，清理旧命名资产并附加
  `SHA256SUMS.txt`；不再附加 zip / tar 便携包。
- 1.0 数据迁移验证：将真实 1.0 的 `%APPDATA%\com.rayner.xtshell`（sessions.yaml/secret.key/known_hosts/
  zmodem）复制到临时目录后，以 `XTSHELL_DATA_DIR` 启动 2.0（Windows 截图验证）：1.0 的文件夹与
  会话档案全部正常加载显示；2.0 新设置保存在独立的 `settings.json`，不改动 1.0 数据。
- 2.0 内置 MCP 服务：从 1.0 移植 Streamable HTTP 服务（rmcp 3 + axum，无状态 JSON 响应），
  监听 `127.0.0.1:9567/mcp`（`XTSHELL_MCP_PORT` 可覆盖），提供 1.0 相同的 7 个工具：
  create_session / close_session / list_sessions / list_profiles / connect_profile / send_input /
  get_output。MCP 对话框显示监听状态并支持复制 URL/配置。无头探针 `examples/mcp_probe.rs`
  已验证 `tools/list` 与 `create_session(local)` 调用；GUI 启动时自动启动该服务。
- 2.0 UI 交互修复与 1.0 间距对齐：会话树每行改为整行 click_and_drag 响应（响应在内容之后注册，避免 Label 抢占
  点击；同时关闭全局 `selectable_labels`）：单击文件夹行展开/折叠，右键文件夹/档案弹出菜单，双击档案连接；
  Windows 自动化验证了文件夹展开、右键菜单、双击打开第二个标签。菜单下拉项固定 232px 宽，含图标列和右对齐
  快捷键列（新建 Ctrl+N）。弹出窗口全部 anchor 居中，标题 Heading 与主窗口 Body 同字号（14px），窗口边距
  16/12，表单 Grid 间距 12px；底部按钮统一 `dialog_footer`（分隔线 + 右对齐）——档案表单、设置窗口、主机密钥、
  认证重试、SFTP 输入、ZMODEM 均生效。已用 Windows 截图核对新建会话对话框与文件菜单。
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
  A mock SSH server injects a ZRQINIT needle: the 2.0 shows the unknown-direction prompt, and choosing
  receive opens the directory prompt.
- ZMODEM receive E2E with real lrzsz (core-level probe `apps/xtshell-desktop/examples/zmodem_probe.rs`):
  local PTY + `sz -b` sent a 100,000-byte binary file, the core receiver auto-started on the ask-dir
  event, progress events fired, and the saved file matched byte-for-byte (`ZMODEM_RX_OK`).
  ZMODEM send (rz peer), conflict resolution and cancellation are not yet tested end-to-end.

Next / pending:

- Remaining verification: SFTP upload/download native dialog click automation; sidebar DnD/collapse,
  SFTP-tab layout, disconnect/reconnect and clipboard UI click-throughs (tree click/context/double-click is now
  automation-verified); ZMODEM send-direction /
  conflict-resolution / cancelled-transfer end-to-end tests; manual host-key accept/reject button test;
  Linux fcitx/ibus IME; Windows clipboard copy/paste automation; release throughput benchmarks; wgpu vs glow
  comparison.
- 2.0 next features: native installers (NSIS/MSI/deb/AppImage) and auto-update; first-run migration prompt.
- 2.0 app.rs has been split into `src/app/{events,menu,sidebar,terminal,dialogs,profile_form,settings,session,sftp,zmodem,theme}.rs`.


## Layout

- `src/` - eframe/egui 2.0 desktop app (local PTY + SSH tabs, host-key/auth prompts, profile editor, SFTP panel,
  ZMODEM dialogs, built-in MCP service).
- `src/mcp.rs` - 7-tool MCP Streamable HTTP server (ported from 1.0).
- `examples/mcp_probe.rs` - headless MCP probe; `examples/zmodem_probe.rs` - core ZMODEM receive probe.
- `crates/xtshell-terminal/` - forked egui terminal widget with external byte feed.
