# N.E.K.O 控制中心 · Linux / macOS 跨平台版

这是 `Rust/` 原生 Windows 控制中心的独立跨平台实现，使用 **Tauri 2.8.5**、Rust 核心与无构建步骤的静态 HTML/CSS/JavaScript。它不会加载 Windows DLL，也不会把 Windows 专属能力伪装成 Unix 功能。

## 当前能力边界

| 能力 | 状态 | 说明 |
| --- | --- | --- |
| 设置、原子持久化、备份与迁移 | 支持 | 私有目录、0600 文件、损坏文件隔离、保留最近 10 份设置备份 |
| 待办、专注计时、本地历史 | 支持 | 使用设备本地时间；支持跨午夜分日统计 |
| 系统托盘、单实例、本地 IPC | 支持 | Tauri 原生托盘；第二次启动聚焦已有窗口 |
| 本地歌词 | 支持 | LRC / 纯文本、多时间戳、偏移；仅读取用户配置目录 |
| 内置模块开关 | 支持 | 只启停本应用中的业务模块，不扫描或执行原生插件 |
| GitHub 更新 | 支持（受限） | 仅检查官方发布；下载必须校验 SHA-256，只暂存，不自动执行 |
| 开机自启 | 支持（受限） | Linux/macOS 登录项已实现；Flatpak、只读或沙盒安装需系统设置手动处理 |
| 通知监听与规则 | 分平台 | Linux D-Bus 监听新通知并应用规则；macOS 不读取其他应用通知 |
| 系统媒体控制 | 运行时探测 | Linux MPRIS / macOS AppleScript；仅在成功连接播放器时报告能力，无播放器不伪造状态 |
| 天气、邮件、在线歌词服务层 | 已实现，未全部接入 UI | 7 个天气源、只读 TLS IMAP、LRCLIB/公开元数据查询；当前界面只展示服务能力目录，不自动联网或读取凭据 |
| 系统通知监听 / 提醒音 | 分平台 | Linux 监听新通知；提醒音未打包，不伪造播放成功 |
| 设备提醒、OSD、灵动岛、桌面嵌入 | 运行时探测 | 蓝牙已配对连接、X11/macOS OSD、透明覆盖层与 26 类组件目录（25 类真实渲染，用机时长为配置预览）已实现；Wayland/全屏/锁定键等能力明确降级 |
| 原生 DLL 插件、`moduleReady` / `moduleErrors` | 不可用 | 不适用于 Linux/macOS；真实错误通过 IPC `error.code` 返回 |

### 与 Windows 原生版的明确差异

- 外观只有 `Original`。Windows 旧设置中的其他组件样式视为已退役字段，不重新提供。
- 专注是**单计时器子集**：1–180 分钟、暂停/继续、停止、跨午夜统计。Windows 的最多 8 个计时器、工作流、延长、跳过与圈数不在本版本范围内。
- 包含跨平台灵动岛与桌面组件编辑器；不包含 Windows 原生插件加载器、SMTC、Windows 通知捕获或 DLL 热更新。Unix 媒体控制使用 MPRIS/AppleScript，不是 SMTC。
- `en-us` 可作为兼容偏好保存，但界面文案尚未翻译，不能声称已有完整英文 UI。
- 开机自启已接入 Linux/macOS 登录项；自动扫描歌词、自动开始休息、启动时最小化等偏好仍只保存，不创建未声明的后台任务。

运行时通过 `get_capabilities` 返回同一份能力矩阵，界面“平台能力”页直接展示它。

## 构建

前置条件：

- Rust 1.85 或更高（Tauri 官方最低为 1.77.2；本工作区因 `atomic-write-file` 要求 1.85）。
- Linux：GTK 3、WebKitGTK 4.1、librsvg、libayatana-appindicator 开发包。
- macOS：Xcode Command Line Tools；最低系统版本 11.0。

