//! 端口管理适配器：动态模式与固定区间模式（租约 + OS 探测）。
//!
//! 端口不能仅凭数据库记录判断可用，必须向 OS 核对。

use std::net::TcpListener;

use mview_domain::port::PortMode;
use mview_shared::error::AppResult;

pub fn is_port_available(port: u16) -> bool {
    TcpListener::bind(("127.0.0.1", port)).is_ok()
}

pub fn validate_mode(mode: &PortMode) -> AppResult<()> {
    mode.validate()
        .map_err(|e| mview_shared::error::AppError::new("VALIDATION_INVALID", e.to_string()))
}
