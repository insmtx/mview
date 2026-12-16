//! 领域事件：状态变更在事务提交后发布，由 EventBus 扇出到 UI / Agent / 审计。

use serde::{Deserialize, Serialize};

use crate::browser::BrowserState;
use crate::snapshot::SnapshotStatus;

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
    SnapshotChanged {
        snapshot_id: String,
        status: SnapshotStatus,
    },
}
