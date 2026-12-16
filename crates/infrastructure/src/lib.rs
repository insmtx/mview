//! 基础设施适配器：实现 application 定义的 Ports。
//!
//! 目录划分：chrome / cdp / process / filesystem / database / credentials / crypto / transport。

pub mod cdp;
pub mod chrome;
pub mod credentials;
pub mod crypto;
pub mod database;
pub mod filesystem;
pub mod monitor;
pub mod port;
pub mod process;
pub mod runtime;
pub mod system;
pub mod transport;

pub use chrome::{probe_chrome, ChromeInfo};
pub use filesystem::AppPaths;
pub use monitor::SystemResourceMonitor;
pub use port::PortAllocator;
pub use process::SystemProcessSupervisor;
pub use runtime::ChromeRuntime;
pub use system::{
    detect_environment, export_diagnostics, init_jsonl_logging, redact_json, sanitize_text,
    DiagnosticsPackage, EnvironmentInfo,
};
