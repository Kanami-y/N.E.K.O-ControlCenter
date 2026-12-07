# 灵犀计划•部分•灵动岛N.E.K.O 控制中心跨平台架构与发行说明

> 适用分支：`feat/lingxi-ui-renovation`。本文描述 Tauri 2 跨平台版的架构、能力边界和发行方案。Windows 现有发行体系继续以 [Windows Release 工作流](../.github/workflows/windows-release.yml) 与 [CORE 模块文档](CORE-MODULES.md) 为准。

## 1. 范围与原则

跨平台版本使用 **Tauri 2 + 静态前端**，放在独立的 `tauri/` Cargo workspace 中。它不接管、不包装、也不替换现有 Windows 程序：

- Windows 继续使用 `Rust/Cargo.toml`、`Go/`、原生 DLL 模块和 `windows-release.yml`。
- Linux/macOS 只构建 `tauri/` workspace；任何 Cargo 命令都在该目录或显式指向 `tauri/Cargo.toml` 执行。
- 目标是把控制中心的完整产品功能带到 Linux/macOS，包括灵动岛与独立桌面组件。只有依赖 Windows API、其他应用私有数据库或专有硬件的部分按平台能力降级或隐藏，并在运行时明确标注。
- 所有平台能力必须可由运行时查询；界面不得把“未实现”显示成真实数据，也不得在缺少平台适配时伪造电量、媒体状态或通知。
- CI 只生成预览 artifacts，不读取签名 secrets，不创建 GitHub Release，也不修改 Windows 发布产物。

界面完整显示“灵犀计划•部分•灵动岛N.E.K.O 控制中心”，紧凑字标使用 N.E.K.O。Tauri 导航按工作台、工具、全局分组，当前页带 `aria-current`；≤900px 使用带名称与提示的图标导航，≤680px 底栏只保留概览、待办、专注与更多，能力卡折叠而非移除。Go 设置中心保留左侧分类、右侧单滚动页与旧 tab 编号映射，并为长页提供页内锚点。灵动岛覆盖层仅调整 CSS 热区、字体和展开态滚动；屏幕边界夹取仍由 Rust 负责，reduced motion、隐藏暂停与 placement revision 契约不变。品牌文案变化不改变可执行文件、产品标识、数据目录、IPC 或协议名称。

## 2. 仓库与运行时架构

```text
仓库根目录
├── Rust/                     Windows 既有 Rust workspace（保持不变）
├── Go/                       Windows 既有设置中心（保持不变）
├── .github/workflows/
│   ├── windows-release.yml   Windows 正式发布（保持不变）
│   └── cross-platform.yml    Linux/macOS 原生预览构建
├── build/source-policy.json  源码与许可清单（新依赖进入发行前需复核）
└── tauri/                    独立 Cargo workspace
    ├── Cargo.toml            [workspace]
    ├── crates/
    │   ├── core/             跨平台领域模型、状态机、存储与 IPC 逻辑
    │   ├── services/         天气、邮件、在线歌词、额度、桌面服务、数据插件与恢复点
    │   └── media/            Linux MPRIS / macOS AppleScript 媒体适配
    ├── app/                  Tauri 应用壳、命令注册、平台适配
    ├── ui/                   静态 HTML/CSS/JS，无 Node 构建步骤
    ├── capabilities/         Tauri 能力/权限配置
    ├── icons/                打包图标
    └── tauri.conf.json       Tauri 2 打包配置
```

### 2.1 分层

| 层 | 职责 | 不应承担的职责 |
| --- | --- | --- |
| `tauri/ui` | 展示、用户输入、调用前端命令 | 直接读取任意本机文件、执行插件代码、依赖 Windows API |
| `tauri/app` | Tauri 窗口/托盘、命令桥接、系统集成、打包入口 | 在 UI 线程直接处理长时间阻塞任务 |
| `tauri/crates/core` | 设置、待办、专注、历史、能力模型、导入导出与协议校验 | 直接依赖 Windows DLL 或假设固定可执行文件目录 |
| `tauri/crates/services` | 天气、只读邮件、在线歌词、额度与组件目录；导入时不联网、不读凭据 | 自动启动后台抓取、持久化邮件正文或伪造未接入能力 |
| `tauri/crates/media` | Linux MPRIS / macOS AppleScript 适配与运行时能力探测 | 假设播放器一定存在，或把 Windows SMTC 状态当作 Unix 数据 |
| 平台适配 | Linux/macOS 的媒体、通知、目录、socket 与权限差异 | 静默降级为看似成功的假数据 |

