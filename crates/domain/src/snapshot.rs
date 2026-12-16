//! 会话快照：当前域网页身份凭证的一次性、加密、短时效导出。

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SnapshotStatus {
    Ready,
    Redeeming,
    Redeemed,
    Expired,
    Destroyed,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotRecord {
    pub id: String,
    pub session_id: String,
    pub status: SnapshotStatus,
    pub blob_path: String,
    pub algorithm: String,
    pub size: u64,
    /// `SHA-256(token)`，令牌本身不落库、不落日志。
    pub token_hash: String,
    pub expires_at: i64,
    pub created_at: i64,
    pub redeemed_at: Option<i64>,
    pub destroyed_at: Option<i64>,
}

/// 快照 TTL 约束（默认 10 分钟，上限 30 分钟，可配置）。
pub const DEFAULT_SNAPSHOT_TTL_SECS: i64 = 10 * 60;
pub const MAX_SNAPSHOT_TTL_SECS: i64 = 30 * 60;
