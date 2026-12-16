//! Session 用例：创建、修改、克隆、删除、查询。
//!
//! 规则：删除会话 ≠ 删除 Profile；运行中会话不可删除/克隆；克隆为源会话创建独立
//! Profile 与新 Session；元数据写入与目录操作采用补偿事务。

use std::sync::Arc;

use async_trait::async_trait;
use mview_domain::session::{Session, SessionGroup};
use mview_shared::error::{AppError, AppResult};
use mview_shared::now_unix_secs;
use uuid::Uuid;

use crate::commands::{
    CloneSessionCommand, CreateGroupCommand, CreateSessionCommand, DeleteSessionOptions,
    SessionQuery, UpdateSessionCommand,
};
use crate::ports::{
    GroupRepository, OperationLogRepository, RuntimeQuery, SessionRepository, TemplateRepository,
};
use crate::services::audit::record_operation;
use crate::services::profile_service::ProfileService;

#[async_trait]
pub trait SessionService: Send + Sync {
    async fn create(&self, command: CreateSessionCommand) -> AppResult<Session>;
    async fn update(&self, id: &str, command: UpdateSessionCommand) -> AppResult<Session>;
    async fn clone_session(&self, id: &str, command: CloneSessionCommand) -> AppResult<Session>;
    async fn delete(&self, id: &str, options: DeleteSessionOptions) -> AppResult<()>;
    async fn get(&self, id: &str) -> AppResult<Option<Session>>;
    async fn list(&self, query: SessionQuery) -> AppResult<Vec<Session>>;

    // 分组管理（阶段二基础）
    async fn list_groups(&self) -> AppResult<Vec<SessionGroup>>;
    async fn create_group(&self, command: CreateGroupCommand) -> AppResult<SessionGroup>;
    async fn delete_group(&self, id: &str) -> AppResult<()>;

    /// 导出会话配置（仅配置，不含 Cookie / 浏览器身份数据）。
    async fn export_session(&self, id: &str) -> AppResult<String>;
    /// 导入会话配置：在本地创建新 Profile 与会话；未知字段忽略，版本过新拒绝。
    async fn import_session(&self, json: &str) -> AppResult<Session>;
}

/// 会话导出载荷（配置白名单，不含任何浏览器敏感数据）。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct SessionExportPayload {
    #[serde(default = "session_export_schema_version")]
    schema_version: u32,
    #[serde(default)]
    name: String,
    #[serde(default)]
    note: String,
    #[serde(default)]
    start_url: String,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    ua_override: Option<String>,
}

fn session_export_schema_version() -> u32 {
    1
}

pub struct SessionServiceImpl {
    sessions: Arc<dyn SessionRepository>,
    groups: Arc<dyn GroupRepository>,
    templates: Arc<dyn TemplateRepository>,
    profiles: Arc<dyn ProfileService>,
    runtime: Arc<dyn RuntimeQuery>,
    logs: Arc<dyn OperationLogRepository>,
}

impl SessionServiceImpl {
    pub fn new(
        sessions: Arc<dyn SessionRepository>,
        groups: Arc<dyn GroupRepository>,
        templates: Arc<dyn TemplateRepository>,
        profiles: Arc<dyn ProfileService>,
        runtime: Arc<dyn RuntimeQuery>,
        logs: Arc<dyn OperationLogRepository>,
    ) -> Self {
        Self {
            sessions,
            groups,
            templates,
            profiles,
            runtime,
            logs,
        }
    }

    async fn log(&self, session_id: Option<&str>, operation: &str, status: &str, msg: &str) {
        record_operation(self.logs.as_ref(), session_id, operation, status, msg).await;
    }
}