核心 crate 保持平台无关；需要系统 API 的代码通过适配层接入。构建产物中的 `capabilities` 是前端和本地 IPC 客户端判断功能是否可用的统一来源。

### 2.2 灵动岛与桌面组件层

跨平台覆盖层由单个 Tauri 进程内的多个透明 WebView 组成：`island-visual` 负责纯视觉，`island-input` 在用户显式交互时接收输入，`desktop-canvas` 负责 27 类桌面组件目录（26 类真实渲染，用机时长为配置预览），`widget-input` 是布局/配置窗口。普通桌面组件默认点击穿透；编辑模式才启用拖拽和配置。灵动岛状态机统一媒体、歌词、待办、专注、通知、提醒与数据插件活动，并保留 Normal/Strip/Mini/Card 四种形态。

覆盖层位置、布局、可见性和组件目录持久化在应用数据目录；平台层只报告真实能力。Wayland 的定位、全屏、前台应用与锁定键识别，macOS 的其他应用通知读取，以及 Unix 的 Windows DLL 热更新均不会被伪造为可用。

### 2.3 与 Windows 的关系

跨平台版本不读取 Windows 的通知数据库，不加载 `dotisle_*.dll`，也不调用 Windows 更新助手。两个体系可以安装在同一台机器上，但使用不同的应用身份和数据目录，不应同时写同一份数据。Windows 的 `--workspace` 构建仍然从仓库根目录或 `Rust/`  workspace 解析，不会包含 `tauri/`。

## 3. 支持、降级与不可用

本文使用三个状态：

- **支持**：在目标平台提供完整或主要等价能力。
- **降级**：核心流程可用，但平台集成、交互方式或自动化程度有限。
- **不可用**：第一版不提供；相关入口应隐藏或禁用，并说明原因。

### 3.1 功能矩阵

