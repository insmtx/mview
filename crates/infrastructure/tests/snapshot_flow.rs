//! 快照端到端（服务 + 真实加密 + 真实文件 Vault + 内存 SQLite）安全测试。

use std::sync::Arc;

use async_trait::async_trait;
use mview_application::ports::{
    OperationLogRepository, RuntimeRepository, SnapshotCryptoPort, SnapshotRepository,
    SnapshotSource, SnapshotVault,
};
use mview_application::services::settings_service::SettingsService;
use mview_application::services::snapshot_service::{
    CreateSnapshotCommand, SnapshotService, SnapshotServiceImpl,
};
use mview_application::EventBus;
use mview_domain::browser::BrowserState;
use mview_domain::operation::OperationLog;
use mview_domain::runtime::RuntimeInstance;
use mview_domain::settings::AppSettings;
use mview_domain::snapshot::{SnapshotRecord, SnapshotStatus};
use mview_infrastructure::crypto::{SnapshotCrypto, SNAPSHOT_ALGORITHM};
use mview_infrastructure::database::{Db, SqliteSnapshotRepository};
use mview_infrastructure::filesystem::{AppPaths, FileSystemSnapshotVault};
use mview_shared::error::{AppError, AppResult};
use uuid::Uuid;

struct MockRuntimeRepo;

#[async_trait]
impl RuntimeRepository for MockRuntimeRepo {
    async fn find_active_for_session(
        &self,
        session_id: &str,
    ) -> AppResult<Option<RuntimeInstance>> {
        Ok(Some(RuntimeInstance {
            id: "rt-1".into(),
            session_id: session_id.into(),
            profile_id: "profile-1".into(),
            pid: Some(123),
            process_started_at: Some(1),
            exe_path: Some("/chrome".into()),
            chrome_version: None,
            profile_dir: "/tmp/profile".into(),
            debug_port: Some(9222),
            ws_endpoint: Some("ws://127.0.0.1:9222/devtools/browser/x".into()),
            state: BrowserState::Running,
            last_heartbeat_at: None,
            error_code: None,
            started_at: 1,
            stopped_at: None,
        }))
    }
    async fn find_active_for_profile(
        &self,
        _profile_id: &str,
    ) -> AppResult<Option<RuntimeInstance>> {
        Ok(None)
    }
    async fn latest_for_session(&self, _session_id: &str) -> AppResult<Option<RuntimeInstance>> {
        Ok(None)
    }
    async fn list_active(&self) -> AppResult<Vec<RuntimeInstance>> {
        Ok(vec![])
    }
    async fn list_latest(&self) -> AppResult<Vec<RuntimeInstance>> {
        Ok(vec![])
    }
    async fn save(&self, _instance: &RuntimeInstance) -> AppResult<()> {
        Ok(())
    }
}

struct MockSettings;

#[async_trait]
impl SettingsService for MockSettings {
    async fn get(&self) -> AppResult<AppSettings> {
        Ok(AppSettings::default())
    }
    async fn update(&self, settings: AppSettings) -> AppResult<AppSettings> {
        Ok(settings)
    }
}

struct MockSource;

#[async_trait]
impl SnapshotSource for MockSource {
    async fn collect(
        &self,
        session_id: &str,
        _target_id: &str,
        include_session_storage: bool,
    ) -> AppResult<Vec<u8>> {
        Ok(format!(
            r#"{{"version":1,"sessionId":"{session_id}","cookie":"secret-cookie","sessionStorage":{include_session_storage}}}"#
        )
        .into_bytes())
    }
}

#[derive(Default)]
struct MockLogs {
    entries: std::sync::Mutex<Vec<OperationLog>>,
}

#[async_trait]
impl OperationLogRepository for MockLogs {
    async fn append(&self, log: &OperationLog) -> AppResult<()> {
        self.entries.lock().unwrap().push(log.clone());
        Ok(())
    }
    async fn list(&self, _session_id: Option<&str>, _limit: u32) -> AppResult<Vec<OperationLog>> {
        Ok(self.entries.lock().unwrap().clone())
    }
}

