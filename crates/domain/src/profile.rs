//! Profile：对应独立 `--user-data-dir` 的 Chrome 用户数据目录资源。

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    pub directory: String,
    pub size: u64,
    pub chrome_version: Option<String>,
    pub created_at: i64,
    pub last_used_at: Option<i64>,
}
