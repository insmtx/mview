//! Session：用户看到和操作的业务实体，与 Profile 数据资产解耦。

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub note: String,
    pub group_id: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    pub profile_id: String,
    pub proxy_id: Option<String>,
    pub template_id: Option<String>,
    #[serde(default)]
    pub ua_override: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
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
}
