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
    pub description: Option<String>,
    pub proxy_id: Option<String>,
    #[serde(default)]
    pub extension_ids: Vec<String>,
    #[serde(default)]
    pub launch_config: LaunchConfig,
    #[serde(default)]
    pub tags: Vec<String>,
    pub schema_version: u32,
}
