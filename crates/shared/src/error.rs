//! 通用错误模型。协议级错误码定义在 `mview-contracts`（单一来源）。

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// 跨层传递的基础错误。`code` 使用命名空间化的大写下划线字符串，
/// 与 `mview-contracts::ErrorCode` 对应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Error)]
#[error("[{code}] {message}")]
pub struct AppError {
    pub code: String,
    pub message: String,
    #[serde(default)]
    pub retryable: bool,
}

impl AppError {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            retryable: false,
        }
    }

    pub fn retryable(mut self, retryable: bool) -> Self {
        self.retryable = retryable;
        self
    }
}

pub type AppResult<T> = Result<T, AppError>;
