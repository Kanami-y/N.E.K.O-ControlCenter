use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CapabilityStatus {
    Supported,
    Degraded,
    /// Code and UI contract exist, but availability depends on the injected
    /// platform runtime and must be read from `overlay.available`.
    BasedOnPlatform,
    /// The portable contract is implemented; this is not a claim that a
    /// particular machine currently has a usable OS integration.
    Implemented,
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Capability {
    pub id: String,
    pub label: String,
    pub status: CapabilityStatus,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapabilityReport {
    pub platform: String,
    pub arch: String,
    pub items: Vec<Capability>,
}

impl CapabilityReport {
    pub fn current() -> Self {
        use CapabilityStatus::{BasedOnPlatform, Degraded, Implemented, Supported, Unavailable};
        let items = vec![
            capability("settings", "设置与本地持久化", Supported, "原子 JSON 写入、自动备份、损坏文件隔离恢复"),
            capability("tray", "系统托盘", Supported, "Tauri 原生托盘菜单，可显示窗口或退出"),
            capability("single_instance", "单实例", Supported, "第二次启动会聚焦已有窗口"),
            capability("local_ipc", "本地 IPC", Supported, "Unix domain socket 校验同用户；Windows named pipe 的安全描述符由原生发布链负责；单帧请求响应；get_state 支持 legacy 只读回退"),
            capability("start_at_login", "开机自启", Degraded, "Linux/macOS 登录项已实现；Flatpak、只读或沙盒安装可能仍需系统设置手动添加"),
            capability("todos", "待办", Supported, "本地待办、到期日期、优先级与完成状态"),
            capability("focus", "专注计时", Supported, "单计时器子集：1–180 分钟、暂停/继续、跨本地午夜分日统计；不含多计时器、工作流、跳过与圈数"),
            capability("history", "本地历史", Supported, "待办、计时和设置变更历史；不是操作系统通知监听历史"),
            capability("lyrics_local", "本地歌词", Supported, "LRC/纯文本、多时间戳、同步偏移；仅读取已配置目录"),
            capability("lyrics_online", "在线歌词补全", Unavailable, "服务层已实现 LRCLIB/公开元数据查询，但当前应用界面尚未接入在线搜索，不伪造结果"),
            capability(
                "music_media",
                "系统媒体控制",
                if cfg!(unix) { Degraded } else { Unavailable },
                "Linux MPRIS / macOS AppleScript 适配器已实现，由 get_media_capabilities 运行时探测；没有可用播放器时返回不可用",
            ),
            capability(
                "notification_listen",
                "系统通知监听",
                if cfg!(target_os = "linux") { Degraded } else { Unavailable },
                "Linux 通过 D-Bus 监听新通知；macOS 不读取其他应用通知，能力保持不可用",
            ),
            capability("notification_rules", "通知规则", Degraded, "规则可保存，但需通知监听能力才能生效"),
            capability("notification_sound", "通知提醒音", Unavailable, "未打包音频资源或系统声音集成"),
            capability("device_reminders", "设备连接提醒", BasedOnPlatform, "仅在实际观察到蓝牙连接后提醒；macOS 不轮询系统蓝牙状态"),
            capability(
                "bluetooth_control",
                "蓝牙连接控制",
                if cfg!(target_os = "linux") { Supported } else { Unavailable },
                "Linux 适配器可请求连接；macOS 仅支持只读枚举，界面不提供连接按钮",
            ),
            capability("osd", "系统 OSD", BasedOnPlatform, "覆盖层契约已实现；实际可用性由 overlay.available 与平台适配器决定"),
            capability("island", "灵动岛与桌面嵌入", BasedOnPlatform, "设置与状态契约已实现；实际可用性由 overlay.available 与平台适配器决定；当前全屏检测不可用，hide_when_fullscreen 仅保存偏好"),
            capability("overlay", "跨平台覆盖层", Implemented, "统一 overlay 状态与可见性命令已实现；不伪造窗口或平台支持"),
            capability("plugins_builtin", "内置模块", Supported, "内置业务模块可按能力启停"),
            capability("plugins_native", "原生 DLL 插件", Unavailable, "Windows DLL 加载器不适用于 Linux/macOS"),
            capability("module_ready", "moduleReady", Unavailable, "Windows DLL 就绪信号在 Unix 为 N/A，不伪造 DLL 状态"),
            capability("module_errors", "moduleErrors", Unavailable, "Windows DLL 错误数组在 Unix 为 N/A；真实本地错误通过 IPC error.code 返回"),
            capability("software_update", "软件更新", Supported, "GitHub 官方发布检查；下载必须通过 SHA-256 后仅暂存，绝不自动执行"),
        ];
        Self {
            platform: std::env::consts::OS.into(),
            arch: std::env::consts::ARCH.into(),
            items,
        }
    }
}

fn capability(id: &str, label: &str, status: CapabilityStatus, detail: &str) -> Capability {
    Capability {
        id: id.into(),
        label: label.into(),
        status,
        detail: detail.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runtime_dependent_features_are_not_claimed_as_supported() {
        let report = CapabilityReport::current();
        for id in ["plugins_native", "module_ready"] {
            let item = report.items.iter().find(|item| item.id == id).unwrap();
            assert_eq!(item.status, CapabilityStatus::Unavailable);
        }
        let notification = report
            .items
            .iter()
            .find(|item| item.id == "notification_listen")
            .unwrap();
        assert_eq!(
            notification.status,
            if cfg!(target_os = "linux") {
                CapabilityStatus::Degraded
            } else {
                CapabilityStatus::Unavailable
            }
        );
        for id in ["island", "osd"] {
            let item = report.items.iter().find(|item| item.id == id).unwrap();
            assert_eq!(item.status, CapabilityStatus::BasedOnPlatform);
        }
        let overlay = report
            .items
            .iter()
            .find(|item| item.id == "overlay")
            .unwrap();
        assert_eq!(overlay.status, CapabilityStatus::Implemented);
        assert!(report
            .items
            .iter()
            .any(|item| item.id == "tray" && item.status == CapabilityStatus::Supported));
    }
}
