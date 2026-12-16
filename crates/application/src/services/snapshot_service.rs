//! 快照用例：显式触发采集 → 加密写入 Vault → 一次性令牌 → at-most-once 兑换销毁。

use async_trait::async_trait;
use mview_shared::error::AppResult;

#[derive(Debug, Clone)]
pub struct CreateSnapshotCommand {
    pub session_id: String,
    pub target_id: String,
    pub include_session_storage: bool,
    pub ttl_secs: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct SnapshotTicket {
    pub snapshot_id: String,
    pub expires_at: i64,
    /// 仅返回给触发方一次，不落库、不落日志。
    pub token: String,
    pub deep_link: String,
}

#[async_trait]
pub trait SnapshotService: Send + Sync {
    async fn create(&self, command: CreateSnapshotCommand) -> AppResult<SnapshotTicket>;
    /// at-most-once：校验令牌 → 原子标记 redeeming → 返回密文 → 销毁密文文件。
    async fn redeem(&self, token: &str) -> AppResult<Vec<u8>>;
    /// 过期清理：启动时与后台定时任务调用。
    async fn purge_expired(&self) -> AppResult<usize>;
}
