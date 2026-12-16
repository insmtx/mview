//! 生命周期用例：启动 / 关闭 / 重启 / 恢复，以及批量操作与任务汇总。
//!
//! 单会话操作直接调用 `BrowserRuntime`；批量操作统一经 `TaskScheduler`：
//! 全局并发受 `max_concurrency` 限制，单失败不影响其他任务，可取消未开始任务，
//! 每次状态变化通过 EventBus 发布 `TaskProgress` 事件供 UI 刷新。

use std::collections::HashSet;
use std::sync::Arc;

use async_trait::async_trait;
use mview_domain::events::{DomainEvent, TaskItemEvent};
use mview_shared::error::{AppError, AppResult};
use tokio::time::{Duration, Instant};
use uuid::Uuid;

use crate::events::EventBus;
use crate::ports::{BrowserRuntime, LaunchRequest, OperationLogRepository, RuntimeSnapshot};
use crate::scheduler::{BatchOperation, BatchTaskSummary, TaskOutcome, TaskScheduler};
use crate::services::audit::record_operation;

#[async_trait]
pub trait LifecycleService: Send + Sync {
    async fn start_session(&self, session_id: &str) -> AppResult<RuntimeSnapshot>;
    async fn stop_session(&self, session_id: &str) -> AppResult<RuntimeSnapshot>;
    async fn restart_session(&self, session_id: &str) -> AppResult<RuntimeSnapshot>;
    /// 批量启动/关闭/重启：立即返回任务摘要，后台按并发上限执行并发布进度事件。
    async fn start_batch(&self, session_ids: Vec<String>) -> AppResult<BatchTaskSummary>;
    async fn stop_batch(&self, session_ids: Vec<String>) -> AppResult<BatchTaskSummary>;
    async fn restart_batch(&self, session_ids: Vec<String>) -> AppResult<BatchTaskSummary>;
    async fn get_task(&self, task_id: &str) -> AppResult<BatchTaskSummary>;
    /// 取消任务中所有尚未开始的 pending 项；运行中的项允许完成。
    async fn cancel_task(&self, task_id: &str) -> AppResult<BatchTaskSummary>;
    /// 运行时更新批量任务并发上限（设置变更后立即生效）。
    async fn set_max_concurrency(&self, max_concurrency: u32) -> AppResult<()>;
    /// 应用启动时对账：恢复可重连实例、修正已消失进程状态。
    async fn reconcile(&self) -> AppResult<()>;
}

pub struct LifecycleServiceImpl {
    runtime: Arc<dyn BrowserRuntime>,
    logs: Arc<dyn OperationLogRepository>,
    events: EventBus,
    scheduler: Arc<TaskScheduler>,
}

impl LifecycleServiceImpl {
    pub fn new(
        runtime: Arc<dyn BrowserRuntime>,
        logs: Arc<dyn OperationLogRepository>,
        events: EventBus,
        scheduler: Arc<TaskScheduler>,
    ) -> Self {
        Self {
            runtime,
            logs,
            events,
            scheduler,
        }
    }

    async fn log(&self, session_id: &str, operation: &str, status: &str, message: &str) {
        record_operation(
            self.logs.as_ref(),
            Some(session_id),
            operation,
            status,
            message,
        )
        .await;
    }

    async fn submit_batch(
        &self,
        operation: BatchOperation,
        session_ids: Vec<String>,
    ) -> AppResult<BatchTaskSummary> {
        // 去重并保持输入顺序，避免同一会话在一次批量中被重复调度。
        let mut seen = HashSet::new();
        let session_ids: Vec<String> = session_ids
            .into_iter()
            .filter(|id| seen.insert(id.clone()))
            .collect();
        if session_ids.is_empty() {
            return Err(AppError::new(
                "VALIDATION_INVALID",
                "batch operation requires at least one session",
            ));
        }
        let task_id = Uuid::new_v4().to_string();
        let summary = self
            .scheduler
            .create_batch(task_id.clone(), operation, &session_ids)?;
        publish_task_progress(&self.events, &self.scheduler, &task_id);

        for (index, session_id) in session_ids.into_iter().enumerate() {
            let runtime = self.runtime.clone();
            let logs = self.logs.clone();
            let scheduler = self.scheduler.clone();
            let events = self.events.clone();
            let worker_task_id = task_id.clone();
            tokio::spawn(async move {
                run_batch_item(
                    runtime,
                    logs,
                    scheduler,
                    events,
                    worker_task_id,
                    operation,
                    index,
                    session_id,
                )
                .await;
            });
        }
        Ok(summary)
    }
}