| 功能 | Windows 现有版本 | Linux 跨平台版 | macOS 跨平台版 |
| --- | --- | --- | --- |
| 控制中心主窗口、主题与基础设置 | 支持 | 支持 | 支持 |
| 待办、专注/计时、历史与统计 | 支持 | 支持 | 支持 |
| 设置导入/导出、打开数据目录 | 支持 | 支持 | 支持 |
| 本地数据插件（manifest + JSON） | 支持 | 支持 API v1；不执行插件代码 | 支持 API v1；不执行插件代码 |
| 音乐信息与播放控制 | 支持，依赖播放器接口 | 降级：MPRIS 运行时探测，仅在成功连接播放器时报告能力 | 降级：AppleScript 运行时探测，仅在成功连接播放器时报告能力 |
| 本地歌词解析、列表与读取 | 支持 | 支持 LRC/纯文本、同步偏移与受限目录读取 | 支持 LRC/纯文本、同步偏移与受限目录读取 |
| 在线歌词服务层 | 支持，受服务与播放器接口影响 | 降级：LRCLIB/公开元数据服务已实现，当前 UI 仅展示能力目录，不自动联网 | 降级：LRCLIB/公开元数据服务已实现，当前 UI 仅展示能力目录，不自动联网 |
| 天气服务层 | 支持 | 降级：7 个来源已实现，当前 UI 仅展示能力目录，不自动联网 | 降级：7 个来源已实现，当前 UI 仅展示能力目录，不自动联网 |
| 在线更新检查与受控下载 | 支持 | 支持受限：仅 stable 官方发布；SHA-256 校验后暂存，不自动执行或安装 | 支持受限：仅 stable 官方发布；SHA-256 校验后暂存，不自动执行或安装 |
| 托盘与单实例 | 支持 | 支持 Tauri 托盘、单实例与本地 IPC | 支持 Tauri 托盘、单实例与本地 IPC |
| 开机自启 | 支持 | 支持常规桌面注册；Flatpak/只读安装需宿主入口 | 支持 LaunchAgent；沙箱安装需宿主入口 |
| 灵动岛 | 支持 | 支持多透明窗口、Normal/Strip/Mini/Card、媒体/歌词/待办/专注/通知/插件组件；Wayland 全屏与置顶受限 | 支持多透明窗口、Normal/Strip/Mini/Card；不读取其他应用通知 |
| 独立桌面组件 | 支持 | 支持 27 类组件目录（26 类真实渲染，用机时长为配置预览）、布局编辑、拖拽/点击穿透、多显示器；Wayland 定位受限 | 支持 27 类组件目录（26 类真实渲染，用机时长为配置预览）、布局编辑、拖拽/点击穿透、多显示器 |
| 微信/飞书/钉钉/企业微信通知监听 | 支持，依赖客户端与系统 | 不可用：不读取 Linux 客户端数据库或通知内容 | 不可用：不读取 macOS 客户端数据库或通知内容 |
| 应用内待办/专注提醒 | 支持 | 支持定时/待办/专注/快捷/久坐提醒、贪睡、重启补发；通知 daemon 不可用时显式失败 | 支持同等调度；系统通知权限不足时显式失败 |
| 锁定键、静音、触控板 OSD | 支持 | 降级：支持 X11 可读键与常用 OSD 事件；Wayland 前台键/锁定键/置顶受限 | 降级：支持媒体/音量等主要事件，不读取其他应用通知 |
| 蓝牙设备连接提醒 | 支持 | 降级：BlueZ 已配对设备连接可监听，电量依赖设备属性 | 降级：IOBluetooth 已配对设备连接可监听，电量依赖设备属性 |
| 设备电量 | 支持，依赖 Windows/设备 API | 支持 sysinfo 可读电量；未知值不伪造 | 支持 IOKit/pmset 可读电量；未知值不伪造 |
| Windows 材质、云母、动态取色 | 支持 | 降级：使用跨平台纯色/主题效果 | 降级：使用跨平台纯色/主题效果 |
| DLL 模块替换与模块热更新 | 支持 | 不可用：Unix 不加载 Windows DLL | 不可用：Unix 不加载 Windows DLL |
| 自动安装更新与失败回滚 | Windows 更新器支持 | 支持受控暂存、恢复点与回滚；deb/只读/沙箱安装需用户手动确认 | 支持受控暂存、恢复点与回滚；签名公证后的安装由用户确认 |

Windows 音乐控制在 SMTC 不可用时会尝试网易云原生 UIA 传输控制（播放/暂停、上一首、下一首），最后回退到系统媒体键。只有播放器状态或歌曲确实变化才报告确认；`SelectedSources` 会按当前模式过滤驱动灵动岛的播放器。UIA 控件树因网易云版本而异，无法唯一定位时会明确失败，不猜按钮、不抢焦点、不恢复旧 `webcmd` 通道。
Unix 使用自己的 API v1 数据插件协议（manifest + 实时 JSON state），不会加载 Windows `dotisle_*.dll`，也不会执行插件目录中的代码。Windows 的 `moduleReady`、`moduleErrors` 仍保持 Windows 语义；Unix 通过 `dataPlugins`、`desktopServices`、`overlay` capability 报告真实能力。`software_update` 表示官方发布查询、受控暂存与恢复点回滚，不代表 Windows DLL 更新器。所有系统能力均以运行时探测结果为准。

## 4. 数据目录与文件边界

### 4.1 目录

