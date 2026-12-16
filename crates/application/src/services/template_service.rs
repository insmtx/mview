//! 会话模板用例：CRUD、模板实例化、导入导出（前向兼容，不含 Cookie）。

use std::sync::Arc;

use async_trait::async_trait;
use mview_domain::session::Session;
use mview_domain::template::{SessionTemplate, CURRENT_TEMPLATE_SCHEMA_VERSION};
use mview_shared::error::{AppError, AppResult};
use uuid::Uuid;

use crate::commands::{CreateSessionCommand, SaveTemplateCommand};
use crate::ports::TemplateRepository;
use crate::services::session_service::SessionService;

#[async_trait]
pub trait TemplateService: Send + Sync {
    async fn save(&self, command: SaveTemplateCommand) -> AppResult<SessionTemplate>;
    async fn get(&self, id: &str) -> AppResult<Option<SessionTemplate>>;
    async fn list(&self) -> AppResult<Vec<SessionTemplate>>;
    async fn delete(&self, id: &str) -> AppResult<()>;
    async fn instantiate(&self, template_id: &str, session_name: &str) -> AppResult<Session>;
    async fn export_template(&self, id: &str) -> AppResult<String>;
    async fn import_template(&self, json: &str) -> AppResult<SessionTemplate>;
}

pub struct TemplateServiceImpl {
    templates: Arc<dyn TemplateRepository>,
    sessions: Arc<dyn SessionService>,
}

impl TemplateServiceImpl {
    pub fn new(templates: Arc<dyn TemplateRepository>, sessions: Arc<dyn SessionService>) -> Self {
        Self {
            templates,
            sessions,
        }
    }

    async fn ensure_exists(&self, id: &str) -> AppResult<SessionTemplate> {
        self.templates
            .get(id)
            .await?
            .ok_or_else(|| AppError::new("TEMPLATE_NOT_FOUND", "template not found"))
    }
}

#[async_trait]
impl TemplateService for TemplateServiceImpl {
    async fn save(&self, command: SaveTemplateCommand) -> AppResult<SessionTemplate> {
        let id = command
            .id
            .filter(|id| !id.trim().is_empty())
            .unwrap_or_else(|| Uuid::new_v4().to_string());
        let template = SessionTemplate {
            id,
            name: command.name.trim().to_string(),
            description: command.description,
            proxy_id: command.proxy_id,
            extension_ids: command.extension_ids,
            launch_config: command.launch_config,
            tags: command.tags,
            schema_version: CURRENT_TEMPLATE_SCHEMA_VERSION,
        };
        template
            .validate()
            .map_err(|e| AppError::new("VALIDATION_INVALID", e.to_string()))?;
        self.templates.save(&template).await?;
        Ok(template)
    }

    async fn get(&self, id: &str) -> AppResult<Option<SessionTemplate>> {
        self.templates.get(id).await
    }

    async fn list(&self) -> AppResult<Vec<SessionTemplate>> {
        self.templates.list().await
    }

    async fn delete(&self, id: &str) -> AppResult<()> {
        self.ensure_exists(id).await?;
        self.templates.delete(id).await
    }

    async fn instantiate(&self, template_id: &str, session_name: &str) -> AppResult<Session> {
        let template = self.ensure_exists(template_id).await?;
        self.sessions
            .create(CreateSessionCommand {
                name: session_name.to_string(),
                note: template.description.clone().unwrap_or_default(),
                start_url: template.launch_config.start_url.clone().unwrap_or_default(),
                group_id: None,
                tags: template.tags.clone(),
                template_id: Some(template.id.clone()),
                proxy_id: template.proxy_id.clone(),
                extension_ids: template.extension_ids.clone(),
                ua_override: None,
            })
            .await
    }

    async fn export_template(&self, id: &str) -> AppResult<String> {
        let template = self.ensure_exists(id).await?;
        serde_json::to_string_pretty(&template)
            .map_err(|e| AppError::internal(format!("failed to serialize template: {e}")))
    }

    async fn import_template(&self, json: &str) -> AppResult<SessionTemplate> {
        // 先检查 schemaVersion，版本过新明确拒绝。
        let value: serde_json::Value = serde_json::from_str(json).map_err(|e| {
            AppError::new("VALIDATION_INVALID", format!("invalid template json: {e}"))
        })?;
        if let Some(version) = value.get("schemaVersion").and_then(|v| v.as_u64()) {
            if version > CURRENT_TEMPLATE_SCHEMA_VERSION as u64 {
                return Err(AppError::new(
                    "TEMPLATE_SCHEMA_TOO_NEW",
                    format!(
                        "template schemaVersion {} is newer than supported {}",
                        version, CURRENT_TEMPLATE_SCHEMA_VERSION
                    ),
                ));
            }
        }
        // 未知字段自动忽略；缺失字段使用类型默认值/校验补全。
        let mut template: SessionTemplate = serde_json::from_value(value).map_err(|e| {
            AppError::new(
                "VALIDATION_INVALID",
                format!("invalid template payload: {e}"),
            )
        })?;
        if template.schema_version == 0 {
            template.schema_version = CURRENT_TEMPLATE_SCHEMA_VERSION;
        }
        template
            .validate()
            .map_err(|e| AppError::new("VALIDATION_INVALID", e.to_string()))?;

        // 导入到当前主机时生成新 ID，避免与已有模板冲突。
        let requested_id = template.id.trim().to_string();
        if requested_id.is_empty() || self.templates.get(&requested_id).await?.is_some() {
            template.id = Uuid::new_v4().to_string();
        }
        self.templates.save(&template).await?;
        Ok(template)
    }
}
