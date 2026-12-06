//! 服务商能力目录与状态契约。只描述已实现能力，不探测或伪造在线状态。
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProviderKind {
    ApiKey,
    Relay,
    Cloud,
    Custom,
    WindowsLocal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProviderStatus {
    /// 尚未检查，不能解释为可用。
    Unknown,
    Available,
    Unavailable,
    NeedsConfiguration,
    UnsupportedPlatform,
    RateLimited,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderCapabilities {
    pub text_chat: bool,
    pub vision: bool,
    pub streaming: bool,
    pub tool_calls: bool,
    pub model_listing: bool,
    pub usage_query: bool,
    /// 凭据是否由安全存储托管，目录本身不保存密钥。
    pub managed_credentials: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderDefinition {
    pub id: &'static str,
    pub name: &'static str,
    pub kind: ProviderKind,
    pub platform: &'static str,
    pub capabilities: ProviderCapabilities,
}

pub const PROVIDERS: &[ProviderDefinition] = &[
    ProviderDefinition {
        id: "openai",
        name: "OpenAI 兼容接口",
        kind: ProviderKind::ApiKey,
        platform: "all",
        capabilities: ProviderCapabilities {
            text_chat: true,
            vision: true,
            streaming: true,
            tool_calls: true,
            model_listing: true,
            usage_query: false,
            managed_credentials: true,
        },
    },
    ProviderDefinition {
        id: "anthropic",
        name: "Anthropic 兼容接口",
        kind: ProviderKind::ApiKey,
        platform: "all",
        capabilities: ProviderCapabilities {
            text_chat: true,
            vision: true,
            streaming: true,
            tool_calls: true,
            model_listing: true,
            usage_query: false,
            managed_credentials: true,
        },
    },
    ProviderDefinition {
        id: "gemini",
        name: "Gemini 兼容接口",
        kind: ProviderKind::ApiKey,
        platform: "all",
        capabilities: ProviderCapabilities {
            text_chat: true,
            vision: true,
            streaming: true,
            tool_calls: true,
            model_listing: true,
            usage_query: false,
            managed_credentials: true,
        },
    },
    ProviderDefinition {
        id: "deepseek",
        name: "DeepSeek",
        kind: ProviderKind::ApiKey,
        platform: "all",
        capabilities: ProviderCapabilities {
            text_chat: true,
            vision: false,
            streaming: true,
            tool_calls: true,
            model_listing: true,
            usage_query: false,
            managed_credentials: true,
        },
    },
    ProviderDefinition {
        id: "openrouter",
        name: "OpenRouter",
        kind: ProviderKind::Relay,
        platform: "all",
        capabilities: ProviderCapabilities {
            text_chat: true,
            vision: true,
            streaming: true,
            tool_calls: true,
            model_listing: true,
            usage_query: false,
            managed_credentials: true,
        },
    },
    ProviderDefinition {
        id: "custom-relay",
        name: "自定义中继",
        kind: ProviderKind::Relay,
        platform: "all",
        capabilities: ProviderCapabilities {
            text_chat: true,
            vision: false,
            streaming: false,
            tool_calls: false,
            model_listing: false,
            usage_query: false,
            managed_credentials: true,
        },
    },
    ProviderDefinition {
        id: "webdav",
        name: "WebDAV 云存储",
        kind: ProviderKind::Cloud,
        platform: "all",
        capabilities: ProviderCapabilities {
            text_chat: false,
            vision: false,
            streaming: false,
            tool_calls: false,
            model_listing: false,
            usage_query: false,
            managed_credentials: true,
        },
    },
    ProviderDefinition {
        id: "s3",
        name: "S3 云存储",
        kind: ProviderKind::Cloud,
        platform: "all",
        capabilities: ProviderCapabilities {
            text_chat: false,
            vision: false,
            streaming: false,
            tool_calls: false,
            model_listing: false,
            usage_query: false,
            managed_credentials: true,
        },
    },
    ProviderDefinition {
        id: "custom-endpoint",
        name: "自定义服务",
        kind: ProviderKind::Custom,
        platform: "all",
        capabilities: ProviderCapabilities {
            text_chat: true,
            vision: false,
            streaming: false,
            tool_calls: false,
            model_listing: false,
            usage_query: false,
            managed_credentials: true,
        },
    },
    ProviderDefinition {
        id: "windows-local",
        name: "Windows 本地服务",
        kind: ProviderKind::WindowsLocal,
        platform: "windows",
        capabilities: ProviderCapabilities {
            text_chat: false,
            vision: false,
            streaming: false,
            tool_calls: false,
            model_listing: false,
            usage_query: false,
            managed_credentials: false,
        },
    },
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderStatusReport {
    pub provider_id: String,
    pub status: ProviderStatus,
    pub message: String,
    /// 不保存密钥，只保存调用方安全存储中的引用。
    pub credential_reference: Option<String>,
    pub checked_at: Option<chrono::DateTime<chrono::Utc>>,
}

impl ProviderStatusReport {
    pub fn unknown(provider_id: impl Into<String>) -> Self {
        Self {
            provider_id: provider_id.into(),
            status: ProviderStatus::Unknown,
            message: "尚未检查服务状态".into(),
            credential_reference: None,
            checked_at: None,
        }
    }
    /// 目录声明不等于实测可用；没有检测证据时保持 Unknown。
    pub fn detect_platform(definition: &ProviderDefinition) -> ProviderStatusReport {
        if definition.platform == "windows" && !cfg!(windows) {
            Self {
                provider_id: definition.id.into(),
                status: ProviderStatus::UnsupportedPlatform,
                message: "Windows 本地服务在 Unix 平台不可用".into(),
                credential_reference: None,
                checked_at: None,
            }
        } else {
            Self::unknown(definition.id)
        }
    }
}

pub fn catalog() -> &'static [ProviderDefinition] {
    PROVIDERS
}
pub fn find_provider(id: &str) -> Option<&'static ProviderDefinition> {
    PROVIDERS.iter().find(|provider| provider.id == id)
}

/// 密钥只以不透明安全存储 ID 接收；拒绝把原始密钥误当成引用。
pub fn validate_credential_reference(
    reference: &str,
) -> Result<(), neko_control_center_core::AppError> {
    let valid_shape = reference.len() <= 128
        && !reference.trim().is_empty()
        && reference
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':'));
    let obvious_secret =
        reference.to_ascii_lowercase().starts_with("sk-") || reference.starts_with("keyring:sk-");
    if !valid_shape || obvious_secret {
        return Err(neko_control_center_core::AppError::invalid(
            "安全存储引用格式无效",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalog_ids_are_unique_and_have_explicit_capabilities() {
        let mut ids = std::collections::HashSet::new();
        for provider in catalog() {
            assert!(ids.insert(provider.id));
            assert!(!provider.name.is_empty());
        }
    }
    #[test]
    fn windows_local_is_unsupported_on_unix() {
        let provider = find_provider("windows-local").unwrap();
        let report = ProviderStatusReport::detect_platform(provider);
        if cfg!(unix) {
            assert_eq!(report.status, ProviderStatus::UnsupportedPlatform);
            assert!(report.message.contains("Unix"));
        }
    }
    #[test]
    fn catalog_never_implies_live_availability() {
        for provider in catalog() {
            assert_eq!(
                ProviderStatusReport::detect_platform(provider).status,
                if cfg!(unix) && provider.kind == ProviderKind::WindowsLocal {
                    ProviderStatus::UnsupportedPlatform
                } else {
                    ProviderStatus::Unknown
                }
            );
        }
    }
    #[test]
    fn cloud_providers_do_not_claim_chat_or_secret_storage_inline() {
        for provider in PROVIDERS.iter().filter(|p| p.kind == ProviderKind::Cloud) {
            assert!(!provider.capabilities.text_chat);
            assert!(provider.capabilities.managed_credentials);
        }
    }
    #[test]
    fn credential_reference_rejects_secret_like_values() {
        assert!(validate_credential_reference("keyring:mail-user").is_ok());
        for bad in ["", "sk-raw-secret", "带空格的 密钥", "line\nbreak"] {
            assert!(validate_credential_reference(bad).is_err());
        }
    }
    #[test]
    fn serialization_uses_stable_machine_values() {
        let value = serde_json::to_value(ProviderStatusReport::unknown("openai")).unwrap();
        assert_eq!(value["status"], "unknown");
        assert!(value["credentialReference"].is_null());
    }
}
