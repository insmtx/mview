//! System 基础能力：日志、脱敏、环境检测、诊断包导出。

pub mod diagnostics;
pub mod environment;
pub mod logging;
pub mod redaction;

pub use diagnostics::{export_diagnostics, DiagnosticsPackage};
pub use environment::{detect_environment, EnvironmentInfo};
pub use logging::init_jsonl_logging;
pub use redaction::{redact_json, sanitize_text};
