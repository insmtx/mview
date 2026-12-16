//! 统一任务调度器（V1 内存实现，接口按可持久化设计，二期可落表）。
//!
//! 约束：批量启停不直接无限制并发；全局并发预算默认 3；队列有界，
//! 满时返回 `QUEUE_FULL`；同会话操作需会话亲和串行化。
//!
//! 阶段三补齐批量任务状态跟踪：逐项状态（pending/running/success/failed/cancelled）、
//! 汇总计数（含 skipped/cancelled）以及“取消未开始任务”。

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex};

use mview_shared::error::{AppError, AppResult};
use tokio::sync::{Mutex as AsyncMutex, OwnedMutexGuard, OwnedSemaphorePermit, Semaphore};

#[derive(Debug, Clone)]
pub struct SchedulerConfig {
    pub max_concurrency: usize,
    pub queue_capacity: usize,
}

impl Default for SchedulerConfig {
    fn default() -> Self {
        Self {
            max_concurrency: 3,
            queue_capacity: 256,
        }
    }
}

impl SchedulerConfig {
    pub fn validate(&self) -> AppResult<()> {
        if self.max_concurrency == 0 {
            return Err(AppError::new(
                "VALIDATION_INVALID",
                "max_concurrency must be greater than zero",
            ));
        }
        if self.queue_capacity == 0 {
            return Err(AppError::new(
                "VALIDATION_INVALID",
                "queue_capacity must be greater than zero",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatchOperation {
    Start,
    Stop,
    Restart,
}

impl BatchOperation {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Stop => "stop",
            Self::Restart => "restart",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskItemStatus {
    Pending,
    Running,
    Success,
    Failed,
    Cancelled,
}

impl TaskItemStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Running => "running",
            Self::Success => "success",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Success | Self::Failed | Self::Cancelled)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskOutcome {
    Executed,
    Skipped,
}

#[derive(Debug, Clone)]
pub struct BatchTaskItem {
    pub session_id: String,
    pub task_id: String,
    pub status: TaskItemStatus,
    pub error: Option<AppError>,
}

#[derive(Debug, Clone)]
pub struct BatchTaskSummary {
    pub task_id: String,
    pub operation: BatchOperation,
    /// pending / running / completed / cancelled
    pub status: String,
    pub total: u32,
    pub succeeded: u32,
    pub failed: u32,
    pub skipped: u32,
    pub cancelled: u32,
    pub items: Vec<BatchTaskItem>,
}

#[derive(Debug)]
struct BatchTaskState {
    task_id: String,
    operation: BatchOperation,
    items: Vec<BatchTaskItem>,
    succeeded: u32,
    failed: u32,
    skipped: u32,
    cancelled: u32,
}

impl BatchTaskState {
    fn summary(&self) -> BatchTaskSummary {
        let all_terminal = self.items.iter().all(|item| item.status.is_terminal());
        let pending_count = self
            .items
            .iter()
            .filter(|item| item.status == TaskItemStatus::Pending)
            .count();
        let running_count = self
            .items
            .iter()
            .filter(|item| item.status == TaskItemStatus::Running)
            .count();
        let status = if all_terminal {
            if self.cancelled == self.items.len() as u32 && self.cancelled > 0 {
                "cancelled"
            } else {
                "completed"
            }
        } else if running_count > 0 || pending_count == 0 {
            "running"
        } else {
            "pending"
        };
        BatchTaskSummary {
            task_id: self.task_id.clone(),
            operation: self.operation,
            status: status.to_string(),
            total: self.items.len() as u32,
            succeeded: self.succeeded,
            failed: self.failed,
            skipped: self.skipped,
            cancelled: self.cancelled,
            items: self.items.clone(),
        }
    }

    fn pending_count(&self) -> usize {
        self.items
            .iter()
            .filter(|item| item.status == TaskItemStatus::Pending)
            .count()
    }
}

#[derive(Debug)]
struct Inner {
    pending: VecDeque<String>,
    idempotency_keys: HashSet<String>,
    batches: HashMap<String, BatchTaskState>,
}

impl Inner {
    fn queued_items(&self) -> usize {
        self.pending.len()
            + self
                .batches
                .values()
                .map(BatchTaskState::pending_count)
                .sum::<usize>()
    }
}

pub struct TaskScheduler {
    config: SchedulerConfig,
    permits: Mutex<Arc<Semaphore>>,
    inner: Mutex<Inner>,
    /// 会话亲和串行锁：同一会话的启停/重启任务按顺序执行。
    session_locks: Mutex<HashMap<String, Arc<AsyncMutex<()>>>>,
}

impl TaskScheduler {
    pub fn new(config: SchedulerConfig) -> AppResult<Self> {
        config.validate()?;
        let permits = Mutex::new(Arc::new(Semaphore::new(config.max_concurrency)));
        Ok(Self {
            config,
            permits,
            inner: Mutex::new(Inner {
                pending: VecDeque::new(),
                idempotency_keys: HashSet::new(),
                batches: HashMap::new(),
            }),
            session_locks: Mutex::new(HashMap::new()),
        })
    }

    /// 获取指定会话的串行执行锁（保证同会话操作亲和串行）。
    pub async fn lock_session(&self, session_id: &str) -> OwnedMutexGuard<()> {
        let lock = {
            let mut locks = self.session_locks.lock().expect("scheduler mutex poisoned");
            locks
                .entry(session_id.to_string())
                .or_insert_with(|| Arc::new(AsyncMutex::new(())))
                .clone()
        };
        lock.lock_owned().await
    }

    pub fn config(&self) -> &SchedulerConfig {
        &self.config
    }

    /// 运行时调整全局并发上限（来自 settings.maxBatchConcurrency）。
    pub fn update_max_concurrency(&self, max_concurrency: usize) -> AppResult<()> {
        if max_concurrency == 0 {
            return Err(AppError::new(
                "VALIDATION_INVALID",
                "max_concurrency must be greater than zero",
            ));
        }
        let mut permits = self.permits.lock().expect("scheduler mutex poisoned");
        *permits = Arc::new(Semaphore::new(max_concurrency));
        Ok(())
    }

    pub fn available_permits(&self) -> usize {
        self.permits
            .lock()
            .expect("scheduler mutex poisoned")
            .available_permits()
    }

    /// 入队（按幂等键去重）。队列满返回 `QUEUE_FULL`。
    pub fn enqueue(&self, task_id: String, idempotency_key: Option<String>) -> AppResult<bool> {
        let mut inner = self.inner.lock().expect("scheduler mutex poisoned");
        if let Some(key) = &idempotency_key {
            if inner.idempotency_keys.contains(key) {
                // 重复请求合并，不重复入队。
                return Ok(false);
            }
        }
        if inner.queued_items() >= self.config.queue_capacity {
            return Err(AppError::new("QUEUE_FULL", "task queue is full").retryable(true));
        }
        if let Some(key) = idempotency_key {
            inner.idempotency_keys.insert(key);
        }
        inner.pending.push_back(task_id);
        Ok(true)
    }

    pub fn pending_len(&self) -> usize {
        self.inner
            .lock()
            .expect("scheduler mutex poisoned")
            .pending
            .len()
    }

    /// 创建批量任务并登记所有待执行项。队列容量不足时返回 `QUEUE_FULL`。
    pub fn create_batch(
        &self,
        task_id: String,
        operation: BatchOperation,
        session_ids: &[String],
    ) -> AppResult<BatchTaskSummary> {
        if session_ids.is_empty() {
            return Err(AppError::new(
                "VALIDATION_INVALID",
                "batch operation requires at least one session",
            ));
        }
        let mut inner = self.inner.lock().expect("scheduler mutex poisoned");
        if inner.batches.contains_key(&task_id) {
            return Err(AppError::new(
                "VALIDATION_CONFLICT",
                "task id already exists",
            ));
        }
        if inner.queued_items() + session_ids.len() > self.config.queue_capacity {
            return Err(AppError::new("QUEUE_FULL", "task queue is full").retryable(true));
        }
        let items = session_ids
            .iter()
            .enumerate()
            .map(|(index, session_id)| BatchTaskItem {
                session_id: session_id.clone(),
                task_id: format!("{task_id}:{index}"),
                status: TaskItemStatus::Pending,
                error: None,
            })
            .collect();
        let state = BatchTaskState {
            task_id: task_id.clone(),
            operation,
            items,
            succeeded: 0,
            failed: 0,
            skipped: 0,
            cancelled: 0,
        };
        let summary = state.summary();
        inner.batches.insert(task_id, state);
        Ok(summary)
    }

    /// 获取全局并发执行许可。
    pub async fn acquire_slot(&self) -> AppResult<OwnedSemaphorePermit> {
        let permits = self
            .permits
            .lock()
            .expect("scheduler mutex poisoned")
            .clone();
        permits
            .acquire_owned()
            .await
            .map_err(|_| AppError::internal("task scheduler closed"))
    }

    /// 原子领取一个待执行项：仅当仍为 pending 时转为 running。
    pub fn claim_item(&self, task_id: &str, item_index: usize) -> AppResult<Option<String>> {
        let mut inner = self.inner.lock().expect("scheduler mutex poisoned");
        let state = inner
            .batches
            .get_mut(task_id)
            .ok_or_else(|| AppError::new("VALIDATION_NOT_FOUND", "task not found"))?;
        let Some(item) = state.items.get_mut(item_index) else {
            return Err(AppError::new(
                "VALIDATION_INVALID",
                "task item out of range",
            ));
        };
        if item.status != TaskItemStatus::Pending {
            return Ok(None);
        }
        item.status = TaskItemStatus::Running;
        Ok(Some(item.session_id.clone()))
    }

    /// 完成一个已领取项并更新汇总。
    pub fn complete_item(
        &self,
        task_id: &str,
        item_index: usize,
        outcome: Result<TaskOutcome, AppError>,
    ) -> AppResult<Option<BatchTaskSummary>> {
        let mut inner = self.inner.lock().expect("scheduler mutex poisoned");
        let state = inner
            .batches
            .get_mut(task_id)
            .ok_or_else(|| AppError::new("VALIDATION_NOT_FOUND", "task not found"))?;
        let Some(item) = state.items.get_mut(item_index) else {
            return Err(AppError::new(
                "VALIDATION_INVALID",
                "task item out of range",
            ));
        };
        if item.status != TaskItemStatus::Running {
            return Ok(None);
        }
        match outcome {
            Ok(TaskOutcome::Executed) => {
                item.status = TaskItemStatus::Success;
                state.succeeded += 1;
            }
            Ok(TaskOutcome::Skipped) => {
                item.status = TaskItemStatus::Success;
                state.skipped += 1;
            }
            Err(err) => {
                item.status = TaskItemStatus::Failed;
                item.error = Some(err);
                state.failed += 1;
            }
        }
        Ok(Some(state.summary()))
    }

    /// 取消所有尚未开始的 pending 项；正在运行的任务允许完成。
    pub fn cancel_batch(&self, task_id: &str) -> AppResult<BatchTaskSummary> {
        let mut inner = self.inner.lock().expect("scheduler mutex poisoned");
        let state = inner
            .batches
            .get_mut(task_id)
            .ok_or_else(|| AppError::new("VALIDATION_NOT_FOUND", "task not found"))?;
        for item in &mut state.items {
            if item.status == TaskItemStatus::Pending {
                item.status = TaskItemStatus::Cancelled;
                state.cancelled += 1;
            }
        }
        Ok(state.summary())
    }

    pub fn get_batch(&self, task_id: &str) -> Option<BatchTaskSummary> {
        let inner = self.inner.lock().expect("scheduler mutex poisoned");
        inner.batches.get(task_id).map(BatchTaskState::summary)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_full_queue() {
        let scheduler = TaskScheduler::new(SchedulerConfig {
            max_concurrency: 1,
            queue_capacity: 1,
        })
        .unwrap();
        assert!(scheduler.enqueue("t1".into(), None).unwrap());
        let err = scheduler.enqueue("t2".into(), None).unwrap_err();
        assert_eq!(err.code, "QUEUE_FULL");
    }

    #[test]
    fn merges_duplicate_idempotency_key() {
        let scheduler = TaskScheduler::new(SchedulerConfig::default()).unwrap();
        assert!(scheduler
            .enqueue("t1".into(), Some("same-key".into()))
            .unwrap());
        assert!(!scheduler
            .enqueue("t2".into(), Some("same-key".into()))
            .unwrap());
        assert_eq!(scheduler.pending_len(), 1);
    }

    #[test]
    fn batch_queue_capacity_is_enforced() {
        let scheduler = TaskScheduler::new(SchedulerConfig {
            max_concurrency: 1,
            queue_capacity: 2,
        })
        .unwrap();
        let ids = vec!["s1".to_string(), "s2".to_string(), "s3".to_string()];
        let err = scheduler
            .create_batch("task-1".into(), BatchOperation::Start, &ids)
            .unwrap_err();
        assert_eq!(err.code, "QUEUE_FULL");
        scheduler
            .create_batch("task-2".into(), BatchOperation::Start, &ids[..2])
            .unwrap();
    }

    #[test]
    fn cancel_only_marks_pending_items() {
        let scheduler = TaskScheduler::new(SchedulerConfig::default()).unwrap();
        let ids = vec!["s1".to_string(), "s2".to_string(), "s3".to_string()];
        scheduler
            .create_batch("task-1".into(), BatchOperation::Start, &ids)
            .unwrap();
        assert_eq!(
            scheduler.claim_item("task-1", 0).unwrap().as_deref(),
            Some("s1")
        );
        let summary = scheduler.cancel_batch("task-1").unwrap();
        assert_eq!(summary.cancelled, 2);
        assert_eq!(summary.items[0].status, TaskItemStatus::Running);
        assert_eq!(summary.items[1].status, TaskItemStatus::Cancelled);
        assert_eq!(summary.status, "running");

        let done = scheduler
            .complete_item("task-1", 0, Ok(TaskOutcome::Executed))
            .unwrap()
            .unwrap();
        assert_eq!(done.succeeded, 1);
        assert_eq!(done.failed, 0);
        assert_eq!(done.status, "completed");
        // 已取消项无法被再次领取。
        assert!(scheduler.claim_item("task-1", 1).unwrap().is_none());
    }

    #[test]
    fn complete_records_failures_and_skips() {
        let scheduler = TaskScheduler::new(SchedulerConfig::default()).unwrap();
        let ids = vec!["s1".to_string(), "s2".to_string(), "s3".to_string()];
        scheduler
            .create_batch("task-1".into(), BatchOperation::Stop, &ids)
            .unwrap();
        scheduler.claim_item("task-1", 0).unwrap();
        scheduler.claim_item("task-1", 1).unwrap();
        scheduler.claim_item("task-1", 2).unwrap();
        scheduler
            .complete_item("task-1", 0, Ok(TaskOutcome::Executed))
            .unwrap();
        scheduler
            .complete_item(
                "task-1",
                1,
                Err(AppError::new("SESSION_NOT_FOUND", "missing")),
            )
            .unwrap();
        let summary = scheduler
            .complete_item("task-1", 2, Ok(TaskOutcome::Skipped))
            .unwrap()
            .unwrap();
        assert_eq!(summary.total, 3);
        assert_eq!(summary.succeeded, 1);
        assert_eq!(summary.failed, 1);
        assert_eq!(summary.skipped, 1);
        assert_eq!(summary.cancelled, 0);
        assert_eq!(summary.status, "completed");
        assert_eq!(
            summary.items[1].error.as_ref().map(|err| err.code.as_str()),
            Some("SESSION_NOT_FOUND")
        );
    }
}
