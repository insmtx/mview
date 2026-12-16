//! 领域事件：状态变更在事务提交后发布，由 EventBus 扇出到 UI / Agent / 审计。

use serde::{Deserialize, Serialize};

use crate::browser::BrowserState;
use crate::snapshot::SnapshotStatus;

/// 批量任务中单个会话任务的状态（供事件携带，UI 通过事件刷新或重新查询）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskItemEvent {
    pub session_id: String,
    pub task_id: String,
    /// pending / running / success / failed / cancelled
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_message: Option<String>,
    #[serde(default)]
    pub retryable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DomainEvent {
    SessionStateChanged {
        session_id: String,
        from: BrowserState,
        to: BrowserState,
    },
    SessionCrashed {
        session_id: String,
        reason: String,
    },
    TaskProgress {
        task_id: String,
        operation: String,
        /// pending / running / completed / cancelled
        status: String,
        total: u32,
        succeeded: u32,
        failed: u32,
        skipped: u32,
        cancelled: u32,
        items: Vec<TaskItemEvent>,
    },
    SnapshotChanged {
        snapshot_id: String,
        status: SnapshotStatus,
    },
}
