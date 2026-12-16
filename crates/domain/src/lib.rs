//! 领域层：纯业务模型、状态机与领域规则。
//!
//! 硬性约束：不依赖 Tauri、SQLite、Chrome、网络或任何 I/O。

pub mod browser;
pub mod capability;
pub mod device;
pub mod error;
pub mod events;
pub mod extension;
pub mod port;
pub mod profile;
pub mod proxy;
pub mod session;
pub mod snapshot;
pub mod template;

pub use error::{DomainError, DomainResult};
