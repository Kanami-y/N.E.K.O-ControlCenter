//! Errors that are safe to show to the user.
//!
//! Provider errors are deliberately not retained as sources or formatted into
//! these messages. A D-Bus/AppleScript error can contain paths, track metadata,
//! or signed artwork URLs; none of that belongs in logs or the UI.

use thiserror::Error;

#[derive(Clone, Debug, Eq, Error, PartialEq)]
pub enum MediaError {
    #[error("当前平台不支持此媒体操作。")]
    UnsupportedPlatform,
    #[error("此媒体操作不可用。")]
    Unsupported,
    #[error("未找到正在运行的媒体播放器。")]
    NoCurrentSource,
    #[error("无法连接媒体服务，请检查用户会话总线是否可用。")]
    Unavailable,
    #[error("媒体服务响应超时，请稍后重试。")]
    Timeout,
    #[error("播放器拒绝了此媒体操作。")]
    NotControllable,
    #[error("媒体播放器返回了无效数据。")]
    Protocol,
    #[error("播放位置无效。")]
    InvalidPosition,
    #[error("媒体来源标识无效。")]
    InvalidSourceId,
    #[error("封面链接不安全。")]
    UnsafeCoverUrl,
    #[error("封面图片过大。")]
    CoverTooLarge,
    #[error("媒体事件队列正忙，请稍后重试。")]
    Busy,
    #[error("此应用不支持公共媒体控制接口。")]
    UnsupportedApplication,
    #[error("浏览器媒体适配器尚未连接。")]
    BrowserNotAttached,
}

impl MediaError {
    /// Stable, non-sensitive code for IPC callers. User-facing text comes from
    /// [`Display`](std::fmt::Display), never from this code.
    pub const fn code(&self) -> &'static str {
        match self {
            Self::UnsupportedPlatform => "unsupported_platform",
            Self::Unsupported => "unsupported",
            Self::NoCurrentSource => "no_current_source",
            Self::Unavailable => "unavailable",
            Self::Timeout => "timeout",
            Self::NotControllable => "not_controllable",
            Self::Protocol => "protocol",
            Self::InvalidPosition => "invalid_position",
            Self::InvalidSourceId => "invalid_source_id",
            Self::UnsafeCoverUrl => "unsafe_cover_url",
            Self::CoverTooLarge => "cover_too_large",
            Self::Busy => "busy",
            Self::UnsupportedApplication => "unsupported_application",
            Self::BrowserNotAttached => "browser_not_attached",
        }
    }
}

pub type MediaResult<T> = Result<T, MediaError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_error_has_chinese_user_text_and_a_stable_code() {
        let errors = [
            MediaError::UnsupportedPlatform,
            MediaError::Unsupported,
            MediaError::NoCurrentSource,
            MediaError::Unavailable,
            MediaError::Timeout,
            MediaError::NotControllable,
            MediaError::Protocol,
            MediaError::InvalidPosition,
            MediaError::InvalidSourceId,
            MediaError::UnsafeCoverUrl,
            MediaError::CoverTooLarge,
            MediaError::Busy,
            MediaError::UnsupportedApplication,
            MediaError::BrowserNotAttached,
        ];
        for error in errors {
            assert!(error
                .to_string()
                .chars()
                .any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c)));
            assert!(!error.code().is_empty());
            assert!(std::error::Error::source(&error).is_none());
        }
    }
}