#[allow(clippy::too_many_arguments)]
async fn run_batch_item(
    runtime: Arc<dyn BrowserRuntime>,
    logs: Arc<dyn OperationLogRepository>,
    scheduler: Arc<TaskScheduler>,
    events: EventBus,
    task_id: String,
    operation: BatchOperation,
    index: usize,
    session_id: String,
) {
    // 同一会话的批量操作串行化；等待期间不占用全局并发许可。
    let session_guard = scheduler.lock_session(&session_id).await;
    let permit = match scheduler.acquire_slot().await {
        Ok(permit) => permit,
        Err(err) => {
            let _ = scheduler.complete_item(&task_id, index, Err(err));
            publish_task_progress(&events, &scheduler, &task_id);
            return;
        }
    };

    // 等待锁/许可期间任务可能已被取消：claim_item 仅领取仍为 pending 的项。
    match scheduler.claim_item(&task_id, index) {
        Ok(Some(claimed)) => {
            debug_assert_eq!(claimed, session_id);
        }
        Ok(None) => {
            drop(permit);
            drop(session_guard);
            return;
        }
        Err(err) => {
            let _ = scheduler.complete_item(&task_id, index, Err(err));
            drop(permit);
            drop(session_guard);
            publish_task_progress(&events, &scheduler, &task_id);
            return;
        }
    }
    publish_task_progress(&events, &scheduler, &task_id);

    let result = run_operation(runtime.as_ref(), operation, &session_id).await;
    let op_name = format!("session.{}", operation.as_str());
    match &result {
        Ok(TaskOutcome::Executed) => {
            record_operation(
                logs.as_ref(),
                Some(&session_id),
                &op_name,
                "success",
                "batch operation completed",
            )
            .await;
        }
        Ok(TaskOutcome::Skipped) => {
            record_operation(
                logs.as_ref(),
                Some(&session_id),
                &op_name,
                "success",
                "batch operation skipped (already in desired state)",
            )
            .await;
        }
        Err(err) => {
            record_operation(
                logs.as_ref(),
                Some(&session_id),
                &op_name,
                "failed",
                &format!("batch operation failed: {}", err.code),
            )
            .await;
        }
    }

    let _ = scheduler.complete_item(&task_id, index, result);
    drop(permit);
    drop(session_guard);
    publish_task_progress(&events, &scheduler, &task_id);
}

async fn run_operation(
    runtime: &dyn BrowserRuntime,
    operation: BatchOperation,
    session_id: &str,
) -> AppResult<TaskOutcome> {
    match operation {
        BatchOperation::Start => {
            if let Some(snapshot) = runtime.status(session_id).await? {
                if snapshot.state.is_active() {
                    return Ok(TaskOutcome::Skipped);
                }
            }
            runtime
                .start(LaunchRequest {
                    session_id: session_id.to_string(),
                })
                .await?;
            Ok(TaskOutcome::Executed)
        }
        BatchOperation::Stop => {
            let active = runtime
                .status(session_id)
                .await?
                .map(|snapshot| snapshot.state.is_active())
                .unwrap_or(false);
            if !active {
                return Ok(TaskOutcome::Skipped);
            }
            runtime.stop(session_id).await?;
            Ok(TaskOutcome::Executed)
        }
        BatchOperation::Restart => {
            runtime.stop(session_id).await?;
            runtime
                .start(LaunchRequest {
                    session_id: session_id.to_string(),
                })
                .await?;
            Ok(TaskOutcome::Executed)
        }
    }
}

