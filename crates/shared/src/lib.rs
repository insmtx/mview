//! 通用基础能力：版本常量、通用错误、时间工具。
//!
//! 本 crate 不依赖任何业务 crate，也不依赖 Tauri / SQLite / 网络。

pub mod error;
pub mod time;
pub mod version;

pub use error::{AppError, AppResult};
pub use time::{now_unix_millis, now_unix_secs};
pub use version::{
    ProtocolVersion, APP_VERSION, DB_SCHEMA_VERSION, PROTOCOL_VERSION, SNAPSHOT_FORMAT_VERSION,
};