| 平台 | 数据目录 | 运行时 socket |
| --- | --- | --- |
| Windows | 沿用现有 Windows 版本的数据目录与 `Data` 布局 | 沿用现有命名管道，不在本文改变 |
| Linux | `${XDG_DATA_HOME:-$HOME/.local/share}/NekoControlCenter` | `${XDG_RUNTIME_DIR}/neko-control-center.sock`；缺少运行时目录时回退到 `$HOME/.cache/neko-control-center.sock` |
| macOS | `$HOME/Library/Application Support/NekoControlCenter` | 私有 `TMPDIR` 下的 `neko-control-center.sock`，目录权限 `0700`，仅同一 UID 可访问 |

Linux/macOS 不使用便携目录覆盖用户主目录，也不要求应用以 root 运行。socket 只用于本机进程通信，不监听 TCP 端口。若运行时目录不可用或权限不安全，应禁用 socket，而不是退化为人人可写的公共路径。

### 4.2 写入规则

- 设置、待办、专注和历史分别保存为 `settings.json`、`todos.json`、`focus.json`、`history.json`；`backups/` 保存设置备份和损坏文件隔离，`exports/` 保存用户导出，`updates/` 只保存已校验但未处理的更新资产。
- Unix 数据目录权限为 `0700`，JSON 文件权限为 `0600`；设置保留最近 10 份备份。单个状态 JSON 文件读取上限为 1 MiB，超限时隔离原文件并恢复默认状态；未来设置 schema 则保留原文件并返回 `settings_schema_too_new`。待办最多 4096 条，超限时保留原文件并返回 `todo_limit_reached`。
- 写入使用临时文件加原子替换，避免崩溃时留下半份 JSON。
- 数据格式带 schema 版本；升级前备份，迁移失败时保留原文件并报告错误。
- 导入导出只接受明确允许的字段和大小，校验路径、枚举、数值范围与 JSON 结构。
- 日志默认不记录通知正文、账号、验证码或完整设置导出内容。
- 用户可以通过 `open_data_directory` 打开目录；该命令只打开本应用数据目录，不接收任意 shell 命令。

## 5. 本地 IPC 协议 v1

Linux/macOS 的本地客户端通过 Unix domain socket 与正在运行的应用通信。协议是 **UTF-8、换行分隔的 JSON**：每行一个紧凑 JSON 对象。每个连接只处理一个请求和一个响应，随后关闭；不提供多路复用。传输层不执行请求中的字符串，不提供远程 HTTP API。

### 5.1 请求

```json
{"version":1,"command":"get_state","value":{}}
```

| 字段 | 规则 |
| --- | --- |
| `version` | 必须为整数 `1`；未知主版本拒绝 |
| `command` | 非空 snake_case 命令名，不使用路径、Shell 或任意方法名 |
| `value` | JSON 对象；无参数时使用 `{}` |

### 5.2 响应

成功信封固定包含 `value` 与 `error`：

```json
{"version":1,"ok":true,"value":{"app":"NekoControlCenter"},"error":null}
```

失败信封固定包含 `value` 与 `error`：

```json
{"version":1,"ok":false,"value":null,"error":{"code":"invalid_request","message":"value must be an object"}}
```

错误码必须是稳定的 snake_case；当前 core 常见代码包括 `invalid_input`、`not_found`、`io_error`、`network_error` 与 `internal_error`。客户端应按 `code` 分支，不依赖 `message` 文本；错误消息不包含 secret、完整路径堆栈或通知正文。

### 5.3 命令族

| 命令族 | 用途 |
| --- | --- |
| `get_version` | 返回应用版本、协议版本与构建目标 |
| `get_capabilities` | 返回当前平台支持、降级、不可用能力及原因 |
| `get_state` | 获取可序列化的概览状态 |
| `get_settings` / `update_settings` | 读取和校验更新设置 |
| `todo_*` | 待办列表、创建、更新、完成与删除 |
| `focus_*` | 专注状态、开始、暂停、恢复和结束 |
| `history_*` | 历史查询与清理 |
| `export_settings` / `import_settings` | 显式、可校验的设置迁移 |
| `open_data_directory` | 打开本应用数据目录 |
| `check_updates` / `download_update` | 查询官方 stable 发布；下载仅接受最新发布资产，校验 SHA-256 后暂存，不自动执行或安装 |