#[async_trait]
impl SessionService for SessionServiceImpl {
    async fn create(&self, mut command: CreateSessionCommand) -> AppResult<Session> {
        let trimmed_name = command.name.trim().to_string();
        command.name = if trimmed_name.is_empty() {
            "未命名会话".to_string()
        } else {
            trimmed_name
        };
        Session::validate_name(&command.name)
            .map_err(|e| AppError::new("VALIDATION_INVALID", e.to_string()))?;
        command.start_url = command.start_url.trim().to_string();
        Session::validate_start_url(&command.start_url)
            .map_err(|e| AppError::new("VALIDATION_INVALID", e.to_string()))?;

        // 模板复用：校验模板存在，并补齐未显式提供的配置。
        if let Some(template_id) = &command.template_id {
            let template = self
                .templates
                .get(template_id)
                .await?
                .ok_or_else(|| AppError::new("TEMPLATE_NOT_FOUND", "template not found"))?;
            if command.proxy_id.is_none() {
                command.proxy_id = template.proxy_id.clone();
            }
            if command.extension_ids.is_empty() {
                command.extension_ids = template.extension_ids.clone();
            }
            if command.tags.is_empty() {
                command.tags = template.tags.clone();
            }
        }

        let profile = self.profiles.create_profile().await?;
        let now = now_unix_secs();
        let session = Session {
            id: Uuid::new_v4().to_string(),
            name: command.name,
            note: command.note,
            start_url: command.start_url,
            group_id: command.group_id,
            tags: command.tags,
            profile_id: profile.id.clone(),
            proxy_id: command.proxy_id,
            template_id: command.template_id,
            extension_ids: command.extension_ids,
            ua_override: command.ua_override,
            created_at: now,
            updated_at: now,
        };
        session
            .validate()
            .map_err(|e| AppError::new("VALIDATION_INVALID", e.to_string()))?;

        if let Err(err) = self.sessions.save(&session).await {
            // 补偿事务：回滚新创建的 Profile 目录与记录。
            let _ = self.profiles.delete_profile(&profile.id, true).await;
            self.log(
                None,
                "session.create",
                "failed",
                &format!("failed to persist session metadata: {}", err.code),
            )
            .await;
            return Err(err);
        }

        self.log(
            Some(&session.id),
            "session.create",
            "success",
            &format!("created session '{}'", session.name),
        )
        .await;
        Ok(session)
    }

    async fn update(&self, id: &str, command: UpdateSessionCommand) -> AppResult<Session> {
        let mut session = self
            .sessions
            .get(id)
            .await?
            .ok_or_else(|| AppError::new("SESSION_NOT_FOUND", "session not found"))?;

        if let Some(name) = command.name {
            Session::validate_name(&name)
                .map_err(|e| AppError::new("VALIDATION_INVALID", e.to_string()))?;
            session.name = name.trim().to_string();
        }
        if let Some(note) = command.note {
            session.note = note;
        }
        if let Some(start_url) = command.start_url {
            let start_url = start_url.trim().to_string();
            Session::validate_start_url(&start_url)
                .map_err(|e| AppError::new("VALIDATION_INVALID", e.to_string()))?;
            session.start_url = start_url;
        }
        if let Some(group_id) = command.group_id {
            if let Some(gid) = &group_id {
                if !self
                    .groups
                    .list_groups()
                    .await?
                    .iter()
                    .any(|g| &g.id == gid)
                {
                    return Err(AppError::new("VALIDATION_NOT_FOUND", "group not found"));
                }
            }
            session.group_id = group_id;
        }
        if let Some(tags) = command.tags {
            session.tags = tags;
        }
        if let Some(proxy_id) = command.proxy_id {
            session.proxy_id = proxy_id;
        }
        if let Some(extensions) = command.extension_ids {
            session.extension_ids = extensions;
        }
        session.updated_at = now_unix_secs();
        session
            .validate()
            .map_err(|e| AppError::new("VALIDATION_INVALID", e.to_string()))?;

        self.sessions.save(&session).await?;
        self.log(
            Some(&session.id),
            "session.update",
            "success",
            "updated session metadata",
        )
        .await;
        Ok(session)
    }

    async fn clone_session(&self, id: &str, command: CloneSessionCommand) -> AppResult<Session> {
        let source = self
            .sessions
            .get(id)
            .await?
            .ok_or_else(|| AppError::new("SESSION_NOT_FOUND", "session not found"))?;

        if self.runtime.is_session_active(&source.id).await?
            || self.runtime.is_profile_active(&source.profile_id).await?
        {
            return Err(AppError::new(
                "SESSION_ALREADY_RUNNING",
                "session is running; stop it before cloning",
            ));
        }

        let name = command
            .new_name
            .unwrap_or_else(|| format!("{} (副本)", source.name));
        Session::validate_name(&name)
            .map_err(|e| AppError::new("VALIDATION_INVALID", e.to_string()))?;

        let profile = self.profiles.clone_profile(&source.profile_id).await?;
        let now = now_unix_secs();
        let cloned = Session {
            id: Uuid::new_v4().to_string(),
            name: name.trim().to_string(),
            note: source.note.clone(),
            start_url: source.start_url.clone(),
            group_id: source.group_id.clone(),
            tags: source.tags.clone(),
            profile_id: profile.id.clone(),
            proxy_id: source.proxy_id.clone(),
            template_id: source.template_id.clone(),
            extension_ids: source.extension_ids.clone(),
            ua_override: source.ua_override.clone(),
            created_at: now,
            updated_at: now,
        };

        if let Err(err) = self.sessions.save(&cloned).await {
            let _ = self.profiles.delete_profile(&profile.id, true).await;
            return Err(err);
        }

        self.log(
            Some(&cloned.id),
            "session.clone",
            "success",
            &format!("cloned session from {}", source.id),
        )
        .await;
        Ok(cloned)
    }

