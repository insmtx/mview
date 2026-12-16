//! 生命周期用例：启动 / 关闭 / 重启 / 恢复，统一经 BrowserRuntime 与 TaskScheduler。

use async_trait::async_trait;
use mview_shared::error::AppResult;

use crate::ports::RuntimeSnapshot;

#[async_trait]
pub trait LifecycleService: Send + Sync {
    async fn start_session(&self, session_id: &str) -> AppResult<RuntimeSnapshot>;
    async fn stop_session(&self, session_id: &str) -> AppResult<RuntimeSnapshot>;
    async fn restart_session(&self, session_id: &str) -> AppResult<RuntimeSnapshot>;
    /// 应用启动时对账：恢复可重连实例、修正已消失进程状态。
    async fn reconcile(&self) -> AppResult<()>;
}
