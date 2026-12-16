//! 远程传输适配器：TLS 1.3 + WSS 出站长连接（仅显式启用远程时使用）。
//!
//! 本地功能不依赖中继；中继不可达或未启用时不影响本地会话管理。

use async_trait::async_trait;
use mview_application::ports::RemoteAgent;
use mview_shared::error::{AppError, AppResult};

#[derive(Debug, Clone)]
pub struct RelayConfig {
    pub endpoint: String,
    pub enabled: bool,
}

pub struct RelayAgent {
    config: RelayConfig,
}

impl RelayAgent {
    pub fn new(config: RelayConfig) -> Self {
        Self { config }
    }
}

#[async_trait]
impl RemoteAgent for RelayAgent {
    async fn status(&self) -> AppResult<String> {
        Ok("disabled".to_string())
    }

    async fn connect(&self) -> AppResult<()> {
        if !self.config.enabled {
            return Err(AppError::new(
                "VALIDATION_INVALID",
                "remote control is disabled",
            ));
        }
        Err(AppError::new(
            "UNSUPPORTED",
            "relay transport not implemented yet",
        ))
    }

    async fn disconnect(&self) -> AppResult<()> {
        Ok(())
    }
}
