use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CapabilityStatus {
    Supported,
    Degraded,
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
        use CapabilityStatus::{Degraded, Supported, Unavailable};
        let items = vec![
            capability("settings", "设置与本地持久化", Supported, "原子 JSON 写入、自动备份、损坏文件隔离恢复"),
            capability("tray", "系统托盘", Supported, "Tauri 原生托盘菜单，可显示窗口或退出"),
            capability("single_instance", "单实例", Supported, "第二次启动会聚焦已有窗口"),
            capability("local_ipc", "本地 IPC", Supported, "Unix domain socket；0600、同 UID、单帧请求响应"),
            capability("start_at_login", "开机自启", Degraded, "设置会保存，但不会声称已注册到系统登录项；请使用系统设置手动添加"),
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
            capability("notification_listen", "系统通知监听", Unavailable, "Linux/macOS 未实现系统通知捕获，不显示虚假监听开关"),
            capability("notification_rules", "通知规则", Degraded, "规则可保存，但需通知监听能力才能生效"),
            capability("notification_sound", "通知提醒音", Unavailable, "未打包音频资源或系统声音集成"),
            capability("device_reminders", "设备连接提醒", Unavailable, "依赖平台设备与蓝牙 API，当前不可用"),
            capability("osd", "系统 OSD", Unavailable, "依赖平台覆盖层与媒体状态，当前不可用"),
            capability("island", "灵动岛与桌面嵌入", Unavailable, "Windows 专用组件，不伪装为跨平台功能"),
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
    fn windows_only_features_are_not_claimed_as_supported() {
        let report = CapabilityReport::current();
        for id in [
            "island",
            "notification_listen",
            "plugins_native",
            "module_ready",
        ] {
            let item = report.items.iter().find(|item| item.id == id).unwrap();
            assert_eq!(item.status, CapabilityStatus::Unavailable);
        }
        assert!(report
            .items
            .iter()
            .any(|item| item.id == "tray" && item.status == CapabilityStatus::Supported));
    }
}
