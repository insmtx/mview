//! 生命周期用例：启动 / 关闭 / 重启 / 恢复，统一经 BrowserRuntime 与 TaskScheduler。

use std::sync::Arc;

use async_trait::async_trait;
use mview_shared::error::AppResult;

use crate::ports::{BrowserRuntime, OperationLogRepository, RuntimeSnapshot};
use crate::services::audit::record_operation;

#[async_trait]
pub trait LifecycleService: Send + Sync {
    async fn start_session(&self, session_id: &str) -> AppResult<RuntimeSnapshot>;
    async fn stop_session(&self, session_id: &str) -> AppResult<RuntimeSnapshot>;
    async fn restart_session(&self, session_id: &str) -> AppResult<RuntimeSnapshot>;
    /// 应用启动时对账：恢复可重连实例、修正已消失进程状态。
    async fn reconcile(&self) -> AppResult<()>;
}

pub struct LifecycleServiceImpl {
    runtime: Arc<dyn BrowserRuntime>,
    logs: Arc<dyn OperationLogRepository>,
}

impl LifecycleServiceImpl {
    pub fn new(runtime: Arc<dyn BrowserRuntime>, logs: Arc<dyn OperationLogRepository>) -> Self {
        Self { runtime, logs }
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

    async fn reconcile(&self) -> AppResult<()> {
        self.runtime.reconcile().await
    }
}
