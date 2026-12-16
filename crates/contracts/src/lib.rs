//! 前后端/中继共享契约（单一来源）。
//!
//! 本 crate 只包含 DTO 与协议模型，不含业务逻辑。

pub mod commands;
pub mod envelope;
pub mod error_codes;
pub mod events;
pub mod methods;

pub use envelope::{Envelope, EnvelopeType, ProtocolError};
pub use error_codes::ErrorCode;
pub use events::RuntimeEvent;
pub use methods::{EventName, MethodName};
