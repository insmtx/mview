//! Ports（六边形架构抽象接口）：由 infrastructure 提供具体实现，
//! 业务服务只依赖这些 trait，不依赖实现技术。

use async_trait::async_trait;
use mview_domain::browser::BrowserState;
use mview_domain::operation::OperationLog;
use mview_domain::profile::{Profile, ProfileStat};
use mview_domain::runtime::RuntimeInstance;
use mview_domain::session::{Session, SessionGroup};
use mview_domain::snapshot::SnapshotRecord;
use mview_domain::template::SessionTemplate;
use mview_shared::error::AppResult;

use crate::commands::SessionQuery;

#[async_trait]
pub trait SessionRepository: Send + Sync {
    async fn get(&self, id: &str) -> AppResult<Option<Session>>;
    async fn list(&self, query: &SessionQuery) -> AppResult<Vec<Session>>;
    /// 保存会话元数据（含 tags 与 session_extensions）。
    async fn save(&self, session: &Session) -> AppResult<()>;
    async fn delete(&self, id: &str) -> AppResult<()>;
}

#[async_trait]
pub trait GroupRepository: Send + Sync {
    async fn list_groups(&self) -> AppResult<Vec<SessionGroup>>;
    async fn save_group(&self, group: &SessionGroup) -> AppResult<()>;
    async fn delete_group(&self, id: &str) -> AppResult<()>;
}

#[async_trait]
pub trait ProfileRepository: Send + Sync {
    async fn get(&self, id: &str) -> AppResult<Option<Profile>>;
    async fn list(&self) -> AppResult<Vec<Profile>>;
    async fn save(&self, profile: &Profile) -> AppResult<()>;
    async fn delete(&self, id: &str) -> AppResult<()>;
}

#[async_trait]
pub trait ProfileFs: Send + Sync {
    /// 创建独立 Profile 目录，返回存储的相对目录标识。
    async fn create_directory(&self, profile_id: &str) -> AppResult<String>;
    /// 将源 Profile 目录完整复制到新目录并清理白名单锁文件，返回目录标识。
    async fn clone_directory(
        &self,
        source_profile_id: &str,
        new_profile_id: &str,
    ) -> AppResult<String>;
    /// 移动到回收区后删除（失败可重试），不得越出受管目录。
    async fn remove_directory(&self, profile_id: &str) -> AppResult<()>;
    async fn stat(&self, profile_id: &str) -> AppResult<ProfileStat>;
    /// 列出受管 profiles 根目录下的一级目录名（用于一致性检查）。
    async fn list_directories(&self) -> AppResult<Vec<String>>;
}

#[async_trait]
pub trait TemplateRepository: Send + Sync {
    async fn get(&self, id: &str) -> AppResult<Option<SessionTemplate>>;
    async fn list(&self) -> AppResult<Vec<SessionTemplate>>;
    async fn save(&self, template: &SessionTemplate) -> AppResult<()>;
    async fn delete(&self, id: &str) -> AppResult<()>;
}

#[async_trait]
pub trait OperationLogRepository: Send + Sync {
    async fn append(&self, log: &OperationLog) -> AppResult<()>;
    async fn list(&self, session_id: Option<&str>, limit: u32) -> AppResult<Vec<OperationLog>>;
}

#[async_trait]
pub trait SettingsRepository: Send + Sync {
    async fn get(&self, key: &str) -> AppResult<Option<String>>;
    async fn set(&self, key: &str, value: &str) -> AppResult<()>;
}

/// 运行态占用查询：删除/克隆/绑定前校验会话或 Profile 是否正在运行。
#[async_trait]
pub trait RuntimeQuery: Send + Sync {
    async fn is_session_active(&self, session_id: &str) -> AppResult<bool>;
    async fn is_profile_active(&self, profile_id: &str) -> AppResult<bool>;
}

/// `runtime_instances` 持久化接口（运行态与业务元数据分表）。
#[async_trait]
pub trait RuntimeRepository: Send + Sync {
    async fn find_active_for_session(&self, session_id: &str)
        -> AppResult<Option<RuntimeInstance>>;
    async fn find_active_for_profile(&self, profile_id: &str)
        -> AppResult<Option<RuntimeInstance>>;
    async fn latest_for_session(&self, session_id: &str) -> AppResult<Option<RuntimeInstance>>;
    async fn list_active(&self) -> AppResult<Vec<RuntimeInstance>>;
    /// 每个会话返回最近一条运行态记录（包含 stopped/crashed/error）。
    async fn list_latest(&self) -> AppResult<Vec<RuntimeInstance>>;
    async fn save(&self, instance: &RuntimeInstance) -> AppResult<()>;
}

/// 进程身份四元组：PID 可复用，任何终止操作前必须校验完整身份。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessIdentity {
    pub pid: u32,
    /// 进程启动时间（Unix 秒）或可比较的启动时刻。
    pub started_at: i64,
    pub exe_path: String,
    pub profile_dir: String,
}

/// 由 Runtime 构造的启动描述；只有受控参数会进入命令行。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchSpec {
    pub program: String,
    pub args: Vec<String>,
    pub working_dir: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchedProcess {
    pub pid: u32,
    pub started_at: i64,
}

