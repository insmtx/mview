//! 统一任务调度器（V1 内存实现，接口按可持久化设计，二期可落表）。
//!
//! 约束：批量启停不直接无限制并发；全局并发预算默认 3；队列有界，
//! 满时返回 `QUEUE_FULL`；同会话操作需会话亲和串行化。

use std::collections::{HashSet, VecDeque};
use std::sync::Mutex;

use mview_shared::error::{AppError, AppResult};
use tokio::sync::Semaphore;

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

#[derive(Debug)]
struct Inner {
    pending: VecDeque<String>,
    idempotency_keys: HashSet<String>,
}

pub struct TaskScheduler {
    config: SchedulerConfig,
    permits: std::sync::Arc<Semaphore>,
    inner: Mutex<Inner>,
}

impl TaskScheduler {
    pub fn new(config: SchedulerConfig) -> AppResult<Self> {
        config.validate()?;
        let permits = std::sync::Arc::new(Semaphore::new(config.max_concurrency));
        Ok(Self {
            config,
            permits,
            inner: Mutex::new(Inner {
                pending: VecDeque::new(),
                idempotency_keys: HashSet::new(),
            }),
        })
    }

    pub fn config(&self) -> &SchedulerConfig {
        &self.config
    }

    pub fn available_permits(&self) -> usize {
        self.permits.available_permits()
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
        if inner.pending.len() >= self.config.queue_capacity {
            return Err(AppError::new("QUEUE_FULL", "task queue is full").retryable(true));
        }
        if let Some(key) = idempotency_key {
            inner.idempotency_keys.insert(key);
        }
        inner.pending.push_back(task_id);
        Ok(true)
    }

    pub fn pending_len(&self) -> usize {
        self.inner.lock().expect("scheduler mutex poisoned").pending.len()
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
        assert!(scheduler.enqueue("t1".into(), Some("same-key".into())).unwrap());
        assert!(!scheduler.enqueue("t2".into(), Some("same-key".into())).unwrap());
        assert_eq!(scheduler.pending_len(), 1);
    }
}