struct Fixture {
    root: std::path::PathBuf,
    db: Db,
    vault: Arc<FileSystemSnapshotVault>,
    service: Arc<SnapshotServiceImpl>,
    logs: Arc<MockLogs>,
}

fn temp_root(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("mview-snapshot-{name}-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn fixture(name: &str) -> Fixture {
    let root = temp_root(name);
    let paths = AppPaths::new(&root);
    paths.ensure_layout().unwrap();
    let db = Db::open_in_memory().unwrap();
    db.with(|conn| {
        conn.execute(
            "INSERT INTO profiles (id, directory, size, created_at)
             VALUES ('profile-1', 'profiles/profile-1', 0, 1)",
            [],
        )
        .map_err(|e| AppError::new("SYSTEM_DATABASE_ERROR", format!("seed profile: {e}")))?;
        conn.execute(
            "INSERT INTO sessions (id, name, profile_id, created_at, updated_at)
             VALUES ('session-1', 'Session 1', 'profile-1', 1, 1)",
            [],
        )
        .map_err(|e| AppError::new("SYSTEM_DATABASE_ERROR", format!("seed session: {e}")))?;
        Ok(())
    })
    .unwrap();
    let records: Arc<dyn SnapshotRepository> = Arc::new(SqliteSnapshotRepository::new(db.clone()));
    let vault = Arc::new(FileSystemSnapshotVault::new(paths.clone()));
    let crypto: Arc<dyn SnapshotCryptoPort> = Arc::new(SnapshotCrypto::new());
    let source: Arc<dyn SnapshotSource> = Arc::new(MockSource);
    let runtimes: Arc<dyn RuntimeRepository> = Arc::new(MockRuntimeRepo);
    let settings: Arc<dyn SettingsService> = Arc::new(MockSettings);
    let logs = Arc::new(MockLogs::default());
    let service = Arc::new(SnapshotServiceImpl::new(
        records,
        vault.clone(),
        crypto,
        source,
        runtimes,
        settings,
        logs.clone(),
        EventBus::default(),
        "device-test",
        SNAPSHOT_ALGORITHM,
    ));
    Fixture {
        root,
        db,
        vault,
        service,
        logs,
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn command() -> CreateSnapshotCommand {
    CreateSnapshotCommand {
        session_id: "session-1".into(),
        target_id: "target-1".into(),
        include_session_storage: false,
        ttl_secs: None,
    }
}

#[tokio::test]
async fn create_redeem_once_and_destroy_blob() {
    let f = fixture("redeem");
    let ticket = f.service.create(command()).await.unwrap();
    assert!(ticket.token.starts_with("v1."));
    assert_eq!(ticket.algorithm, SNAPSHOT_ALGORITHM);

    // DB 不存储明文 Token 或密钥，只存 SHA-256 哈希
    let record: SnapshotRecord =
        f.db.with(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, session_id, status, blob_path, algorithm, size, token_hash,
                            expires_at, created_at, redeemed_at, destroyed_at
                     FROM snapshots WHERE id = ?1",
                )
                .unwrap();
            let row = stmt
                .query_row([&ticket.snapshot_id], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, i64>(5)?,
                        row.get::<_, String>(6)?,
                        row.get::<_, i64>(7)?,
                        row.get::<_, i64>(8)?,
                        row.get::<_, Option<i64>>(9)?,
                        row.get::<_, Option<i64>>(10)?,
                    ))
                })
                .unwrap();
            Ok(SnapshotRecord {
                id: row.0,
                session_id: row.1,
                status: match row.2.as_str() {
                    "ready" => SnapshotStatus::Ready,
                    _ => SnapshotStatus::Redeeming,
                },
                blob_path: row.3,
                algorithm: row.4,
                size: row.5 as u64,
                token_hash: row.6,
                expires_at: row.7,
                created_at: row.8,
                redeemed_at: row.9,
                destroyed_at: row.10,
            })
        })
        .unwrap();
    assert_ne!(record.token_hash, ticket.token);
    assert_eq!(record.token_hash.len(), 64);
    assert!(!record.token_hash.contains(ticket.token.as_str()));

    // 密文文件不含明文 Cookie
    let ciphertext = f.vault.read_ciphertext(&record.blob_path).await.unwrap();
    assert!(!ciphertext.windows(13).any(|w| w == &b"secret-cookie"[..]));

    // 首次兑换成功并销毁密文
    let plaintext = f.service.redeem(&ticket.token).await.unwrap();
    let text = String::from_utf8(plaintext).unwrap();
    assert!(text.contains("secret-cookie"));
    assert_eq!(
        f.vault
            .read_ciphertext(&record.blob_path)
            .await
            .unwrap_err()
            .code,
        "SNAPSHOT_GONE"
    );
    assert_eq!(
        f.service.status(&ticket.snapshot_id).await.unwrap(),
        SnapshotStatus::Redeemed
    );

    // 同一令牌第二次读取返回 SNAPSHOT_GONE
    let second = f.service.redeem(&ticket.token).await.unwrap_err();
    assert_eq!(second.code, "SNAPSHOT_GONE");

    // 错误令牌拒绝
    let wrong = f
        .service
        .redeem("v1.wrong.0000000000000000000000000000000000000000000000000000000000000000")
        .await
        .unwrap_err();
    assert_eq!(wrong.code, "SNAPSHOT_GONE");

    // 审计日志不含 Token / Cookie
    for entry in f.logs.entries.lock().unwrap().iter() {
        assert!(!entry.message.contains(ticket.token.as_str()));
        assert!(!entry.message.contains("secret-cookie"));
    }
}

