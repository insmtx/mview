//! 存储目录布局与路径安全校验。
//!
//! 目录约定（Windows 用户级 AppLocalData）：
//! app.db / profiles / extensions / snapshots / templates / exports /
//! screenshots / logs / backups。

pub mod profile_fs;
pub mod snapshot_vault;

use std::io::Write;
use std::path::{Path, PathBuf};

use mview_shared::error::{AppError, AppResult};
use uuid::Uuid;

pub use profile_fs::FileSystemProfileFs;
pub use snapshot_vault::FileSystemSnapshotVault;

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

    /// 回收区：Profile 删除采用“先改名到回收区再删除”，失败可重试。
    pub fn recycle_dir(&self) -> PathBuf {
        self.root.join(".recycle")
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
            self.recycle_dir(),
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
        std::fs::create_dir_all(&base)
            .map_err(|e| AppError::new("INTERNAL", format!("create profiles dir failed: {e}")))?;
        let candidate = base.join(profile_id);

        // 若候选路径已存在（可能为符号链接），用 canonicalize 校验仍在受管根目录内。
        if let Ok(candidate_canon) = candidate.canonicalize() {
            let base_canon = base
                .canonicalize()
                .map_err(|e| AppError::new("INTERNAL", format!("canonicalize profiles dir: {e}")))?;
            if !candidate_canon.starts_with(&base_canon) {
                return Err(AppError::new(
                    "PROFILE_PATH_INVALID",
                    "profile directory escapes managed root",
                ));
            }
        }
        Ok(candidate)
    }

    /// 返回 profile 在存储根目录下的相对目录标识。
    pub fn profile_relative_dir(profile_id: &str) -> String {
        format!("profiles/{profile_id}")
    }
}

/// 原子写入：写入同目录临时文件后 rename 覆盖，避免半写入状态。
pub fn write_atomic(path: &Path, bytes: &[u8]) -> AppResult<()> {
    let parent = path
        .parent()
        .ok_or_else(|| AppError::validation("atomic write target has no parent directory"))?;
    std::fs::create_dir_all(parent)
        .map_err(|e| AppError::internal(format!("create parent dir: {e}")))?;
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| AppError::validation("invalid target file name"))?;
    let temp_path = parent.join(format!(".{file_name}.{}.tmp", Uuid::new_v4()));
    let write_result = (|| -> std::io::Result<()> {
        let mut file = std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&temp_path)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        Ok(())
    })();
    if let Err(err) = write_result {
        let _ = std::fs::remove_file(&temp_path);
        return Err(AppError::internal(format!("write temp file: {err}")));
    }
    if let Err(err) = std::fs::rename(&temp_path, path) {
        let _ = std::fs::remove_file(&temp_path);
        return Err(AppError::internal(format!("atomic rename: {err}")));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mview-test-{name}-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn ensure_layout_creates_expected_dirs() {
        let root = temp_root("layout");
        let paths = AppPaths::new(&root);
        paths.ensure_layout().unwrap();
        assert!(paths.profiles_dir().is_dir());
        assert!(paths.snapshots_dir().is_dir());
        assert!(paths.logs_dir().is_dir());
        assert!(paths.backups_dir().is_dir());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn rejects_traversal_and_illegal_profile_ids() {
        let root = temp_root("traversal");
        let paths = AppPaths::new(&root);
        for id in ["../escape", "a/b", "..", "", "a\\b", "id with space"] {
            let err = paths.profile_dir(id).unwrap_err();
            assert_eq!(err.code, "PROFILE_PATH_INVALID");
        }
        let _ = std::fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[test]
    fn rejects_symlink_escape() {
        use std::os::unix::fs::symlink;

        let root = temp_root("symlink");
        let outside = temp_root("outside");
        let paths = AppPaths::new(&root);
        paths.ensure_layout().unwrap();
        symlink(&outside, paths.profiles_dir().join("evil")).unwrap();

        let err = paths.profile_dir("evil").unwrap_err();
        assert_eq!(err.code, "PROFILE_PATH_INVALID");
        let _ = std::fs::remove_dir_all(root);
        let _ = std::fs::remove_dir_all(outside);
    }

    #[test]
    fn atomic_write_replaces_file() {
        let root = temp_root("atomic");
        let target = root.join("data.json");
        write_atomic(&target, b"hello").unwrap();
        assert_eq!(std::fs::read(&target).unwrap().as_slice(), &b"hello"[..]);
        write_atomic(&target, b"world").unwrap();
        assert_eq!(std::fs::read(&target).unwrap().as_slice(), &b"world"[..]);
        let entries: Vec<_> = std::fs::read_dir(&root)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(entries.len(), 1);
        let _ = std::fs::remove_dir_all(root);
    }
}
