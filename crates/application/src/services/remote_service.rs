//! 远程控制用例：显式启用，出站 WSS 连接中继，复用本地应用服务与校验。

use async_trait::async_trait;
use mview_shared::error::AppResult;

#[derive(Debug, Clone)]
pub struct PairingTicket {
    pub device_id: String,
    pub pairing_code: String,
}

#[async_trait]
pub trait RemoteControlService: Send + Sync {
    fn is_enabled(&self) -> bool;
    async fn status(&self) -> AppResult<String>;
    async fn create_pairing_ticket(&self) -> AppResult<PairingTicket>;
    /// 中继不可用不影响本地功能。
    async fn set_enabled(&self, enabled: bool) -> AppResult<()>;
}
