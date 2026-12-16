//! Ports（六边形架构抽象接口）：由 infrastructure 提供具体实现，
//! 业务服务只依赖这些 trait，不依赖实现技术。

use async_trait::async_trait;
use mview_domain::browser::BrowserState;
use mview_domain::profile::Profile;
use mview_domain::session::Session;
use mview_domain::snapshot::SnapshotRecord;
use mview_shared::error::AppResult;

#[async_trait]
pub trait SessionRepository: Send + Sync {
    async fn get(&self, id: &str) -> AppResult<Option<Session>>;
    async fn list(&self) -> AppResult<Vec<Session>>;
    async fn save(&self, session: &Session) -> AppResult<()>;
    async fn delete(&self, id: &str) -> AppResult<()>;
}

#[async_trait]
pub trait ProfileStore: Send + Sync {
    async fn get(&self, id: &str) -> AppResult<Option<Profile>>;
    async fn create_directory(&self, profile_id: &str) -> AppResult<Profile>;
    /// 仅在确认无运行中/恢复中进程后调用。
    async fn remove_directory(&self, profile_id: &str) -> AppResult<()>;
}

#[derive(Debug, Clone)]
pub struct LaunchRequest {
    pub session_id: String,
    pub profile_id: String,
}

#[derive(Debug, Clone)]
pub struct RuntimeSnapshot {
    pub session_id: String,
    pub state: BrowserState,
    pub error: Option<String>,
}

/// 浏览器运行时统一入口：所有启停、恢复、异常必须经此管理的实现处理。
#[async_trait]
pub trait BrowserRuntime: Send + Sync {
    async fn start(&self, request: LaunchRequest) -> AppResult<RuntimeSnapshot>;
    async fn stop(&self, session_id: &str) -> AppResult<RuntimeSnapshot>;
    async fn status(&self, session_id: &str) -> AppResult<Option<RuntimeSnapshot>>;
    /// 应用启动对账：扫描残留实例并收敛状态。
    async fn reconcile(&self) -> AppResult<()>;
}

#[async_trait]
pub trait SnapshotRepository: Send + Sync {
    async fn save(&self, record: &SnapshotRecord) -> AppResult<()>;
    async fn find_by_token_hash(&self, token_hash: &str) -> AppResult<Option<SnapshotRecord>>;
    /// 原子标记 redeeming（at-most-once）。
    async fn mark_redeeming(&self, id: &str) -> AppResult<bool>;
    async fn mark_destroyed(&self, id: &str) -> AppResult<()>;
}

#[async_trait]
pub trait SnapshotVault: Send + Sync {
    async fn write_ciphertext(&self, snapshot_id: &str, bytes: &[u8]) -> AppResult<String>;
    async fn read_ciphertext(&self, blob_path: &str) -> AppResult<Vec<u8>>;
    async fn destroy(&self, blob_path: &str) -> AppResult<()>;
}

#[async_trait]
pub trait CredentialStore: Send + Sync {
    async fn store(&self, key: &str, secret: &[u8]) -> AppResult<()>;
    async fn load(&self, key: &str) -> AppResult<Option<Vec<u8>>>;
    async fn delete(&self, key: &str) -> AppResult<()>;
}

#[derive(Debug, Clone)]
pub struct PublishResult {
    pub event_type: String,
    pub session_id: String,
}

#[async_trait]
pub trait PageController: Send + Sync {
    async fn list_targets(&self, session_id: &str) -> AppResult<Vec<String>>;
    async fn navigate(&self, session_id: &str, target_id: &str, url: &str) -> AppResult<()>;
    async fn capture_screenshot(&self, session_id: &str, target_id: &str) -> AppResult<Vec<u8>>;
}

/// 远程控制 Agent（显式启用；未启用时本地功能完全可用）。
#[async_trait]
pub trait RemoteAgent: Send + Sync {
    async fn status(&self) -> AppResult<String>;
    async fn connect(&self) -> AppResult<()>;
    async fn disconnect(&self) -> AppResult<()>;
}