已确认的只读 IPC 命令为：`get_state`、`get_settings`、`get_capabilities`、`get_history`、`list_todos`、`focus_tick`、`list_lyrics`、`read_lyrics`、`check_updates`、`get_version`、`export_settings`。具体写操作命令和参数以当前 Tauri 应用命令注册与 core 测试为准。新增可选命令可以保持 v1；删除命令、改变字段含义或破坏数据格式必须提升协议/数据 schema 版本。

前端还可通过 Tauri `invoke` 调用 `get_service_capabilities`、`get_widget_catalog`、`get_quota_catalog` 与 `get_media_capabilities`。这些是 Tauri 命令，不属于当前 Unix socket 的 `Service::execute` 命令集；媒体能力必须运行时探测，服务目录查询不触发网络。

Windows 兼容层的 `moduleReady`、`moduleErrors` 和 `softwareUpdate` 是状态字段，不是 Unix socket 命令；Unix 上保持 unknown/N/A。Windows 控制中心的 `moduleRefresh`、`checkUpdate` 动作只有在主 Tauri endpoint 可响应时才允许执行，Unix 不安装 Windows DLL 更新。

### 5.4 客户端要求

- 每个请求建立独立连接；请求上限 16 KiB，响应上限 1 MiB，单次读取/写入超时 5 秒，连接总 deadline 15 秒。
- 服务器最多同时处理 32 个连接；超限返回 `ipc_busy`，不无限排队。未知版本返回 `unsupported_version`，未知命令返回 `unknown_command`。
- 写操作可能已经生效但响应丢失，因此 mutations 不得自动重试；需要确认时先读取状态。
- 遇到非法 JSON、超长行、超时或未知版本立即关闭连接，不尝试猜测或补全请求。
- 不把 socket 路径或响应内容写入公开日志。
- 不通过 IPC 执行任意代码、打开任意文件或绕过 Tauri 能力配置。

## 6. 构建与 CI

### 6.1 原生构建矩阵

[`cross-platform.yml`](../.github/workflows/cross-platform.yml) 在以下 GitHub-hosted runner 上原生编译，不使用 QEMU 或交叉编译：

| Job | Runner | Rust target | 产物 |
| --- | --- | --- | --- |
| Linux x86_64 | `ubuntu-22.04` | `x86_64-unknown-linux-gnu` | `.deb`、`.AppImage` |
| Linux arm64 | `ubuntu-24.04-arm` | `aarch64-unknown-linux-gnu` | `.deb`、`.AppImage` |
| macOS arm64 | `macos-15` | `aarch64-apple-darwin` | `.app`、`.dmg` |

工作流会执行 `uname -m` 架构断言。若 GitHub 的 runner 标签映射发生变化，job 会明确失败，而不会静默产出错误架构。`macos-14` 作为当前使用的常见稳定标签；组织或 GitHub 变更标签时，应同步更新矩阵和本文，且必须保持原生 arm64。

### 6.2 工作流内容

触发事件：`pull_request`、`push`、`workflow_dispatch`。

每个 job：

1. 检出源码并验证原生架构。
2. 安装 Rust stable、Node.js 22 和固定版本 Tauri CLI `2.8.4`。
3. Linux 安装 GTK 3、WebKitGTK 4.1、AppIndicator、rsvg、libxdo、OpenSSL 与 patchelf 等依赖。
4. 在 `tauri/` 执行 `cargo fmt --all -- --check`、`cargo test --workspace --locked`、`cargo check --workspace --locked`。
5. 在 `tauri/app` 执行 `tauri build`，Linux 打包 AppImage/Debian，macOS 打包 app/DMG。
6. 上传预览 artifact，保留 7 天。

