//! 基础设施适配器：实现 application 定义的 Ports。
//!
//! 目录划分：chrome / cdp / process / filesystem / database / credentials / crypto / transport。

pub mod cdp;
pub mod chrome;
pub mod credentials;
pub mod crypto;
pub mod database;
pub mod filesystem;
pub mod port;
pub mod transport;

pub use filesystem::AppPaths;
