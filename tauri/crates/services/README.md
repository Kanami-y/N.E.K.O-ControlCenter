# Portable services

跨平台业务服务 crate；导入模块不会发起网络请求、读取凭据或启动系统监听。

## 能力与限制

| 模块 | 已实现 | 明确限制 / 宿主职责 |
| --- | --- | --- |
| `weather` | QQ、今日头条、Open-Meteo、MET Norway、Bright Sky、wttr.in、7Timer；固定 HTTPS allowlist；顺序故障转移；默认 120 秒来源冷却；10 分钟新鲜缓存；失败时返回 30 分钟内 stale 缓存 | 禁止重定向；拒绝用户信息、非 443 端口、片段和未知来源；响应最多 2 MiB。不伪造降水结束时间，不宣称所有来源精度一致 |
| `mail` | TLS IMAP `EXAMINE` + `UID SEARCH UNSEEN` + `UID FETCH ... BODY.PEEK[]`；HTML 清理、验证码提取、内存去重 | 每轮最多 20 个 UID；单行最多 96 KiB；完整命令响应最多 `48 KiB × 20 + 64 KiB`；单行读取最多 5 秒且受命令总 deadline 约束；单封消息 48 KiB，正文最多 16K 字符。凭据只从 `SecureCredentialStore` 读取；不设置 Seen、不持久化正文、不记录秘密 |
| `lyrics_online` | LRCLIB 与公开元数据搜索、LRC 解析、明确 `lyrics_not_found` | 禁止重定向；仅允许文档化 HTTPS 来源和路径；拒绝用户信息、非 443 端口、片段、HTTP；响应最多 1 MiB；不包含账号或私密接口 |
| `quota` | 10 个服务商能力目录、平台检测、安全存储引用校验 | Unix 上 `windows-local` 为 `UnsupportedPlatform`；其他来源初始 `Unknown`，不伪造实时在线状态或用量 |
| `notifications` | 黑白名单、作用域去重、暂停/恢复规则 | 默认 listener 不捕获操作系统事件；真实 OS 通知捕获需宿主实现 `PlatformNotificationListener`，能力标记为 `RequiresIntegration` |
| `widgets` | 26 个内置目录（不含 Plugin）、Original 风格、尺寸校验 | 单个布局最多 16 个；只提供目录和校验，不渲染组件、不生成演示数据 |

天气与歌词 HTTP 客户端均使用 `redirect::Policy::none()`；任何重定向响应都会作为错误处理，而不是跟随到未校验地址。

## 主要入口

- `WeatherService::fetch(&Location) -> Result<WeatherResult, AppError>`
- `MailService::poll(&MailAccount) -> Result<MailBatch, AppError>`
- `LyricsService::search(&TrackQuery)` / `fetch(id)` / `metadata(&TrackQuery)`
- `quota::catalog()` / `find_provider(id)` / `ProviderStatusReport::detect_platform`
- `widgets::catalog()` / `validate_layout`
- `service_capabilities()`：机器可读的 `Implemented` / `RequiresIntegration` / `UnsupportedPlatform` / `NotApplicable` 报告
- `atomic_write_json`：仅供**非敏感**缓存；禁止传入邮件正文、验证码或密钥

## 验证

```sh
cd tauri
cargo test -p neko-control-center-services --offline
cargo fmt -p neko-control-center-services -- --check
```
