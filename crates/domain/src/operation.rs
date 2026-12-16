//! 操作日志 / 审计记录模型（只追加，敏感值必须脱敏）。

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OperationLog {
    pub id: String,
    pub session_id: Option<String>,
    pub actor: String,
    pub operation: String,
    pub status: String,
    pub message: String,
    pub trace_id: String,
    pub created_at: i64,
}