    async fn delete(&self, id: &str, options: DeleteSessionOptions) -> AppResult<()> {
        if !options.confirmed {
            return Err(AppError::new(
                "VALIDATION_INVALID",
                "session deletion requires explicit confirmation",
            ));
        }
        let session = self
            .sessions
            .get(id)
            .await?
            .ok_or_else(|| AppError::new("SESSION_NOT_FOUND", "session not found"))?;

        if self.runtime.is_session_active(&session.id).await? {
            return Err(AppError::new(
                "SESSION_ALREADY_RUNNING",
                "running session cannot be deleted; stop it first",
            ));
        }
        if self.runtime.is_profile_active(&session.profile_id).await? {
            return Err(AppError::new(
                "PROFILE_BUSY",
                "session profile is currently in use",
            ));
        }

        self.sessions.delete(&session.id).await?;
        self.log(
            Some(&session.id),
            "session.delete",
            "success",
            "deleted session metadata",
        )
        .await;

        if options.remove_profile_directory {
            if let Err(err) = self
                .profiles
                .delete_profile(&session.profile_id, true)
                .await
            {
                self.log(
                    Some(&session.id),
                    "profile.delete",
                    "failed",
                    &format!("profile cleanup failed (retryable): {}", err.code),
                )
                .await;
                return Err(err);
            }
            self.log(
                Some(&session.id),
                "profile.delete",
                "success",
                "removed profile directory and metadata",
            )
            .await;
        }
        Ok(())
    }

    async fn get(&self, id: &str) -> AppResult<Option<Session>> {
        self.sessions.get(id).await
    }

    async fn list(&self, query: SessionQuery) -> AppResult<Vec<Session>> {
        if let Some(state) = &query.state {
            let valid = [
                "starting",
                "running",
                "stopping",
                "crashed",
                "recovering",
                "error",
                "stopped",
            ];
            if !state.is_empty() && !valid.contains(&state.as_str()) {
                return Err(AppError::new(
                    "VALIDATION_INVALID",
                    format!("unknown session state filter: {state}"),
                ));
            }
        }
        self.sessions.list(&query).await
    }

    async fn list_groups(&self) -> AppResult<Vec<SessionGroup>> {
        self.groups.list_groups().await
    }

    async fn create_group(&self, command: CreateGroupCommand) -> AppResult<SessionGroup> {
        let name = command.name.trim();
        if name.is_empty() {
            return Err(AppError::new(
                "VALIDATION_INVALID",
                "group name must not be empty",
            ));
        }
        if self
            .groups
            .list_groups()
            .await?
            .iter()
            .any(|g| g.name == name)
        {
            return Err(AppError::new(
                "VALIDATION_CONFLICT",
                "group name already exists",
            ));
        }
        let group = SessionGroup {
            id: Uuid::new_v4().to_string(),
            name: name.to_string(),
            sort_order: command.sort_order,
        };
        self.groups.save_group(&group).await?;
        Ok(group)
    }

    async fn delete_group(&self, id: &str) -> AppResult<()> {
        if !self.groups.list_groups().await?.iter().any(|g| g.id == id) {
            return Err(AppError::new("VALIDATION_NOT_FOUND", "group not found"));
        }
        self.groups.delete_group(id).await
    }

    async fn export_session(&self, id: &str) -> AppResult<String> {
        let session = self
            .sessions
            .get(id)
            .await?
            .ok_or_else(|| AppError::new("SESSION_NOT_FOUND", "session not found"))?;
        let payload = SessionExportPayload {
            schema_version: 1,
            name: session.name,
            note: session.note,
            start_url: session.start_url,
            tags: session.tags,
            ua_override: session.ua_override,
        };
        serde_json::to_string_pretty(&payload)
            .map_err(|e| AppError::internal(format!("failed to serialize session: {e}")))
    }

    async fn import_session(&self, json: &str) -> AppResult<Session> {
        let value: serde_json::Value = serde_json::from_str(json).map_err(|e| {
            AppError::new("VALIDATION_INVALID", format!("invalid session json: {e}"))
        })?;
        if let Some(version) = value.get("schemaVersion").and_then(|v| v.as_u64()) {
            if version > 1 {
                return Err(AppError::new(
                    "VALIDATION_INVALID",
                    format!("session export schemaVersion {version} is newer than supported 1"),
                ));
            }
        }
        // 未知字段忽略；缺失字段使用默认值，随后经领域校验补全。
        let payload: SessionExportPayload = serde_json::from_value(value).map_err(|e| {
            AppError::new(
                "VALIDATION_INVALID",
                format!("invalid session payload: {e}"),
            )
        })?;
        self.create(CreateSessionCommand {
            name: payload.name,
            note: payload.note,
            start_url: payload.start_url,
            group_id: None,
            tags: payload.tags,
            template_id: None,
            proxy_id: None,
            extension_ids: Vec::new(),
            ua_override: payload.ua_override,
        })
        .await
    }
}