```bash
cd tauri
cargo test -p neko-control-center-core
cargo check -p neko-control-center-app
cd app
tauri dev
tauri build --bundles deb,appimage   # Linux
tauri bundle --bundles app          # macOS
```

`tauri/ui/` 是最终前端产物，没有 `package.json`、Vite 或 CDN 依赖。不要为普通 Rust 构建安装前端依赖。

> **版本锁定说明：** Tauri 2.8.5 对其内部 crate 使用了较宽的 semver 范围。本工作区直接固定 `tauri-runtime=2.8.0`、`tauri-runtime-wry=2.8.1`、`tauri-utils=2.8.0`，避免未来的 2.11 内部 API 与 2.8 应用层混用。npm 尚无 2.8.5 CLI，因此 CLI 固定为兼容的 `@tauri-apps/cli@2.8.4`。`Cargo.lock` 必须纳入版本控制。Windows 目标未被声明为本项目支持目标；不要移除 Unix IPC 防护后宣称 Windows 已支持。

## 目录结构

```text
tauri/
├── Cargo.toml / Cargo.lock      独立 Rust 工作区与锁定依赖
├── tauri.conf.json              Tauri 配置、CSP、窗口与打包
├── capabilities/default.json    仅 core:default；无 shell execute 权限
├── ui/                          静态前端产物
├── icons/                       应用图标
├── crates/
│   ├── core/                    无 GUI 的业务核心与测试
│   ├── services/                天气、邮件、在线歌词、额度与小组件目录
│   └── media/                   Linux MPRIS / macOS AppleScript 媒体适配
└── app/
    ├── src/main.rs              Tauri 生命周期、托盘、命令注册、IPC
    ├── src/commands.rs          Tauri 命令包装
    └── src/service.rs           命令分发与状态协调
```

核心 crate 不依赖 Tauri、WebKit 或 Windows API，可在无显示服务器环境中测试。应用 crate 负责 GUI、托盘与系统集成。

## 数据目录与持久化

| 平台 | 根目录 |
| --- | --- |
| Linux | `${XDG_DATA_HOME:-$HOME/.local/share}/NekoControlCenter` |
| macOS | `$HOME/Library/Application Support/NekoControlCenter` |
| Windows（仅路径逻辑） | `%LOCALAPPDATA%\NekoControlCenter`，回退 `%APPDATA%\NekoControlCenter` |

主要文件：

- `settings.json`：带 `schema_version: 1` 的类型化设置；每次变更前备份。
- `todos.json`、`focus.json`、`history.json`：本地业务状态。
- `backups/`：设置备份、损坏文件隔离与迁移前副本。
- `exports/`：用户导出的设置文件。
- `updates/`：已校验但尚未由用户处理的更新资产。

Unix 目录权限为 0700，JSON 文件为 0600。设置 JSON 损坏时隔离到 `backups/` 并使用默认值；**未来 schema** 会保留原文件并返回 `settings_schema_too_new`，不会降级覆盖。导入/导出只包含设置，不包含待办、计时或历史。

## IPC v1

应用启动时自动监听。传输为**每个连接一帧、顺序请求/响应**，不支持同一连接多路复用。

- Linux：`${XDG_RUNTIME_DIR}/neko-control-center.sock`；未设置时回退 `${HOME}/.cache/neko-control-center.sock`。
- macOS：`${TMPDIR}/neko-control-center.sock`，父目录必须是当前用户私有目录。
- Windows 源码兼容层使用 `\\.\pipe\NekoControlCenter.Native.Settings.v1`，但本项目交付目标为 Linux/macOS。

请求与响应均为 UTF-8 JSON，以单个 `\n` 结束。请求上限 16 KiB，响应上限 1 MiB；单连接读取、命令执行与响应发送共享 15 秒单调时钟截止时间，服务端最多同时处理 32 个连接，超出时返回 `ipc_busy`。

```json
{"version":1,"command":"get_settings","value":{}}
```

成功：

```json
{"version":1,"ok":true,"value":{"schema_version":1},"error":null}
```

失败：

