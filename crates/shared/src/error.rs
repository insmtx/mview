//! 通用错误模型。协议级错误码定义在 `mview-contracts`（单一来源）。

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// 跨层传递的基础错误。`code` 使用命名空间化的大写下划线字符串，
/// 与 `mview-contracts::ErrorCode` 对应。`message` 面向用户且必须已脱敏。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Error)]
#[error("[{code}] {message}")]
pub struct AppError {
    pub code: String,
    pub message: String,
    #[serde(default)]
    pub retryable: bool,
    /// 非敏感上下文（不得包含 Cookie/令牌/密码等敏感数据）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<serde_json::Value>,
}

impl AppError {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            retryable: false,
            details: None,
        }
    }

    pub fn retryable(mut self, retryable: bool) -> Self {
        self.retryable = retryable;
        self
    }

    pub fn with_details(mut self, details: serde_json::Value) -> Self {
        self.details = Some(details);
        self
    }

    pub fn validation(message: impl Into<String>) -> Self {
        Self::new("VALIDATION_INVALID", message)
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new("VALIDATION_NOT_FOUND", message)
    }

    pub fn conflict(message: impl Into<String>) -> Self {
        Self::new("VALIDATION_CONFLICT", message)
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::new("INTERNAL", message)
    }
}

pub type AppResult<T> = Result<T, AppError>;
