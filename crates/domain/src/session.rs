//! Session：用户看到和操作的业务实体，与 Profile 数据资产解耦。

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub start_url: String,
    pub group_id: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    pub profile_id: String,
    pub proxy_id: Option<String>,
    pub template_id: Option<String>,
    #[serde(default)]
    pub extension_ids: Vec<String>,
    #[serde(default)]
    pub ua_override: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionGroup {
    pub id: String,
    pub name: String,
    pub sort_order: i32,
}

impl Session {
    pub fn validate_name(name: &str) -> Result<(), crate::DomainError> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(crate::DomainError::Validation(
                "session name must not be empty".into(),
            ));
        }
        if trimmed.chars().count() > 120 {
            return Err(crate::DomainError::Validation(
                "session name is too long".into(),
            ));
        }
        Ok(())
    }

    pub fn validate_start_url(url: &str) -> Result<(), crate::DomainError> {
        let trimmed = url.trim();
        if trimmed.is_empty() {
            return Ok(());
        }
        if trimmed.starts_with('-') || trimmed.chars().any(|c| c.is_control() || c.is_whitespace())
        {
            return Err(crate::DomainError::Validation(
                "start url must be a plain URL without whitespace or leading '-'".into(),
            ));
        }
        if !(trimmed.starts_with("http://")
            || trimmed.starts_with("https://")
            || trimmed == "about:blank")
        {
            return Err(crate::DomainError::Validation(
                "start url must start with http:// or https://".into(),
            ));
        }
        Ok(())
    }

    pub fn validate(&self) -> Result<(), crate::DomainError> {
        Self::validate_name(&self.name)?;
        Self::validate_start_url(&self.start_url)?;
        if self.id.trim().is_empty() || self.profile_id.trim().is_empty() {
            return Err(crate::DomainError::Validation(
                "session id and profile id must not be empty".into(),
            ));
        }
        for tag in &self.tags {
            if tag.trim().is_empty() || tag.chars().count() > 64 {
                return Err(crate::DomainError::Validation(
                    "tags must be non-empty and at most 64 characters".into(),
                ));
            }
        }
        Ok(())
    }
}