权限只有 `contents: read`。工作流不引用 Apple 证书、minisign 私钥、Tauri updater 私钥或任何签名 secret，也不包含 release 创建/上传步骤。静态 UI 位于 `tauri/ui`，没有 `package.json` 或前端编译步骤；Node 22 用于安装和运行 Tauri CLI。CI 固定 `@tauri-apps/cli@2.8.4`，因为 npm 没有 `2.8.5` 二进制；Rust crate 仍固定为 `=2.8.5`，不要用 `@2` 浮动安装 CLI。

### 6.3 本地构建

前置工具：Rust 1.85 或更高、Node.js 22、Tauri CLI `2.8.4`。Linux 还需要 Tauri 2 的系统依赖：

```bash
sudo apt-get update
sudo apt-get install -y --no-install-recommends \
  build-essential curl wget file libxdo-dev libgtk-3-dev libssl-dev librsvg2-dev \
  libayatana-appindicator3-dev libwebkit2gtk-4.1-dev patchelf
npm install --global @tauri-apps/cli@2.8.4
```

从仓库根目录执行：

```bash
cd tauri
cargo fmt --all -- --check
cargo test --workspace --locked
cargo check --workspace --locked
cd tauri/app
tauri build --bundles appimage,deb
```

macOS 需要 Xcode Command Line Tools。生成仅供本地测试的 ad-hoc 签名 app/DMG：

```bash
cd tauri
cd tauri/app
tauri build \
  --bundles app,dmg \
  --config '{"bundle":{"macOS":{"signingIdentity":"-","hardenedRuntime":false}}}'
```

默认输出位于 `tauri/target/release/bundle/`：Linux 为 `deb/` 与 `appimage/`，macOS 为 `macos/` 与 `dmg/`。不要在仓库根目录对 Windows workspace 运行这里的 `--workspace` 命令。

### 6.4 许可与源码策略

Tauri 和新增 Rust/npm 依赖进入正式发行前，必须生成并审核依赖许可清单，核对 `build/source-policy.json`、`THIRD-PARTY-NOTICES.md` 与随包许可文件。不能因为 CI 编译成功就跳过许可审查。新增依赖若要求随包提供许可文本，应先补充对应文件，再谨慎更新 reviewed 清单；本说明本身不授予任何许可豁免。

## 7. 打包、签名与校验

### 7.1 预览产物

CI artifacts 是未公证、未正式签名的预览包：

- Linux：`.deb` 便于系统安装，`.AppImage` 便于免安装试用。
- macOS：`.app` 与 `.dmg` 使用 ad-hoc 签名，仅证明本地构建可运行，不满足 Developer ID 分发或公证要求。
- Actions artifact 的 ZIP 容器不是发行签名；正式分发应使用下节的独立签名清单。

### 7.2 macOS 正式签名与公证

正式 macOS 发行必须在受保护、非 PR 的发布流水线中完成：

1. 从安全存储导入 Apple Developer ID Application 证书和私钥到临时 keychain。
2. 使用固定签名身份、entitlements 与 hardened runtime 配置签名 `.app`。
3. 对 `.app` 内嵌套组件、可执行文件和 framework 做 `codesign --verify --deep --strict` 检查。
4. 创建 `.dmg`，签名 DMG，并使用 `xcrun notarytool submit` 提交公证。
5. 公证成功后执行 `xcrun stapler staple`，再次验证 app 与 DMG。
6. 使用 `spctl --assess --type execute --verbose` 确认 Gatekeeper 评估结果。

签名 secret 只应存在于正式发布环境；`cross-platform.yml` 不得读取这些 secret。公证失败、stapler 失败或签名身份不匹配时，构建必须失败，不能把 ad-hoc 包标记为“已签名正式版”。

### 7.3 Linux minisign 与 SHA256SUMS

正式 Linux 发行应在所有目标包生成后、发布前创建校验清单：

```bash
cd dist
find . -maxdepth 1 -type f ! -name 'SHA256SUMS' ! -name 'SHA256SUMS.minisig' \
  -print0 | sort -z | xargs -0 sha256sum > SHA256SUMS
minisign -Sm -s /secure/path/neko_private.key -m SHA256SUMS
```

