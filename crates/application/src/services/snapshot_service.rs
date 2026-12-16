//! 快照用例：显式触发采集 → 加密写入 Vault → 一次性令牌 → at-most-once 兑换销毁。

use std::sync::Arc;

use async_trait::async_trait;
use mview_domain::browser::BrowserState;
use mview_domain::events::DomainEvent;
use mview_domain::snapshot::{
    SnapshotRecord, SnapshotStatus, DEFAULT_SNAPSHOT_TTL_SECS, MAX_SNAPSHOT_TTL_SECS,
};
use mview_shared::error::{AppError, AppResult};
use mview_shared::now_unix_secs;
use uuid::Uuid;
use zeroize::Zeroize;

use crate::events::EventBus;
use crate::ports::{
    OperationLogRepository, RuntimeRepository, SnapshotCryptoPort, SnapshotRepository,
    SnapshotSource, SnapshotVault,
};
use crate::services::audit::record_operation;
use crate::services::settings_service::SettingsService;

#[derive(Debug, Clone)]
pub struct CreateSnapshotCommand {
    pub session_id: String,
    pub target_id: String,
    pub include_session_storage: bool,
    pub ttl_secs: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct SnapshotTicket {
    pub snapshot_id: String,
    pub expires_at: i64,
    /// 仅返回给触发方一次，不落库、不落日志。
    pub token: String,
    pub deep_link: String,
    pub algorithm: String,
}

#[async_trait]
pub trait SnapshotService: Send + Sync {
    async fn create(&self, command: CreateSnapshotCommand) -> AppResult<SnapshotTicket>;
    /// at-most-once：校验令牌 → 原子标记 redeeming → 返回密文 → 销毁密文文件。
    async fn redeem(&self, token: &str) -> AppResult<Vec<u8>>;
    /// 过期清理：启动时与后台定时任务调用。
    async fn purge_expired(&self) -> AppResult<usize>;
    async fn status(&self, snapshot_id: &str) -> AppResult<SnapshotStatus>;
    async fn list(&self, session_id: Option<&str>) -> AppResult<Vec<SnapshotRecord>>;
}

pub struct SnapshotServiceImpl {
    records: Arc<dyn SnapshotRepository>,
    vault: Arc<dyn SnapshotVault>,
    crypto: Arc<dyn SnapshotCryptoPort>,
    source: Arc<dyn SnapshotSource>,
    runtimes: Arc<dyn RuntimeRepository>,
    settings: Arc<dyn SettingsService>,
    logs: Arc<dyn OperationLogRepository>,
    events: EventBus,
    device_id: String,
    algorithm: String,
}

impl SnapshotServiceImpl {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        records: Arc<dyn SnapshotRepository>,
        vault: Arc<dyn SnapshotVault>,
        crypto: Arc<dyn SnapshotCryptoPort>,
        source: Arc<dyn SnapshotSource>,
        runtimes: Arc<dyn RuntimeRepository>,
        settings: Arc<dyn SettingsService>,
        logs: Arc<dyn OperationLogRepository>,
        events: EventBus,
        device_id: impl Into<String>,
        algorithm: impl Into<String>,
    ) -> Self {
        Self {
            records,
            vault,
            crypto,
            source,
            runtimes,
            settings,
            logs,
            events,
            device_id: device_id.into(),
            algorithm: algorithm.into(),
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

    fn publish(&self, snapshot_id: &str, status: SnapshotStatus) {
        self.events.publish(DomainEvent::SnapshotChanged {
            snapshot_id: snapshot_id.to_string(),
            status,
        });
    }

    fn aad(&self, snapshot_id: &str, expires_at: i64) -> String {
        format!("{snapshot_id}|{}|{expires_at}", self.device_id)
    }
}

#[async_trait]
impl SnapshotService for SnapshotServiceImpl {
    async fn create(&self, command: CreateSnapshotCommand) -> AppResult<SnapshotTicket> {
        let runtime = self
            .runtimes
            .find_active_for_session(&command.session_id)
            .await?
            .ok_or_else(|| {
                AppError::new(
                    "RUNTIME_STATE_INVALID",
                    "snapshot requires a running session",
                )
            })?;
        if runtime.state != BrowserState::Running {
            return Err(AppError::new(
                "RUNTIME_STATE_INVALID",
                "snapshot requires a running session",
            ));
        }

        let ttl = match command.ttl_secs {
            Some(ttl) => ttl,
            None => {
                let settings = self.settings.get().await?;
                if settings.snapshot_ttl_secs <= 0 {
                    DEFAULT_SNAPSHOT_TTL_SECS
                } else {
                    settings.snapshot_ttl_secs
                }
            }
        };
        if ttl <= 0 || ttl > MAX_SNAPSHOT_TTL_SECS {
            return Err(AppError::new(
                "VALIDATION_INVALID",
                format!("snapshot ttl must be between 1 and {MAX_SNAPSHOT_TTL_SECS} seconds"),
            ));
        }

        let snapshot_id = Uuid::new_v4().to_string();
        let now = now_unix_secs();
        let expires_at = now + ttl;

        // 采集结果仅在内存中处理；失败直接返回，不写明文文件。
        let mut plaintext = self
            .source
            .collect(
                &command.session_id,
                &command.target_id,
                command.include_session_storage,
            )
            .await?;

        let mut key = self.crypto.generate_key()?;
        let aad = self.aad(&snapshot_id, expires_at);
        let encrypt_result = self.crypto.encrypt(&key, &plaintext, aad.as_bytes());
        plaintext.zeroize();
        let token = format!("v1.{snapshot_id}.{}", hex_encode(&key));
        key.zeroize();
        let ciphertext = encrypt_result?;

        let token_hash = self.crypto.hash_token(&token);
        let blob_path = self
            .vault
            .write_ciphertext(&snapshot_id, &ciphertext)
            .await?;
        let record = SnapshotRecord {
            id: snapshot_id.clone(),
            session_id: command.session_id.clone(),
            status: SnapshotStatus::Ready,
            blob_path,
            algorithm: self.algorithm.clone(),
            size: ciphertext.len() as u64,
            token_hash,
            expires_at,
            created_at: now,
            redeemed_at: None,
            destroyed_at: None,
        };
        if let Err(err) = self.records.save(&record).await {
            // 补偿：元数据写入失败时销毁已写入的密文。
            let _ = self.vault.destroy(&record.blob_path).await;
            return Err(err);
        }
        self.publish(&snapshot_id, SnapshotStatus::Ready);
        self.log(
            &command.session_id,
            "snapshot.create",
            "success",
            &format!("snapshot created (expiresAt={expires_at})"),
        )
        .await;
        Ok(SnapshotTicket {
            snapshot_id: snapshot_id.clone(),
            expires_at,
            deep_link: format!("mview://snapshot/redeem?token={token}"),
            token,
            algorithm: self.algorithm.clone(),
        })
    }

    async fn redeem(&self, token: &str) -> AppResult<Vec<u8>> {
        let (snapshot_id, mut key) = parse_token(token)
            .ok_or_else(|| AppError::new("SNAPSHOT_GONE", "snapshot is unavailable"))?;
        let result = self.redeem_inner(&snapshot_id, &key, token).await;
        key.zeroize();
        result
    }

    async fn purge_expired(&self) -> AppResult<usize> {
        let now = now_unix_secs();
        let expired = self.records.list_expired(now).await?;
        let mut purged = 0usize;
        for record in expired {
            self.vault.destroy(&record.blob_path).await?;
            self.records.mark_expired(&record.id).await?;
            self.publish(&record.id, SnapshotStatus::Expired);
            self.log(
                &record.session_id,
                "snapshot.expire",
                "success",
                "expired snapshot destroyed",
            )
            .await;
            purged += 1;
        }
        Ok(purged)
    }

    async fn status(&self, snapshot_id: &str) -> AppResult<SnapshotStatus> {
        let record = self
            .records
            .get(snapshot_id)
            .await?
            .ok_or_else(|| AppError::new("SNAPSHOT_NOT_FOUND", "snapshot not found"))?;
        Ok(record.status)
    }

    async fn list(&self, session_id: Option<&str>) -> AppResult<Vec<SnapshotRecord>> {
        self.records.list(session_id).await
    }
}

impl SnapshotServiceImpl {
    async fn redeem_inner(&self, snapshot_id: &str, key: &[u8], token: &str) -> AppResult<Vec<u8>> {
        let token_hash = self.crypto.hash_token(token);
        let record = self
            .records
            .find_by_token_hash(&token_hash)
            .await?
            .ok_or_else(|| AppError::new("SNAPSHOT_GONE", "snapshot is unavailable"))?;
        if record.id != snapshot_id {
            return Err(AppError::new("SNAPSHOT_GONE", "snapshot is unavailable"));
        }
        match record.status {
            SnapshotStatus::Ready => {}
            SnapshotStatus::Expired => {
                return Err(AppError::new("SNAPSHOT_EXPIRED", "snapshot has expired"));
            }
            _ => return Err(AppError::new("SNAPSHOT_GONE", "snapshot is unavailable")),
        }

        let now = now_unix_secs();
        if now > record.expires_at {
            let _ = self.vault.destroy(&record.blob_path).await;
            let _ = self.records.mark_expired(&record.id).await;
            self.publish(&record.id, SnapshotStatus::Expired);
            self.log(
                &record.session_id,
                "snapshot.expire",
                "success",
                "expired snapshot destroyed on redeem",
            )
            .await;
            return Err(AppError::new("SNAPSHOT_EXPIRED", "snapshot has expired"));
        }

        // 原子抢占：并发兑换仅有一个成功。
        if !self.records.mark_redeeming(&record.id).await? {
            return Err(AppError::new("SNAPSHOT_GONE", "snapshot is unavailable"));
        }
        self.publish(&record.id, SnapshotStatus::Redeeming);

        let ciphertext = match self.vault.read_ciphertext(&record.blob_path).await {
            Ok(bytes) => bytes,
            Err(err) => {
                let _ = self.records.mark_destroyed(&record.id).await;
                self.publish(&record.id, SnapshotStatus::Destroyed);
                return Err(err);
            }
        };
        let aad = self.aad(&record.id, record.expires_at);
        let plaintext = match self.crypto.decrypt(key, &ciphertext, aad.as_bytes()) {
            Ok(bytes) => bytes,
            Err(err) => {
                let _ = self.vault.destroy(&record.blob_path).await;
                let _ = self.records.mark_destroyed(&record.id).await;
                self.publish(&record.id, SnapshotStatus::Destroyed);
                self.log(
                    &record.session_id,
                    "snapshot.redeem",
                    "failed",
                    "snapshot verification failed",
                )
                .await;
                return Err(err);
            }
        };

        if let Err(err) = self.vault.destroy(&record.blob_path).await {
            let _ = self.records.mark_destroyed(&record.id).await;
            self.publish(&record.id, SnapshotStatus::Destroyed);
            return Err(err);
        }
        self.records.mark_redeemed(&record.id).await?;
        self.publish(&record.id, SnapshotStatus::Redeemed);
        self.log(
            &record.session_id,
            "snapshot.redeem",
            "success",
            "snapshot redeemed and destroyed",
        )
        .await;
        Ok(plaintext)
    }
}

fn parse_token(token: &str) -> Option<(String, Vec<u8>)> {
    let parts: Vec<&str> = token.split('.').collect();
    if parts.len() != 3 || parts[0] != "v1" || parts[1].is_empty() {
        return None;
    }
    let key = decode_hex(parts[2])?;
    if key.len() != 32 {
        return None;
    }
    Some((parts[1].to_string(), key))
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(out, "{b:02x}");
    }
    out
}

fn decode_hex(text: &str) -> Option<Vec<u8>> {
    if text.len() & 1 == 1 {
        return None;
    }
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.chunks_exact(2) {
        let hi = hex_value(pair[0])?;
        let lo = hex_value(pair[1])?;
        out.push((hi << 4) | lo);
    }
    Some(out)
}

fn hex_value(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}
