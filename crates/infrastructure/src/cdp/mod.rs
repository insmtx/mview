//! CDP 适配层：每运行实例一条 Browser 级 WebSocket 连接，
//! 通过 Target/Session 路由；业务模块不直接使用原始 CDP 命令。
//!
//! 具体连接、重连、Target 管理在 M1 实现；这里固定基础类型。

use mview_domain::capability::Capability;
use mview_shared::error::{AppError, AppResult};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CdpEndpoint {
    pub host: String,
    pub port: u16,
    pub browser_ws_path: String,
}

impl CdpEndpoint {
    pub fn loopback(port: u16, browser_ws_path: impl Into<String>) -> Self {
        Self {
            host: "127.0.0.1".to_string(),
            port,
            browser_ws_path: browser_ws_path.into(),
        }
    }

    pub fn websocket_url(&self) -> String {
        format!("ws://{}:{}{}", self.host, self.port, self.browser_ws_path)
    }
}

#[derive(Debug, Clone, Default)]
pub struct BrowserCapabilities {
    pub capabilities: Vec<Capability>,
}

/// V1 仅预留接口：IndexedDB 导出等未实现能力返回标准 Unsupported 错误。
pub fn unsupported(feature: &str) -> AppError {
    AppError::new("UNSUPPORTED", format!("{feature} is not supported in V1"))
}

pub fn ensure_loopback(endpoint: &CdpEndpoint) -> AppResult<()> {
    if endpoint.host != "127.0.0.1" && endpoint.host != "localhost" {
        return Err(AppError::new(
            "VALIDATION_INVALID",
            "CDP endpoint must be loopback only",
        ));
    }
    Ok(())
}