发布 `SHA256SUMS` 与 `SHA256SUMS.minisig`，并通过独立渠道公布 minisign 公钥。用户先验证签名，再校验文件：

```bash
minisign -Vm SHA256SUMS -p neko_public.pem
sha256sum -c SHA256SUMS
```

`SHA256SUMS` 不覆盖自身和签名文件；签名覆盖清单的完整字节。若启用 Tauri updater，还需要 updater 私钥签名，minisign 清单不能替代 updater 的更新签名。

### 7.4 v2 release manifest 方案

跨平台发布索引使用 `schemaVersion: 2`，用于描述多平台 artifact、能力、数据 schema 与回滚信息。它是 Windows v1 发布协议的增量扩展，不改变 Windows 现有清单的读取方式。

示例（URL、摘要和大小均为占位值）：

```json
{
  "schemaVersion": 2,
  "product": "NekoControlCenter",
  "version": "5.4.0",
  "channel": "preview",
  "createdAt": "2026-12-05T00:00:00Z",
  "commit": "0000000000000000000000000000000000000000",
  "dataSchemaVersion": 1,
  "artifacts": [
    {
      "target": "x86_64-unknown-linux-gnu",
      "kind": "deb",
      "url": "https://example.invalid/releases/5.4.0/neko-control-center_5.4.0_amd64.deb",
      "sha256": "0000000000000000000000000000000000000000000000000000000000000000",
      "size": 1,
      "signature": {
        "type": "minisign",
        "url": "https://example.invalid/releases/5.4.0/SHA256SUMS.minisig",
        "publicKey": "replace-with-trusted-minisign-public-key"
      },
      "minimumOs": "Ubuntu 22.04"
    },
    {
      "target": "aarch64-apple-darwin",
      "kind": "dmg",
      "url": "https://example.invalid/releases/5.4.0/NekoControlCenter-5.4.0-arm64.dmg",
      "sha256": "1111111111111111111111111111111111111111111111111111111111111111",
      "size": 1,
      "notarized": true,
      "minimumOs": "macOS 11.0"
    }
  ],
  "capabilities": {
    "desktopWidgets": false,
    "windowsNotificationListeners": false,
    "nativeModuleHotUpdate": false
  },
  "rollback": {
    "previousVersion": "5.3.8",
    "dataSchemaCompatible": true
  }
}
```

发布与客户端规则：

- manifest 本身必须签名；未知 `schemaVersion` 主版本拒绝，而不是按 v1 猜测解析。
- artifact URL 使用不可变的版本化 HTTPS 地址；校验 SHA-256、大小、目标架构和最低系统版本。
- 先验证信任根和签名，再下载并校验 artifact；失败不得执行安装器或替换应用。
- manifest 中的能力标记必须与对应构建的 `get_capabilities` 结果一致。
- 数据 schema 不兼容时禁止静默回退；必须提供迁移或明确要求备份后全新安装。
- Windows v1 清单与 v2 跨平台清单可以并存，但发布流水线必须明确目标平台，不能把 Unix 包上传到 Windows 更新通道。

## 8. 安全边界

- **本地 IPC**：Unix socket 仅同一 UID 可用，权限为 `0600`；macOS 使用私有临时目录并确保目录 `0700`。不暴露 TCP、不提供远程管理。
- **命令白名单**：IPC 和 Tauri 命令显式注册；请求不能指定任意方法、路径、环境变量或 Shell 片段。
- **插件**：Unix 第一版不提供外部插件 API；Windows 数据插件仍只读取受限的 manifest/JSON 数据，不执行脚本、DLL 或任意网络下载，路径和文件大小必须校验。
- **设置迁移**：导入是数据操作，不是代码加载；拒绝未知危险字段并限制大小。
- **网络**：更新检查等联网功能由用户显式触发；不上传通知正文、待办或账号作为遥测。
- **发布**：CI 使用最小 `contents: read` 权限；签名材料只进入受保护的正式发布环境。
- **更新摘要**：应用内更新只信任官方发布响应中的 SHA-256；IPC 提供的 `expected_sha256` 仅用于一致性比对，不能替代或覆盖官方摘要。发布元数据上限 1 MiB，下载流上限 512 MiB，校验通过后才提交暂存文件。
- **失败行为**：能力缺失返回 `not_supported` 或能力标记，不返回伪造的成功状态。

