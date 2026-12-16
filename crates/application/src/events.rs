//! 内部领域事件总线（V1 进程内广播，不引入消息队列）。

use std::sync::Arc;

use mview_domain::events::DomainEvent;
use tokio::sync::broadcast;

#[derive(Clone)]
pub struct EventBus {
    tx: Arc<broadcast::Sender<DomainEvent>>,
}

impl Default for EventBus {
    fn default() -> Self {
        Self::new(256)
    }
}

impl EventBus {
    pub fn new(capacity: usize) -> Self {
        let (tx, _) = broadcast::channel(capacity.max(16));
        Self { tx: Arc::new(tx) }
    }

    /// 状态变更在事务提交后发布。
    pub fn publish(&self, event: DomainEvent) {
        // 无订阅者时发送失败是可接受的：事件不是唯一数据来源。
        let _ = self.tx.send(event);
    }

    pub fn subscribe(&self) -> broadcast::Receiver<DomainEvent> {
        self.tx.subscribe()
    }
}
