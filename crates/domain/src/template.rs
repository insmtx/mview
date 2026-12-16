//! 会话模板：可复用配置集合，不含 Cookie / 登录态 / 缓存。

use serde::{Deserialize, Serialize};

pub const CURRENT_TEMPLATE_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchConfig {
    pub window_width: Option<u32>,
    pub window_height: Option<u32>,
    pub start_url: Option<String>,
    #[serde(default)]
    pub extra_args: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionTemplate {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub proxy_id: Option<String>,
    #[serde(default)]
    pub extension_ids: Vec<String>,
    #[serde(default)]
    pub launch_config: LaunchConfig,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
}

fn default_schema_version() -> u32 {
    CURRENT_TEMPLATE_SCHEMA_VERSION
}

impl SessionTemplate {
    pub fn validate(&self) -> Result<(), crate::DomainError> {
        if self.name.trim().is_empty() {
            return Err(crate::DomainError::Validation(
                "template name must not be empty".into(),
            ));
        }
        if self.schema_version == 0 {
            return Err(crate::DomainError::Validation(
                "template schemaVersion must be greater than zero".into(),
            ));
        }
        if self.schema_version > CURRENT_TEMPLATE_SCHEMA_VERSION {
            return Err(crate::DomainError::Validation(format!(
                "unsupported template schemaVersion {} (latest supported: {})",
                self.schema_version, CURRENT_TEMPLATE_SCHEMA_VERSION
            )));
        }
        if let Some(cfg) = &self.launch_config.window_size() {
            if cfg.0 == 0 || cfg.1 == 0 {
                return Err(crate::DomainError::Validation(
                    "window size must be greater than zero".into(),
                ));
            }
        }
        for arg in &self.launch_config.extra_args {
            if arg.trim().is_empty() {
                return Err(crate::DomainError::Validation(
                    "extraArgs must not contain empty values".into(),
                ));
            }
        }
        Ok(())
    }
}

impl LaunchConfig {
    pub fn window_size(&self) -> Option<(u32, u32)> {
        match (self.window_width, self.window_height) {
            (Some(w), Some(h)) => Some((w, h)),
            _ => None,
        }
    }
}