## 9. 升级与回滚

### 9.1 升级前

1. 退出应用并确认没有后台写入。
2. 备份数据目录；导出设置仅作为补充，不替代完整备份。
3. 记录当前版本和数据 schema 版本。
4. 校验新包签名/摘要，并确认目标架构与最低系统版本。

### 9.2 平台回滚

| 平台 | 回滚方式 |
| --- | --- |
| Linux `.deb` | 安装上一版本 `.deb`，例如 `sudo apt install ./previous.deb`；不要混用不同架构包 |
| Linux AppImage | 保留旧文件，将新文件移走并恢复旧 AppImage 与可执行权限 |
| macOS | 退出应用，将新 `.app` 移入废纸篓或备份目录，再从上一版本 DMG/ZIP 恢复 `.app` |
| Windows | 继续使用现有 Windows 更新器和模块回滚流程，本文件不改变其行为 |

恢复数据前先比较 schema 版本。若新版本已迁移数据，直接恢复旧程序可能无法读取；应使用升级前备份，或按迁移说明降级。socket 文件在应用退出后可能残留，应以当前 UID、路径和应用身份校验后清理，不能删除其他进程的 socket。

### 9.3 回滚验收

- 旧版本能启动并读取备份数据。
- 新版本创建的数据要么兼容，要么有明确转换/放弃策略。
- 内置模块状态、设置导出和通知权限不会因回滚泄露到其他用户目录。
- 发布清单记录 `previousVersion` 与 `dataSchemaCompatible`，客户端不得宣称不兼容回滚“无损”。

## 10. 已知限制

- 本地验证命令为 `cargo test --workspace`、`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、六个覆盖层脚本的 `node --check` 与两个 Node 测试文件的 `node --test`。当前单元测试共 184 项（app 44、core 53、media 30、services 57）；Linux arm64 `.deb` 已在 Tauri 2.8.5 依赖下完成 release 构建。
- 跨平台版已提供灵动岛、27 类桌面组件目录（26 类真实渲染，用机时长为配置预览）、提醒、系统通知投递、X11/macOS OSD、蓝牙、电池、自启、数据插件与恢复点。Wayland 前台/锁定键、Flatpak 宿主自启、macOS 读取其他应用通知、Unix 加载 Windows DLL 等仍按平台限制降级或不可用。
- 本地歌词可读取，但在线补全、播放器同步、媒体控制、设备电量和系统通知没有 Unix 适配时必须保持不可用，不能以占位数据伪装为支持。
- Linux 依赖 WebKitGTK 4.1；过旧或非标准发行版可能缺少运行库。`.AppImage` 也不能免除所有系统库要求。
- macOS CI 产物是 ad-hoc 签名，未经 Developer ID 公证；正式分发前必须完成签名、公证和 stapler。
- runner 标签可能变化；架构断言会阻止错误架构产物，但维护者仍需关注 GitHub runner 公告。
- CI 只覆盖原生 runner 上的编译、单元测试和打包，不等于所有桌面环境、播放器、通知客户端和蓝牙设备均已验收。
- 第一版 Unix 更新以手动换包为主；`download_update` 只暂存已校验资产，v2 manifest 是发行索引方案，不意味着已经实现自动安装器。

## 11. 相关文档

- [根 README](../README.md)
- [Windows 构建说明](BUILDING.md)
- [Windows CORE 与 DLL 模块](CORE-MODULES.md)
- [数据插件 API v1](PLUGIN-DEVELOPMENT.md)
- [使用声明与数据说明](DISCLAIMER.md)
- [第三方与字体声明](../THIRD-PARTY-NOTICES.md)
- [MIT 许可](../LICENSE)
