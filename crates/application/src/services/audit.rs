//! 操作日志记录辅助（只追加，消息必须脱敏）。

use mview_domain::operation::OperationLog;
use mview_shared::now_unix_secs;
use uuid::Uuid;

use crate::ports::OperationLogRepository;

pub async fn record_operation(
    logs: &dyn OperationLogRepository,
    session_id: Option<&str>,
    operation: &str,
    status: &str,
    message: impl Into<String>,
) {
    let entry = OperationLog {
        id: Uuid::new_v4().to_string(),
        session_id: session_id.map(ToOwned::to_owned),
        actor: "local".to_string(),
        operation: operation.to_string(),
        status: status.to_string(),
        message: message.into(),
        trace_id: Uuid::new_v4().to_string(),
        created_at: now_unix_secs(),
    };
    // 审计失败不应覆盖主流程错误；后续由日志后端告警。
    let _ = logs.append(&entry).await;
}