fn publish_task_progress(events: &EventBus, scheduler: &TaskScheduler, task_id: &str) {
    let Some(summary) = scheduler.get_batch(task_id) else {
        return;
    };
    let items = summary
        .items
        .iter()
        .map(|item| TaskItemEvent {
            session_id: item.session_id.clone(),
            task_id: item.task_id.clone(),
            status: item.status.as_str().to_string(),
            error_code: item.error.as_ref().map(|err| err.code.clone()),
            error_message: item.error.as_ref().map(|err| err.message.clone()),
            retryable: item
                .error
                .as_ref()
                .map(|err| err.retryable)
                .unwrap_or(false),
        })
        .collect();
    events.publish(DomainEvent::TaskProgress {
        task_id: summary.task_id,
        operation: summary.operation.as_str().to_string(),
        status: summary.status,
        total: summary.total,
        succeeded: summary.succeeded,
        failed: summary.failed,
        skipped: summary.skipped,
        cancelled: summary.cancelled,
        items,
    });
}

#[async_trait]
impl LifecycleService for LifecycleServiceImpl {
    async fn start_session(&self, session_id: &str) -> AppResult<RuntimeSnapshot> {
        let result = self
            .runtime
            .start(crate::ports::LaunchRequest {
                session_id: session_id.to_string(),
            })
            .await;
        match &result {
            Ok(snapshot) => {
                self.log(
                    session_id,
                    "session.start",
                    "success",
                    &format!("session started ({})", snapshot.state),
                )
                .await;
            }
            Err(err) => {
                self.log(
                    session_id,
                    "session.start",
                    "failed",
                    &format!("start failed: {}", err.code),
                )
                .await;
            }
        }
        result
    }

    async fn stop_session(&self, session_id: &str) -> AppResult<RuntimeSnapshot> {
        let result = self.runtime.stop(session_id).await;
        match &result {
            Ok(snapshot) => {
                self.log(
                    session_id,
                    "session.stop",
                    "success",
                    &format!("session stopped ({})", snapshot.state),
                )
                .await;
            }
            Err(err) => {
                self.log(
                    session_id,
                    "session.stop",
                    "failed",
                    &format!("stop failed: {}", err.code),
                )
                .await;
            }
        }
        result
    }

    async fn restart_session(&self, session_id: &str) -> AppResult<RuntimeSnapshot> {
        // 先停止当前实例（已停止时幂等成功），再以相同配置重新启动。
        self.runtime.stop(session_id).await?;
        let result = self
            .runtime
            .start(crate::ports::LaunchRequest {
                session_id: session_id.to_string(),
            })
            .await;
        match &result {
            Ok(snapshot) => {
                self.log(
                    session_id,
                    "session.restart",
                    "success",
                    &format!("session restarted ({})", snapshot.state),
                )
                .await;
            }
            Err(err) => {
                self.log(
                    session_id,
                    "session.restart",
                    "failed",
                    &format!("restart failed: {}", err.code),
                )
                .await;
            }
        }
        result
    }

    async fn start_batch(&self, session_ids: Vec<String>) -> AppResult<BatchTaskSummary> {
        self.submit_batch(BatchOperation::Start, session_ids).await
    }

    async fn stop_batch(&self, session_ids: Vec<String>) -> AppResult<BatchTaskSummary> {
        self.submit_batch(BatchOperation::Stop, session_ids).await
    }

    async fn restart_batch(&self, session_ids: Vec<String>) -> AppResult<BatchTaskSummary> {
        self.submit_batch(BatchOperation::Restart, session_ids)
            .await
    }

    async fn get_task(&self, task_id: &str) -> AppResult<BatchTaskSummary> {
        self.scheduler
            .get_batch(task_id)
            .ok_or_else(|| AppError::new("VALIDATION_NOT_FOUND", "task not found"))
    }

