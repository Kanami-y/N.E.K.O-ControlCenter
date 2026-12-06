use serde::{Deserialize, Serialize};
use std::io::{self, ErrorKind};

/// Stable machine-readable error codes are part of the IPC contract.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppError {
    pub code: String,
    pub message: String,
}

impl AppError {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }

    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new("invalid_input", message)
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new("not_found", message)
    }

    pub fn io(message: impl Into<String>) -> Self {
        Self::new("io_error", message)
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::new("internal_error", message)
    }
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for AppError {}

impl From<io::Error> for AppError {
    fn from(value: io::Error) -> Self {
        let message = match value.kind() {
            ErrorKind::NotFound => "文件或目录不存在",
            ErrorKind::PermissionDenied => "文件或目录权限不足",
            ErrorKind::AlreadyExists => "目标已存在",
            ErrorKind::WouldBlock | ErrorKind::TimedOut => "操作超时，请稍后重试",
            ErrorKind::InvalidData | ErrorKind::InvalidInput => "文件或数据格式无效",
            ErrorKind::Unsupported => "当前平台不支持此操作",
            _ => "文件或系统操作失败",
        };
        Self::io(message)
    }
}

impl From<serde_json::Error> for AppError {
    fn from(value: serde_json::Error) -> Self {
        Self::invalid(format!(
            "JSON 数据无效（第 {} 行，第 {} 列）",
            value.line(),
            value.column()
        ))
    }
}

impl From<reqwest::Error> for AppError {
    fn from(value: reqwest::Error) -> Self {
        let message = if value.is_timeout() {
            "网络请求超时"
        } else if value.is_connect() {
            "无法连接服务，请检查网络"
        } else {
            "网络请求失败"
        };
        Self::new("network_error", message)
    }
}

pub type AppResult<T> = Result<T, AppError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversion_errors_do_not_echo_paths_or_json_values() {
        let io = AppError::from(io::Error::new(
            io::ErrorKind::InvalidData,
            "/home/private-user/secret.json token=private",
        ));
        assert!(!io.message.contains("private"));
        let json = AppError::from(
            serde_json::from_str::<serde_json::Value>("\"unterminated-private-token").unwrap_err(),
        );
        assert!(!json.message.contains("private"));
        assert!(json.message.contains("JSON"));
    }
}