```json
{"version":1,"ok":false,"value":null,"error":{"code":"invalid_input","message":"示例错误"}}
```

Unix 服务器检查父目录属主与权限、socket 文件权限（0600）和对端 UID。Linux 使用 `SO_PEERCRED`，macOS 使用 `getpeereid`。连接顺序处理、单帧后关闭；未知版本返回 `unsupported_version`，未知命令返回 `unknown_command`。只读命令可安全重试；创建、修改、导入等变更命令**不得自动重放**。

命令（`value` 使用 JSON snake_case 字段；Tauri `invoke` 参数使用 camelCase）：

| 命令 | 作用 |
| --- | --- |
| `get_state` / `get_settings` / `get_capabilities` | 状态、设置、能力矩阵 |
| `update_settings` / `set_module` | 嵌套设置补丁 / 模块启停 |
| `list_todos` / `create_todo` / `update_todo` / `toggle_todo` / `delete_todo` | 待办 CRUD |
| `focus_start` / `focus_pause` / `focus_resume` / `focus_stop` / `focus_tick` / `focus_dismiss` | 单计时器 |
| `get_history` | 本地历史（启用时） |
| `export_settings` / `import_settings` / `open_data_directory` | 设置迁移与数据目录 |
| `get_version` / `check_updates` / `download_update` | 版本与官方更新 |
| `list_lyrics` / `read_lyrics` | 扫描歌词目录 / 读取配置目录内文件 |
| `get_service_capabilities` / `get_widget_catalog` / `get_quota_catalog` | 服务能力、26 个 Original 小组件目录、额度来源目录；不触发网络 |
| `get_media_capabilities` | 运行时探测 Linux MPRIS / macOS AppleScript；失败时各项均为 false |

## 安全约束

- Tauri capability 仅授予 `core:default`；不启用 `shell:allow-execute`、任意命令或文件系统插件。
- CSP 禁止远程脚本、对象嵌入与框架嵌套；前端没有外部字体、CDN 或分析请求。
- 歌词读取先规范化路径，再验证其位于用户配置的根目录内；符号链接不能越界。
- 待办最多 4096 条；本地状态 JSON 上限 1 MiB，超限时隔离原文件并恢复到默认状态，未来设置 schema 则保留原文件并拒绝启动。
- 更新只访问 HTTPS 的 `github.com` / `objects.githubusercontent.com`；资产名禁止路径穿越；发布元数据上限 1 MiB，下载流上限 512 MiB。只接受官方发布响应中的 SHA-256 摘要，IPC 提供的摘要仅能用于一致性比对，不能替代或覆盖官方摘要；校验通过后才提交暂存文件。
- 更新下载**不会执行任何文件**。自动安装未声明为可用；系统通知与自启动按平台能力矩阵声明。
- 服务 crate 的天气/邮件/在线歌词实现需宿主显式调用并提供传输或安全凭据存储；导入模块本身不联网、不读凭据。邮件正文和验证码不落盘，HTML 活跃内容会被移除。

## 测试

核心测试覆盖：设置迁移/校验、原子写入与备份、损坏/超限隔离、未来 schema 保留、导入导出、Unix 权限、待办 CRUD/数量上限/午夜边界、专注暂停/跨日统计、LRC 多时间戳/纯文本/偏移/路径越界、更新版本比较/URL 与文件名穿越/官方摘要约束/SHA-256、IPC 编解码/总截止时间/Unix socket 集成。

```bash
cd tauri
cargo test --workspace
cargo check --workspace
node --check ui/app.js
```

GUI 交互、Linux/macOS 打包、托盘行为和真实通知/自启动集成需要在对应桌面环境中另行验收；测试通过不代表未接入的系统能力已实现。

## 许可

本目录下的新增代码采用仓库根目录的 MIT 许可。第三方 Rust crate、系统 WebKit/GTK 与打包工具的许可不同，详见 [THIRD-PARTY.md](THIRD-PARTY.md) 与 `Cargo.lock`。