    async fn cancel_task(&self, task_id: &str) -> AppResult<BatchTaskSummary> {
        let summary = self.scheduler.cancel_batch(task_id)?;
        publish_task_progress(&self.events, &self.scheduler, task_id);
        Ok(summary)
    }

    async fn set_max_concurrency(&self, max_concurrency: u32) -> AppResult<()> {
        self.scheduler
            .update_max_concurrency(max_concurrency as usize)
    }

    async fn reconcile(&self) -> AppResult<()> {
        self.runtime.reconcile().await
    }
}

/// 测试辅助：等待批量任务收敛到终态。
#[doc(hidden)]
pub async fn wait_for_task(
    scheduler: &TaskScheduler,
    task_id: &str,
    timeout: Duration,
) -> BatchTaskSummary {
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(summary) = scheduler.get_batch(task_id) {
            if matches!(summary.status.as_str(), "completed" | "cancelled") {
                return summary;
            }
        }
        if Instant::now() >= deadline {
            return scheduler
                .get_batch(task_id)
                .expect("task should exist while waiting");
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;

    use mview_domain::browser::BrowserState;
    use mview_domain::operation::OperationLog;

    use super::*;
    use crate::scheduler::SchedulerConfig;

    struct MockLogs;

    #[async_trait]
    impl OperationLogRepository for MockLogs {
        async fn append(&self, _log: &OperationLog) -> AppResult<()> {
            Ok(())
        }
        async fn list(
            &self,
            _session_id: Option<&str>,
            _limit: u32,
        ) -> AppResult<Vec<OperationLog>> {
            Ok(vec![])
        }
    }

    struct MockRuntime {
        active: Mutex<HashSet<String>>,
        current: AtomicUsize,
        max_current: AtomicUsize,
        delay_ms: u64,
    }

    impl MockRuntime {
        fn new(delay_ms: u64) -> Self {
            Self {
                active: Mutex::new(HashSet::new()),
                current: AtomicUsize::new(0),
                max_current: AtomicUsize::new(0),
                delay_ms,
            }
        }

        fn snapshot(session_id: &str, state: BrowserState) -> RuntimeSnapshot {
            RuntimeSnapshot {
                session_id: session_id.to_string(),
                state,
                error: None,
                pid: None,
                chrome_version: None,
                exe_path: None,
            }
        }
    }

    #[async_trait]
    impl BrowserRuntime for MockRuntime {
        async fn start(&self, request: LaunchRequest) -> AppResult<RuntimeSnapshot> {
            let current = self.current.fetch_add(1, Ordering::SeqCst) + 1;
            self.max_current.fetch_max(current, Ordering::SeqCst);
            if self.delay_ms > 0 {
                tokio::time::sleep(Duration::from_millis(self.delay_ms)).await;
            }
            self.current.fetch_sub(1, Ordering::SeqCst);
            if request.session_id == "bad" {
                return Err(AppError::new("CHROME_LAUNCH_FAILED", "boom"));
            }
            self.active
                .lock()
                .unwrap()
                .insert(request.session_id.clone());
            Ok(Self::snapshot(&request.session_id, BrowserState::Running))
        }

        async fn stop(&self, session_id: &str) -> AppResult<RuntimeSnapshot> {
            self.active.lock().unwrap().remove(session_id);
            Ok(Self::snapshot(session_id, BrowserState::Stopped))
        }

        async fn status(&self, session_id: &str) -> AppResult<Option<RuntimeSnapshot>> {
            let active = self.active.lock().unwrap();
            if active.contains(session_id) {
                Ok(Some(Self::snapshot(session_id, BrowserState::Running)))
            } else {
                Ok(None)
            }
        }

        async fn list_statuses(&self) -> AppResult<Vec<RuntimeSnapshot>> {
            let active = self.active.lock().unwrap();
            Ok(active
                .iter()
                .map(|id| Self::snapshot(id, BrowserState::Running))
                .collect())
        }

        async fn reconcile(&self) -> AppResult<()> {
            Ok(())
        }
    }

    #[tokio::test]
    async fn batch_start_limits_concurrency_and_isolates_failure() {
        let runtime = Arc::new(MockRuntime::new(30));
        let scheduler = Arc::new(
            TaskScheduler::new(SchedulerConfig {
                max_concurrency: 2,
                queue_capacity: 32,
            })
            .unwrap(),
        );
        let service = LifecycleServiceImpl::new(
            runtime.clone(),
            Arc::new(MockLogs),
            EventBus::default(),
            scheduler.clone(),
        );
        let ids: Vec<String> = vec!["s1", "s2", "s3", "s4", "bad"]
            .into_iter()
            .map(String::from)
            .collect();
        let created = service.start_batch(ids).await.unwrap();
        assert_eq!(created.total, 5);
        let summary = wait_for_task(&scheduler, &created.task_id, Duration::from_secs(5)).await;
        assert_eq!(summary.status, "completed");
        assert_eq!(summary.succeeded, 4);
        assert_eq!(summary.failed, 1);
        assert_eq!(summary.skipped, 0);
        assert!(runtime.max_current.load(Ordering::SeqCst) <= 2);
        let failed = summary
            .items
            .iter()
            .find(|item| item.status.as_str() == "failed");
        assert_eq!(failed.unwrap().session_id, "bad");
    }

    #[tokio::test]
    async fn batch_dedupes_session_ids() {
        let runtime = Arc::new(MockRuntime::new(0));
        let scheduler = Arc::new(TaskScheduler::new(SchedulerConfig::default()).unwrap());
        let service = LifecycleServiceImpl::new(
            runtime,
            Arc::new(MockLogs),
            EventBus::default(),
            scheduler.clone(),
        );
        let created = service
            .start_batch(vec!["s1".into(), "s1".into(), "s2".into()])
            .await
            .unwrap();
        assert_eq!(created.total, 2);
        let summary = wait_for_task(&scheduler, &created.task_id, Duration::from_secs(3)).await;
        assert_eq!(summary.succeeded, 2);
        assert_eq!(summary.failed, 0);
    }

    #[tokio::test]
    async fn batch_stop_skips_inactive_sessions() {
        let runtime = Arc::new(MockRuntime::new(0));
        let scheduler = Arc::new(TaskScheduler::new(SchedulerConfig::default()).unwrap());
        let service = LifecycleServiceImpl::new(
            runtime,
            Arc::new(MockLogs),
            EventBus::default(),
            scheduler.clone(),
        );
        service.start_session("s1").await.unwrap();
        let created = service
            .stop_batch(vec!["s1".into(), "s2".into()])
            .await
            .unwrap();
        let summary = wait_for_task(&scheduler, &created.task_id, Duration::from_secs(3)).await;
        assert_eq!(summary.succeeded, 1);
        assert_eq!(summary.skipped, 1);
        assert_eq!(summary.failed, 0);
    }

    #[tokio::test]
    async fn cancel_batch_marks_unstarted_items_cancelled() {
        let runtime = Arc::new(MockRuntime::new(120));
        let scheduler = Arc::new(
            TaskScheduler::new(SchedulerConfig {
                max_concurrency: 1,
                queue_capacity: 16,
            })
            .unwrap(),
        );
        let service = LifecycleServiceImpl::new(
            runtime,
            Arc::new(MockLogs),
            EventBus::default(),
            scheduler.clone(),
        );
        let ids: Vec<String> = (0..4).map(|i| format!("s{i}")).collect();
        let created = service.start_batch(ids).await.unwrap();
        // 给第一个任务一点时间进入 running，其余仍在 pending。
        tokio::time::sleep(Duration::from_millis(30)).await;
        let cancelled = service.cancel_task(&created.task_id).await.unwrap();
        assert!(cancelled.cancelled >= 1);
        let summary = wait_for_task(&scheduler, &created.task_id, Duration::from_secs(3)).await;
        assert_eq!(summary.total, 4);
        assert_eq!(summary.succeeded, 1);
        assert_eq!(summary.cancelled, 3);
        assert_eq!(summary.status, "completed");
    }
}
