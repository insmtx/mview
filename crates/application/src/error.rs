use mview_domain::{DomainError, DomainResult};
use mview_shared::error::AppError;
pub use mview_shared::error::AppResult;

/// 将领域错误映射为带错误码的协议错误（错误码字符串与 contracts 对齐）。
pub fn to_app_error(err: DomainError) -> AppError {
    match err {
        DomainError::Validation(msg) => AppError::new("VALIDATION_INVALID", msg),
        DomainError::NotFound(msg) => AppError::new("VALIDATION_NOT_FOUND", msg),
        DomainError::Conflict(msg) => AppError::new("VALIDATION_CONFLICT", msg),
        DomainError::Unsupported(msg) => AppError::new("UNSUPPORTED", msg),
        DomainError::InvalidTransition { .. } => {
            AppError::new("RUNTIME_STATE_INVALID", err.to_string())
        }
    }
}

pub fn map_domain<T>(result: DomainResult<T>) -> AppResult<T> {
    result.map_err(to_app_error)
}
