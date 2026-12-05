# N.E.K.O 控制中心打包链

更新于 2026-12-05。当前包只使用 Go 控制中心，桌面组件由 `dotisle_desktop.dll` 嵌入同一进程。原先要求旧设置 EXE 和 DLL 的输入清单已作废。

## 输入与门禁

- Rust：`NekoControlCenter.exe`、`NekoControlCenter.Setup.exe`、`NekoControlCenter.Updater.exe`、`NekoControlCenter.Center.exe`，以及 `package_preflight.py::MODULE_DLLS` 中列出的 15 个模块 DLL。旧文件名输入仅用于兼容既有构建。
- Go：`NekoControlCenter.Center.exe`，必须以 `-H=windowsgui` 构建，且与仓库内存在的 Go 构建哈希一致。
- 资源：Assets、ShaderCache/Hybrid29、licenses、SQLite DLL、Inno Setup 编译器、安装脚本和随包文档。
- 发布说明须先复制到全新的输出目录；不能覆盖已经存在的运行目录。
- 新运行包禁止出现 `LyricIsland.Settings.exe` 和 `dotisle_settings.dll`。

当前构建命令见 [BUILDING.md](../docs/BUILDING.md)，架构见 [UNIFIED-CONTROL-CENTER.md](../docs/UNIFIED-CONTROL-CENTER.md)，与 N.E.K.O 主程序的接入边界见 [NEKO-INTEGRATION.md](../docs/NEKO-INTEGRATION.md)。

## 验收

`build/verify_packaged_ui.py` 运行包内 Center 的生产视图截图，然后通过真实命名管道检查一个 Center 加载桌面 DLL、组件添加/缩放/删除、控制中心重新唤起、布局持久化和退出重启。

其他门禁包括源码策略、Go 与 Rust 测试、计时器集成、模块加载、安装器/便携包和 SHA256 清单。截图生成后仍需人工查看；报告成功不能替代外观检查。

## 发布附件

Action 保留完整验收证据作为工作流产物。GitHub Release 默认提供 `NekoControlCenter-<版本>` 安装版、便携包、源码包、OTA ZIP 和校验文件。只有显式启用 `legacy_compat` 或传入 `--legacy-compat` 时，才额外生成旧 `LyricIsland-<版本>` OTA 附件。组件清单默认命名为 `NekoControlCenter-<版本>-Modules.json`，组件包仅用于内部构建与验收，不上传到 Release。`prepare_public_release.py --gitee-output` 另外生成 OTA ZIP 和校验文件的 Gitee 镜像目录；镜像与 GitHub 使用同一份文件时，字节必须一致。

创建 Release 后默认保留草稿，先进行测试。GitHub 和 Gitee 当前只保留最新正式版 Release。先核对 GitHub 新附件可下载，再轮换 Gitee 附件；脚本不会上传、删除或公开 Gitee 附件。

默认发布包不得携带旧品牌文件名。3.5.x 旧更新器如需跨版本升级，应通过显式兼容通道验证旧设置文件要求；没有完成跨版本验收前，不应把兼容包作为默认更新源。