#[tokio::test]
async fn concurrent_redemption_is_at_most_once() {
    let f = fixture("concurrent");
    let ticket = f.service.create(command()).await.unwrap();
    let token = ticket.token.clone();
    let service = f.service.clone();
    let (a, b) = tokio::join!(service.redeem(&token), service.redeem(&token),);
    let successes = [a.is_ok(), b.is_ok()].iter().filter(|ok| **ok).count();
    assert_eq!(successes, 1);
    let loser = if a.is_err() {
        a.err().unwrap()
    } else {
        b.err().unwrap()
    };
    assert_eq!(loser.code, "SNAPSHOT_GONE");
}

#[tokio::test]
async fn tampered_ciphertext_fails_and_is_destroyed() {
    let f = fixture("tamper");
    let ticket = f.service.create(command()).await.unwrap();
    let record_path =
        f.db.with(|conn| {
            let path: String = conn
                .query_row(
                    "SELECT blob_path FROM snapshots WHERE id = ?1",
                    [&ticket.snapshot_id],
                    |r| r.get(0),
                )
                .unwrap();
            Ok(path)
        })
        .unwrap();
    let full = f.root.join(&record_path);
    let mut bytes = std::fs::read(&full).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 0x01;
    std::fs::write(&full, bytes).unwrap();

    let err = f.service.redeem(&ticket.token).await.unwrap_err();
    assert_eq!(err.code, "SNAPSHOT_GONE");
    assert!(!full.exists());
    assert_eq!(
        f.service.status(&ticket.snapshot_id).await.unwrap(),
        SnapshotStatus::Destroyed
    );
}

#[tokio::test]
async fn ttl_expiry_purges_and_destroys() {
    let f = fixture("ttl");
    let mut cmd = command();
    cmd.ttl_secs = Some(1);
    let ticket = f.service.create(cmd).await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(1100)).await;

    let purged = f.service.purge_expired().await.unwrap();
    assert_eq!(purged, 1);
    assert_eq!(
        f.service.status(&ticket.snapshot_id).await.unwrap(),
        SnapshotStatus::Expired
    );
    let err = f.service.redeem(&ticket.token).await.unwrap_err();
    assert_eq!(err.code, "SNAPSHOT_EXPIRED");
}

#[tokio::test]
async fn rejects_ttl_above_limit() {
    let f = fixture("ttl-limit");
    let mut cmd = command();
    cmd.ttl_secs = Some(999_999);
    let err = f.service.create(cmd).await.unwrap_err();
    assert_eq!(err.code, "VALIDATION_INVALID");
}
