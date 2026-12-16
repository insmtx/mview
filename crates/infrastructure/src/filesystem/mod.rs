//! 存储目录布局与路径安全校验。
//!
//! 目录约定（Windows 用户级 AppLocalData）：
//! app.db / profiles / extensions / snapshots / templates / exports /
//! screenshots / logs / backups。

use std::path::{Path, PathBuf};

use mview_shared::error::{AppError, AppResult};

#[derive(Debug, Clone)]
pub struct AppPaths {
    root: PathBuf,
}

impl AppPaths {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn db_path(&self) -> PathBuf {
        self.root.join("app.db")
    }

    pub fn profiles_dir(&self) -> PathBuf {
        self.root.join("profiles")
    }

    pub fn extensions_dir(&self) -> PathBuf {
        self.root.join("extensions")
    }

    pub fn snapshots_dir(&self) -> PathBuf {
        self.root.join("snapshots")
    }

    pub fn templates_dir(&self) -> PathBuf {
        self.root.join("templates")
    }

    pub fn exports_dir(&self) -> PathBuf {
        self.root.join("exports")
    }

    pub fn screenshots_dir(&self) -> PathBuf {
        self.root.join("screenshots")
    }

    pub fn logs_dir(&self) -> PathBuf {
        self.root.join("logs")
    }

    pub fn backups_dir(&self) -> PathBuf {
        self.root.join("backups")
    }

    /// 创建受管存储目录结构（幂等）。
    pub fn ensure_layout(&self) -> AppResult<()> {
        let dirs = [
            self.root.clone(),
            self.profiles_dir(),
            self.extensions_dir(),
            self.snapshots_dir(),
            self.templates_dir(),
            self.exports_dir(),
            self.screenshots_dir(),
            self.logs_dir(),
            self.backups_dir(),
        ];
        for dir in dirs {
            std::fs::create_dir_all(&dir)
                .map_err(|e| AppError::new("INTERNAL", format!("create dir failed: {e}")))?;
        }
        Ok(())
    }

    /// 校验 profile 目录位于受管 profiles 根目录内，防止路径穿越与符号链接越界。
    pub fn profile_dir(&self, profile_id: &str) -> AppResult<PathBuf> {
        if profile_id.is_empty()
            || !profile_id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            return Err(AppError::new(
                "PROFILE_PATH_INVALID",
                "profile id contains illegal characters",
            ));
        }
        let base = self.profiles_dir();
        let candidate = base.join(profile_id);
        if let (Ok(base_canon), Ok(cand_canon)) = (base.canonicalize(), candidate.canonicalize()) {
            if !cand_canon.starts_with(&base_canon) {
                return Err(AppError::new(
                    "PROFILE_PATH_INVALID",
                    "profile directory escapes managed root",
                ));
            }
        }
        Ok(candidate)
    }
}
