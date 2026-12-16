//! 系统设置用例：读取、校验并持久化应用配置。

use std::sync::Arc;

use async_trait::async_trait;
use mview_domain::settings::AppSettings;
use mview_shared::error::{AppError, AppResult};

use crate::ports::SettingsRepository;

const SETTINGS_KEY: &str = "app_settings";

#[async_trait]
pub trait SettingsService: Send + Sync {
    async fn get(&self) -> AppResult<AppSettings>;
    async fn update(&self, settings: AppSettings) -> AppResult<AppSettings>;
}

pub struct SettingsServiceImpl {
    repo: Arc<dyn SettingsRepository>,
}

impl SettingsServiceImpl {
    pub fn new(repo: Arc<dyn SettingsRepository>) -> Self {
        Self { repo }
    }
}

#[async_trait]
impl SettingsService for SettingsServiceImpl {
    async fn get(&self) -> AppResult<AppSettings> {
        match self.repo.get(SETTINGS_KEY).await? {
            None => Ok(AppSettings::default()),
            Some(raw) => serde_json::from_str(&raw).map_err(|e| {
                AppError::internal(format!("stored settings are corrupted: {e}"))
            }),
        }
    }

    async fn update(&self, settings: AppSettings) -> AppResult<AppSettings> {
        settings
            .validate()
            .map_err(|e| AppError::new("VALIDATION_INVALID", e.to_string()))?;
        let raw = serde_json::to_string(&settings)
            .map_err(|e| AppError::internal(format!("failed to serialize settings: {e}")))?;
        self.repo.set(SETTINGS_KEY, &raw).await?;
        Ok(settings)
    }
}
