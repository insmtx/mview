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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileStat {
    pub profile_id: String,
    pub size: u64,
    pub file_count: u64,
    pub exists: bool,
}

/// 克隆 Profile 时允许清理的锁文件/临时运行状态白名单。
///
/// 只清理明确的运行期锁文件，不盲目删除 `Singleton*`、缓存或站点数据。
pub const CLONE_LOCK_FILE_WHITELIST: &[&str] = &[
    "SingletonLock",
    "SingletonCookie",
    "SingletonSocket",
    "lockfile",
];

pub fn is_clone_cleanup_candidate(file_name: &str) -> bool {
    CLONE_LOCK_FILE_WHITELIST.contains(&file_name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whitelist_is_explicit() {
        assert!(is_clone_cleanup_candidate("SingletonLock"));
        assert!(is_clone_cleanup_candidate("SingletonSocket"));
        assert!(!is_clone_cleanup_candidate("cache"));
        assert!(!is_clone_cleanup_candidate("Cookies"));
        assert!(!is_clone_cleanup_candidate("SingletonSomethingElse"));
    }
}