/// 进程监管抽象：实现必须校验身份四元组，禁止按映像名批量终止。
#[async_trait]
pub trait ProcessSupervisor: Send + Sync {
    async fn launch(&self, spec: LaunchSpec) -> AppResult<LaunchedProcess>;
    async fn is_alive(&self, identity: &ProcessIdentity) -> AppResult<bool>;
    async fn terminate_tree(
        &self,
        identity: &ProcessIdentity,
        graceful_timeout_ms: u64,
    ) -> AppResult<()>;
}

#[derive(Debug, Clone)]
pub struct LaunchRequest {
    pub session_id: String,
}

#[derive(Debug, Clone)]
pub struct RuntimeSnapshot {
    pub session_id: String,
    pub state: BrowserState,
    pub error: Option<String>,
    pub pid: Option<u32>,
    pub chrome_version: Option<String>,
    pub exe_path: Option<String>,
}

/// 浏览器运行时统一入口：所有启停、恢复、异常必须经此管理的实现处理。
#[async_trait]
pub trait BrowserRuntime: Send + Sync {
    async fn start(&self, request: LaunchRequest) -> AppResult<RuntimeSnapshot>;
    async fn stop(&self, session_id: &str) -> AppResult<RuntimeSnapshot>;
    /// 查询会话运行态（优先活跃实例，否则返回最近一次实例状态）。
    async fn status(&self, session_id: &str) -> AppResult<Option<RuntimeSnapshot>>;
    /// 批量查询所有会话的最新运行态，供 UI 一次拉取权威状态。
    async fn list_statuses(&self) -> AppResult<Vec<RuntimeSnapshot>>;
    /// 应用启动对账：扫描残留实例并收敛状态。
    async fn reconcile(&self) -> AppResult<()>;
}

/// 单会话进程树资源占用采样结果（由 Runtime 注入 PID/身份后经 OS 采集）。
#[derive(Debug, Clone, PartialEq)]
pub struct ResourceUsage {
    pub session_id: String,
    pub pid: Option<u32>,
    pub cpu_percent: Option<f64>,
    pub memory_bytes: Option<u64>,
    pub handle_count: Option<u32>,
    pub process_count: u32,
    /// 采样时刻（Unix 毫秒），用于验证节流窗口。
    pub sampled_at_ms: i64,
}

/// 资源监控抽象：按会话进程树采集 CPU / 内存 / 句柄数并做节流。
#[async_trait]
pub trait ResourceMonitor: Send + Sync {
    async fn sample(&self, session_id: &str) -> AppResult<Option<ResourceUsage>>;
    async fn sample_all(&self) -> AppResult<Vec<ResourceUsage>>;
}

#[async_trait]
pub trait SnapshotRepository: Send + Sync {
    async fn save(&self, record: &SnapshotRecord) -> AppResult<()>;
    async fn get(&self, id: &str) -> AppResult<Option<SnapshotRecord>>;
    async fn list(&self, session_id: Option<&str>) -> AppResult<Vec<SnapshotRecord>>;
    async fn find_by_token_hash(&self, token_hash: &str) -> AppResult<Option<SnapshotRecord>>;
    /// 原子标记 redeeming（at-most-once）：仅当仍为 ready 时成功。
    async fn mark_redeeming(&self, id: &str) -> AppResult<bool>;
    async fn mark_redeemed(&self, id: &str) -> AppResult<()>;
    async fn mark_expired(&self, id: &str) -> AppResult<()>;
    async fn mark_destroyed(&self, id: &str) -> AppResult<()>;
    /// 查询已到期且尚未清理的记录（ready/redeeming）。
    async fn list_expired(&self, now: i64) -> AppResult<Vec<SnapshotRecord>>;
}

#[async_trait]
pub trait SnapshotVault: Send + Sync {
    async fn write_ciphertext(&self, snapshot_id: &str, bytes: &[u8]) -> AppResult<String>;
    async fn read_ciphertext(&self, blob_path: &str) -> AppResult<Vec<u8>>;
    async fn destroy(&self, blob_path: &str) -> AppResult<()>;
}

/// 快照密码学抽象：DEK 生成、AEAD 加解密、令牌哈希。
pub trait SnapshotCryptoPort: Send + Sync {
    fn generate_key(&self) -> AppResult<Vec<u8>>;
    fn encrypt(&self, key: &[u8], plaintext: &[u8], aad: &[u8]) -> AppResult<Vec<u8>>;
    fn decrypt(&self, key: &[u8], ciphertext: &[u8], aad: &[u8]) -> AppResult<Vec<u8>>;
    fn hash_token(&self, token: &str) -> String;
}

/// 快照采集来源（经 CDP 采集，仅内存处理，不落明文）。
#[async_trait]
pub trait SnapshotSource: Send + Sync {
    async fn collect(
        &self,
        session_id: &str,
        target_id: &str,
        include_session_storage: bool,
    ) -> AppResult<Vec<u8>>;
}

#[async_trait]
pub trait CredentialStore: Send + Sync {
    async fn store(&self, key: &str, secret: &[u8]) -> AppResult<()>;
    async fn load(&self, key: &str) -> AppResult<Option<Vec<u8>>>;
    async fn delete(&self, key: &str) -> AppResult<()>;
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
