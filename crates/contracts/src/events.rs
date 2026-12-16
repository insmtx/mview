//! 本地事件 DTO（Tauri Events → 前端）。事件只是状态变化通知，不是唯一数据来源。

use serde::{Deserialize, Serialize};

use crate::error_codes::ErrorCode;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskErrorPayload {
    pub code: String,
    pub message: String,
    #[serde(default)]
    pub retryable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskItemSummary {
    pub session_id: String,
    pub task_id: String,
    /// pending / running / success / failed / cancelled
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<TaskErrorPayload>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskSummary {
    pub total: u32,
    pub succeeded: u32,
    pub failed: u32,
    pub skipped: u32,
    #[serde(default)]
    pub cancelled: u32,
    #[serde(default)]
    pub items: Vec<TaskItemSummary>,
}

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
pub struct RuntimeErrorPayload {
    pub code: ErrorCode,
    pub message: String,
    pub retryable: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum RuntimeEvent {
    #[serde(rename = "session:starting")]
    SessionStarting {
        #[serde(rename = "sessionId")]
        session_id: String,
    },
    #[serde(rename = "session:running")]
    SessionRunning {
        #[serde(rename = "sessionId")]
        session_id: String,
    },
    #[serde(rename = "session:stopping")]
    SessionStopping {
        #[serde(rename = "sessionId")]
        session_id: String,
    },
    #[serde(rename = "session:stopped")]
    SessionStopped {
        #[serde(rename = "sessionId")]
        session_id: String,
    },
    #[serde(rename = "session:crashed")]
    SessionCrashed {
        #[serde(rename = "sessionId")]
        session_id: String,
        reason: String,
    },
    #[serde(rename = "session:target-changed")]
    SessionTargetChanged {
        #[serde(rename = "sessionId")]
        session_id: String,
    },
    #[serde(rename = "task:progress")]
    TaskProgress {
        #[serde(rename = "taskId")]
        task_id: String,
        status: String,
        summary: TaskSummary,
    },
    #[serde(rename = "snapshot:changed")]
    SnapshotChanged {
        #[serde(rename = "snapshotId")]
        snapshot_id: String,
        status: SnapshotStatus,
    },
    #[serde(rename = "remote:connection")]
    RemoteConnection {
        status: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        detail: Option<String>,
    },
}
