//! 跨平台业务服务。模块导入不访问网络、不读取凭据、不启动系统监听。
pub mod autostart;
pub mod desktop;
pub mod lyrics_online;
pub mod mail;
pub mod notifications;
pub mod plugins;
pub mod quota;
pub mod recovery;
pub mod weather;
pub mod widgets;

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// 服务层统一错误；消息均为可直接展示的中文，不包含密钥或完整响应体。
#[derive(Debug, thiserror::Error)]
pub enum ServiceError {
    #[error("配置无效：{0}")]
    Configuration(String),
    #[error("服务暂不可用：{0}")]
    Unavailable(String),
    #[error("安全存储不可用：{0}")]
    Credentials(String),
    #[error("平台能力尚未接入：{0}")]
    UnsupportedPlatform(String),
    #[error("输入或响应无效：{0}")]
    InvalidData(String),
}

impl From<ServiceError> for neko_control_center_core::AppError {
    fn from(value: ServiceError) -> Self {
        let code = match value {
            ServiceError::Configuration(_) => "service_configuration",
            ServiceError::Unavailable(_) => "service_unavailable",
            ServiceError::Credentials(_) => "credentials_unavailable",
            ServiceError::UnsupportedPlatform(_) => "unsupported_platform",
            ServiceError::InvalidData(_) => "invalid_service_data",
        };
        Self::new(code, value.to_string())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CapabilityState {
    Implemented,
    RequiresIntegration,
    UnsupportedPlatform,
    NotApplicable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CapabilityItem {
    pub name: String,
    pub state: CapabilityState,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceCapabilities {
    pub version: &'static str,
    pub items: Vec<CapabilityItem>,
}

/// 如实区分「已实现服务逻辑」与「需要宿主接入的平台适配」。
pub fn service_capabilities() -> ServiceCapabilities {
    let mut items = vec![
        CapabilityItem {
            name: "weather.providers".into(),
            state: CapabilityState::Implemented,
            detail: "7 个天气来源、故障转移、10 分钟缓存与 30 分钟过期策略".into(),
        },
        CapabilityItem {
            name: "mail.imap".into(),
            state: CapabilityState::Implemented,
            detail: "TLS IMAP 只读拉取与验证码提取，需宿主提供安全凭据存储".into(),
        },
        CapabilityItem {
            name: "lyrics.online".into(),
            state: CapabilityState::Implemented,
            detail: "LRCLIB 歌词与公开元数据查询".into(),
        },
        CapabilityItem {
            name: "quota.catalog".into(),
            state: CapabilityState::Implemented,
            detail: "服务商能力目录与状态模型；不包含伪造的实时用量".into(),
        },
        CapabilityItem {
            name: "notifications.listener".into(),
            state: CapabilityState::RequiresIntegration,
            detail: "通知规则已实现，操作系统捕获需宿主适配 PlatformNotificationListener".into(),
        },
        CapabilityItem {
            name: "widgets.catalog".into(),
            state: CapabilityState::Implemented,
            detail: "26 个内置小组件目录，Original 风格，最多 16 个；渲染由宿主负责".into(),
        },
        CapabilityItem {
            name: "plugins.data".into(),
            state: CapabilityState::Implemented,
            detail: "数据插件 API v1：仅读取 manifest/state，不执行代码，最多 32 个插件".into(),
        },
        CapabilityItem {
            name: "autostart".into(),
            state: CapabilityState::Implemented,
            detail: "Linux Desktop Entry、macOS LaunchAgent 与 Windows HKCU Run 注册".into(),
        },
        CapabilityItem {
            name: "recovery.points".into(),
            state: CapabilityState::Implemented,
            detail: "设置与可选可执行文件的本地恢复点、原子回滚和回滚前备份".into(),
        },
        CapabilityItem {
            name: "desktop.system_metrics".into(),
            state: CapabilityState::RequiresIntegration,
            detail: "系统指标契约与校验已实现；Linux/macOS 采集由宿主适配 Provider".into(),
        },
        CapabilityItem {
            name: "desktop.bluetooth".into(),
            state: CapabilityState::RequiresIntegration,
            detail: "蓝牙设备契约与校验已实现；Linux/macOS 采集由宿主适配 Provider".into(),
        },
        CapabilityItem {
            name: "windows.local".into(),
            state: if cfg!(windows) {
                CapabilityState::RequiresIntegration
            } else {
                CapabilityState::UnsupportedPlatform
            },
            detail: "Windows 本地服务仅在 Windows 平台接入".into(),
        },
    ];
    if cfg!(unix) {
        items.push(CapabilityItem {
            name: "unix.local".into(),
            state: CapabilityState::NotApplicable,
            detail: "Unix 系统能力需由对应桌面宿主提供".into(),
        });
    }
    ServiceCapabilities {
        version: env!("CARGO_PKG_VERSION"),
        items,
    }
}

/// 默认缓存根目录，仅计算路径，不创建目录。
pub fn cache_directory(application: &str) -> Option<PathBuf> {
    if application.is_empty()
        || !application
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
    {
        return None;
    }
    dirs::cache_dir().map(|root| root.join(application).join("services"))
}

/// 原子写入非敏感缓存；临时文件与目标必须位于同一目录。
/// 调用方不得传入邮件正文、密钥或其他秘密。
pub fn atomic_write_json(
    path: &Path,
    value: &serde_json::Value,
) -> Result<(), neko_control_center_core::AppError> {
    let bytes = serde_json::to_vec(value)?;
    atomic_write_bytes(path, &bytes, 0o600)
}

/// 在同目录临时文件中完整写入并 sync 后原子替换目标。
/// `unix_mode` 仅用于需要用户私有权限的配置；Windows 使用继承的 ACL。
pub(crate) fn atomic_write_bytes(
    path: &Path,
    bytes: &[u8],
    unix_mode: u32,
) -> Result<(), neko_control_center_core::AppError> {
    use std::io::Write;

    let parent = path
        .parent()
        .ok_or_else(|| ServiceError::Configuration("目标路径缺少父目录".into()))?;
    std::fs::create_dir_all(parent)?;
    let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        temporary
            .as_file()
            .set_permissions(std::fs::Permissions::from_mode(unix_mode))?;
    }
    #[cfg(not(unix))]
    let _ = unix_mode;
    temporary.write_all(bytes)?;
    temporary.as_file().sync_all()?;
    temporary
        .persist(path)
        .map_err(|e| neko_control_center_core::AppError::io(format!("原子写入失败：{e}")))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(unix_mode))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn capability_report_is_truthful() {
        let report = service_capabilities();
        assert_eq!(report.version, "5.4.0");
        assert!(report
            .items
            .iter()
            .any(|item| item.name == "notifications.listener"
                && item.state == CapabilityState::RequiresIntegration));
        assert!(report
            .items
            .iter()
            .any(|item| item.name == "mail.imap" && item.state == CapabilityState::Implemented));
    }
    #[test]
    fn cache_path_validates_application_and_atomic_write_works() {
        assert!(cache_directory("../escape").is_none());
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cache/value.json");
        atomic_write_json(&path, &serde_json::json!({"cached": true})).unwrap();
        let value: serde_json::Value =
            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(value["cached"], true);
    }
}
