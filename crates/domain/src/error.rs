use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DomainError {
    #[error("invalid browser state transition: {from:?} --{event:?}-->")]
    InvalidTransition {
        from: crate::browser::BrowserState,
        event: crate::browser::BrowserEvent,
    },
    #[error("validation failed: {0}")]
    Validation(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("operation not supported: {0}")]
    Unsupported(String),
}

pub type DomainResult<T> = Result<T, DomainError>;
