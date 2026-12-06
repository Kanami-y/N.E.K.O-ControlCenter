<div align="center">

# 灵犀计划•部分•灵动岛N.E.K.O 控制中心

**把音乐、专注和日常提醒，留在桌面上的一座小岛。**

Windows 10 / 11 · x64 · 原生桌面应用

[下载正式版](https://github.com/Kanami-y/N.E.K.O-ControlCenter/releases/latest) · [更新日志](release-notes/N.E.K.O-5.4.0-Notes.md) · [反馈问题](https://github.com/Kanami-y/N.E.K.O-ControlCenter/issues)

</div>

## 5.0，全新的控制中心

音乐、日历、用机时长、专注与待办，放在同一张概览里。卡片视图方便一眼查看，滚动视图让内容逐页展开；你可以选择组件、调整排列、拖动边角改变大小，也可以增删滚动页。

控制中心采用固定窗口、Google Sans Flex 与 Noto Sans SC、柔和的连续曲线边角与分层阴影。导航按工作台、工具、全局分组；窄屏收起文字并保留可访问名称与提示，手机宽度的底栏只保留概览、待办、专注和更多。设置页保留左侧分类与右侧单滚动页，长页提供页内锚点；材质、交互与光效分组独立。明暗外观、背景和动效有各自的设置；动态取色 **Beta** 默认关闭，开启后使用低饱和的浅彩色。

**V5.0 已正式发布。** 5.0 统一了控制中心与桌面组件，并让概览、滚动视图和信息组件可以直接设置。首个 N.E.K.O 分支说明见 [N.E.K.O 5.4.0](release-notes/N.E.K.O-5.4.0-Notes.md)。

## 岛上与桌面上

| 功能 | 可以做什么 |
| --- | --- |
| **音乐与歌词** | 查看歌曲、封面、原文和翻译，播放暂停、切歌与调节进度。概览音乐卡使用磨砂封面背景；音乐岛的音量图标支持悬停提示与滚轮调节。具体控制能力取决于播放器接口。 |
| **专注与计时** | 番茄钟、倒计时、秒表与多阶段流程，支持暂停、恢复及多项目。岛体可显示进行中的计时。 |
| **待办与提醒** | 新建、编辑、完成和撤销待办，设置日期与时间提醒，也可快速记下一件小事。 |
| **设备与通知** | 设备连接、电量不足、验证码和天气提醒进入岛体。微信提醒默认关闭，阅读警告至少 10 秒并确认后，才按任务栏闪烁显示「微信有新消息」，不读取正文；飞书、钉钉显示 Windows 通知正文。企业微信保留“有新消息”提示。 |
| **桌面组件** | 时钟、日历、待办、专注、音乐、天气、便签、无线设备电量、日程倒计时、用机时长等，可独立放置和配置。 |
| **插件积木** | 添加自己的本地插件，把文字、数值、进度等内容接到灵动岛、概览和桌面。 |

音乐位于概览卡片中。各项提醒、光效、动态取色与动效按设置启用，界面不会要求你同时使用所有功能。

## 下载与开始使用

从 [最新正式版](https://github.com/Kanami-y/N.E.K.O-ControlCenter/releases/latest) 下载 N.E.K.O 控制中心。使用旧版的用户请升级到 5.2.5 或更新版本；如果应用内更新不可用，请下载完整安装包。

| 文件 | 用途 |
| --- | --- |
| `NekoControlCenter-<版本>-Setup.exe` | 安装版，提供安装向导、开始菜单和卸载入口。 |
| `NekoControlCenter-<版本>-Portable.7z` | 便携版，用支持 7z 的工具完整解压到可写目录后运行 `NekoControlCenter.exe`。 |
| `NekoControlCenter-<版本>-Source.zip` | 对应发行版本的源码与资源。 |
| `NekoControlCenter-<版本>-SHA256.txt` | 下载文件的 SHA-256 校验清单。 |


1. 安装，或把便携包完整解压；不要在压缩包内直接运行 EXE。
2. 启动 `NekoControlCenter.exe`，从系统托盘打开控制中心。
3. 打开播放器并播放音乐，或直接开始专注、记录待办、选择桌面组件。
4. 进入设置，按需要调整灵动岛、外观、提醒与更新通道。

运行发行包不需要安装 Rust、Go、Python 或 .NET。请保留程序旁的 DLL、资源、字体和更新助手，不要只复制一个 EXE。关闭控制中心后，灵动岛和桌面组件可以继续运行；完全退出 N.E.K.O 控制中心后不再提供提醒。

<details>
<summary>控制中心与桌面组件如何运行？</summary>

新运行包只有一个控制中心 `NekoControlCenter.Center.exe`。桌面组件通过 C ABI 加载 `dotisle_desktop.dll`，与控制中心位于同一进程；旧设置程序及旧设置 DLL 已删除。添加桌面组件后，关闭控制中心窗口会隐藏窗口并保留组件；完全退出 N.E.K.O 控制中心时一起退出。普通使用只需启动 `NekoControlCenter.exe`。

</details>

## Linux / macOS（跨平台预览）

跨平台版本在 `feat/cross-platform-tauri` 分支开发，使用 Tauri 2 与静态前端，并放在独立的 `tauri/` Cargo workspace 中。现有 Windows 程序、`windows-release.yml`、Rust workspace、DLL 模块和 Windows 更新流程保持不变。

| 平台 | 原生 CI 环境 | 预览包 |
| --- | --- | --- |
| Linux x86_64 | `ubuntu-22.04` | `.deb`、`.AppImage` |
| Linux arm64 | `ubuntu-24.04-arm` | `.deb`、`.AppImage` |
| macOS arm64 | `macos-15` | `.app`、`.dmg`（ad-hoc 签名） |

跨平台版提供控制中心、灵动岛、26 类桌面组件目录（25 类真实渲染，用机时长为配置预览）、待办/专注/提醒、系统通知投递、OSD、蓝牙、电池、开机自启、本地数据插件、更新暂存与恢复点回滚。Wayland 前台/锁定键、Flatpak 宿主自启、macOS 读取其他应用通知和 Unix 加载 Windows DLL 等仍按平台限制降级或不可用。Linux/macOS 预览产物由 [跨平台构建工作流](.github/workflows/cross-platform.yml) 上传为 Actions artifacts，不代表已经正式发布。

架构、能力矩阵、数据目录、IPC、构建打包、签名校验与回滚说明见 [跨平台文档](docs/CROSS-PLATFORM.md)。

跨平台预览的安全边界：IPC 单连接总 deadline 为 15 秒、最多同时处理 32 个连接；待办最多 4096 条、本地状态 JSON 上限 1 MiB。更新只信任官方发布响应中的 SHA-256，校验后仅暂存，不自动执行或安装。

## 正式版与测试版更新

在 **控制中心 → 设置 → 关于与更新** 中检查更新和切换通道：

- **正式版**：默认通道，接收正式发行版本。
- **测试版**：体验包括 RC 在内的预发行版本，适合愿意反馈问题的用户。

下载和校验完成后按界面提示安装。内部模块更新带摘要校验、替换和失败回滚；只有明确选择兼容升级时才生成旧版本更新器使用的 `LyricIsland-*` 兼容包。

手动换包前先退出旧版本，备份原数据目录。需要迁移时，将旧版 `Data` 复制到新目录；不要让两个版本同时写同一份数据。测试版配置是否适合退回旧版，需按具体版本确认，建议单独保留备份。

## 写一块自己的插件

从侧栏进入 **插件**，选择包含 `manifest.json` 的本地文件夹，即可连接一个插件。清单决定它出现在灵动岛、概览还是桌面；`state.json` 提供实时内容。安装后可以启用、停用、移除，或把对应卡片加到概览与桌面。

API v1 提供四种基本积木：`text`、`metric`、`progress`、`divider`，支持通过字段路径绑定 JSON 数据。你可以用自己熟悉的语言更新数据文件，N.E.K.O 控制中心定期读取并刷新展示。

- [插件开发文档](docs/PLUGIN-DEVELOPMENT.md)：格式、限制、安装方法与三端展示。
- [Hello 示例](examples/plugins/hello)：清单、示例数据与 Python 数据生产者。
- [模块开发说明](docs/CORE-MODULES.md)：面向内部原生模块开发，与数据插件分开说明。

当前插件是本地数据驱动展示。数据生产者由用户独立运行，N.E.K.O 控制中心不会自动执行插件内的脚本或 DLL。

## 使用范围

- **音乐**：连接和控制能力取决于播放器、版本与媒体接口。网易云相关说明见 [连接与进度文档](NETEASE-SEEKFIX.md)。
- **消息提示**：部分客户端只改变托盘红点，没有任务栏闪烁或系统通知，可能无法触发。四个聊天客户端的所有版本组合尚未逐一实测。
- **设备电量**：需要 Windows 或设备提供可读取的电量数据；读不到时不会虚构百分比。
- **天气**：填写城市并联网后获取，降水开始和结束时间属于预报，受数据覆盖与更新影响。
- **用机时长**：记录 N.E.K.O 控制中心运行期间的活跃使用，不补算其未运行时的 Windows 历史记录。
- **材质与性能**：云母、模糊和实际流畅度受 Windows 版本、显卡、DPI 与系统合成影响。5.0 不承诺所有设备稳定 120Hz。

## 源码与构建

灵动岛与桌面组件使用 Rust / Win32 / Vello Hybrid / wgpu，新的控制中心使用 Go / MyGo / Direct3D，运行时不依赖 WebView。歌词、音乐、通知、计时、组件等功能通过独立原生模块提供。

推荐使用仓库的 [Windows Release 工作流](.github/workflows/windows-release.yml)。它会核对版本和许可，构建 Rust 程序、服务 DLL 与 Go 控制中心，运行全量回归、界面及模块更新回滚验收，最后生成安装版、便携版、OTA 和源码包。

本地构建请使用 [tools/li-cargo.ps1](tools/li-cargo.ps1)，控制中心依赖与工具链版本以 [go.mod](Go/settings-center/go.mod) 为准。打包入口为 [build/package_release.py](build/package_release.py)，前置检查见 [build/package_preflight.py](build/package_preflight.py)。自动检查范围不等于所有播放器、硬件和真实桌面操作均已验收。

## 使用免责声明

正常启动前须阅读[免责声明与数据说明](docs/DISCLAIMER.md)，滚动至文末后才能同意；不同意则退出。同意记录仅保存在本机，同意一次后软件升级及文案变更不重复弹出。

## 许可与反馈

项目采用 [MIT 许可](LICENSE)。本项目基于 DotIsle 的 MIT 二次开发，保留原始版权与第三方声明；第三方与字体声明见 [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md)、[FONT-NOTICE.md](FONT-NOTICE.md) 和 [licenses](licenses/)。发行包保留相关许可原文。

在 [Issues](https://github.com/Kanami-y/N.E.K.O-ControlCenter/issues) 反馈时，请附 N.E.K.O 版本、Windows 版本、播放器或设备版本、复现步骤和截图。分享日志前移除个人信息。
