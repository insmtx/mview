//! 文件系统 Profile 生命周期：创建、克隆（白名单清锁）、回收区删除、大小统计。

use std::fs;
use std::path::Path;

use async_trait::async_trait;
use mview_application::ports::ProfileFs;
use mview_domain::profile::{is_clone_cleanup_candidate, ProfileStat};
use mview_shared::error::{AppError, AppResult};
use uuid::Uuid;

use super::AppPaths;

#[derive(Clone)]
pub struct FileSystemProfileFs {
    paths: AppPaths,
}

impl FileSystemProfileFs {
    pub fn new(paths: AppPaths) -> Self {
        Self { paths }
    }

    pub fn paths(&self) -> &AppPaths {
        &self.paths
    }
}

fn io_err(context: &str, err: std::io::Error) -> AppError {
    AppError::new("PROFILE_IO_ERROR", format!("{context}: {err}"))
}

/// 递归复制目录；跳过白名单锁文件与符号链接（不跟随，防止越界）。
fn copy_dir_filtered(src: &Path, dst: &Path) -> AppResult<()> {
    fs::create_dir_all(dst).map_err(|e| io_err("create destination dir", e))?;
    let entries = fs::read_dir(src).map_err(|e| io_err("read source dir", e))?;
    for entry in entries {
        let entry = entry.map_err(|e| io_err("read dir entry", e))?;
        let file_name = entry.file_name();
        let name = file_name.to_string_lossy();
        if is_clone_cleanup_candidate(&name) {
            continue;
        }
        let src_path = entry.path();
        let dst_path = dst.join(&file_name);
        let meta = fs::symlink_metadata(&src_path).map_err(|e| io_err("stat entry", e))?;
        if meta.file_type().is_symlink() {
            // 跳过符号链接，避免复制运行期 socket/指向外部路径的链接。
            continue;
        }
        if meta.is_dir() {
            copy_dir_filtered(&src_path, &dst_path)?;
        } else if meta.is_file() {
            fs::copy(&src_path, &dst_path).map_err(|e| io_err("copy file", e))?;
        }
    }
    Ok(())
}

/// 清理顶层白名单锁文件（文件或符号链接）。
fn cleanup_top_level_locks(dir: &Path) -> AppResult<()> {
    let entries = fs::read_dir(dir).map_err(|e| io_err("read profile dir", e))?;
    for entry in entries {
        let entry = entry.map_err(|e| io_err("read profile dir entry", e))?;
        let name = entry.file_name();
        if is_clone_cleanup_candidate(&name.to_string_lossy()) {
            let path = entry.path();
            let meta = fs::symlink_metadata(&path).map_err(|e| io_err("stat lock entry", e))?;
            if meta.file_type().is_dir() {
                fs::remove_dir_all(&path).map_err(|e| io_err("remove lock dir", e))?;
            } else {
                fs::remove_file(&path).map_err(|e| io_err("remove lock file", e))?;
            }
        }
    }
    Ok(())
}

fn walk_stats(root: &Path) -> AppResult<(u64, u64)> {
    fn walk(dir: &Path, size: &mut u64, files: &mut u64) -> AppResult<()> {
        let entries = fs::read_dir(dir).map_err(|e| io_err("walk profile dir", e))?;
        for entry in entries {
            let entry = entry.map_err(|e| io_err("walk entry", e))?;
            let meta = fs::symlink_metadata(entry.path()).map_err(|e| io_err("walk stat", e))?;
            if meta.file_type().is_symlink() {
                continue;
            }
            if meta.is_dir() {
                walk(&entry.path(), size, files)?;
            } else if meta.is_file() {
                *size = size.saturating_add(meta.len());
                *files += 1;
            }
        }
        Ok(())
    }
    let mut size = 0;
    let mut files = 0;
    if root.exists() {
        walk(root, &mut size, &mut files)?;
    }
    Ok((size, files))
}

#[async_trait]
impl ProfileFs for FileSystemProfileFs {
    async fn create_directory(&self, profile_id: &str) -> AppResult<String> {
        self.paths.ensure_layout()?;
        let dir = self.paths.profile_dir(profile_id)?;
        if dir.exists() {
            return Err(AppError::new(
                "PROFILE_IO_ERROR",
                "profile directory already exists",
            ));
        }
        fs::create_dir_all(&dir).map_err(|e| io_err("create profile dir", e))?;
        Ok(AppPaths::profile_relative_dir(profile_id))
    }

    async fn clone_directory(
        &self,
        source_profile_id: &str,
        new_profile_id: &str,
    ) -> AppResult<String> {
        self.paths.ensure_layout()?;
        let source = self.paths.profile_dir(source_profile_id)?;
        let destination = self.paths.profile_dir(new_profile_id)?;
        if !source.is_dir() {
            return Err(AppError::new(
                "PROFILE_NOT_FOUND",
                "source profile directory does not exist",
            ));
        }
        if destination.exists() {
            return Err(AppError::new(
                "PROFILE_IO_ERROR",
                "destination profile directory already exists",
            ));
        }

        let copy_result = (|| -> AppResult<()> {
            copy_dir_filtered(&source, &destination)?;
            cleanup_top_level_locks(&destination)?;
            Ok(())
        })();
        if let Err(err) = copy_result {
            let _ = fs::remove_dir_all(&destination);
            return Err(err);
        }
        Ok(AppPaths::profile_relative_dir(new_profile_id))
    }

    async fn remove_directory(&self, profile_id: &str) -> AppResult<()> {
        self.paths.ensure_layout()?;
        let source = self.paths.profile_dir(profile_id)?;
        if !source.exists() {
            // 幂等：目录已不存在视为成功。
            return Ok(());
        }
        let recycle = self.paths.recycle_dir();
        fs::create_dir_all(&recycle).map_err(|e| io_err("create recycle dir", e))?;
        let target = recycle.join(format!("{profile_id}-{}", Uuid::new_v4()));
        fs::rename(&source, &target).map_err(|e| {
            AppError::new(
                "PROFILE_DELETE_FAILED",
                format!("failed to move profile directory to recycle area: {e}"),
            )
            .retryable(true)
        })?;
        if let Err(err) = fs::remove_dir_all(&target) {
            return Err(AppError::new(
                "PROFILE_DELETE_FAILED",
                format!("failed to remove recycled profile directory: {err}"),
            )
            .retryable(true));
        }
        Ok(())
    }

    async fn stat(&self, profile_id: &str) -> AppResult<ProfileStat> {
        let dir = self.paths.profile_dir(profile_id)?;
        if !dir.exists() {
            return Ok(ProfileStat {
                profile_id: profile_id.to_string(),
                size: 0,
                file_count: 0,
                exists: false,
            });
        }
        let (size, file_count) = walk_stats(&dir)?;
        Ok(ProfileStat {
            profile_id: profile_id.to_string(),
            size,
            file_count,
            exists: true,
        })
    }

    async fn list_directories(&self) -> AppResult<Vec<String>> {
        let base = self.paths.profiles_dir();
        if !base.exists() {
            return Ok(Vec::new());
        }
        let mut names = Vec::new();
        let entries = fs::read_dir(&base).map_err(|e| io_err("list profiles dir", e))?;
        for entry in entries {
            let entry = entry.map_err(|e| io_err("read profiles entry", e))?;
            let file_type = entry
                .file_type()
                .map_err(|e| io_err("profiles entry type", e))?;
            if file_type.is_dir() {
                names.push(entry.file_name().to_string_lossy().into_owned());
            }
        }
        names.sort();
        Ok(names)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_root(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mview-fs-{name}-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[tokio::test]
    async fn create_clone_and_remove_profile_directory() {
        let root = temp_root("profile");
        let paths = AppPaths::new(&root);
        paths.ensure_layout().unwrap();
        let fs_store = FileSystemProfileFs::new(paths.clone());

        let id = Uuid::new_v4().to_string();
        let relative = fs_store.create_directory(&id).await.unwrap();
        assert_eq!(relative, format!("profiles/{id}"));

        let source = paths.profile_dir(&id).unwrap();
        fs::write(source.join("Cookies"), b"fake-cookie-data").unwrap();
        fs::create_dir_all(source.join("Default")).unwrap();
        fs::write(source.join("Default").join("Preferences"), b"{}").unwrap();
        // 白名单锁文件不复制
        fs::write(source.join("SingletonLock"), b"lock").unwrap();

        let clone_id = Uuid::new_v4().to_string();
        let cloned_relative = fs_store.clone_directory(&id, &clone_id).await.unwrap();
        assert_eq!(cloned_relative, format!("profiles/{clone_id}"));
        let dest = paths.profile_dir(&clone_id).unwrap();
        assert!(dest.join("Cookies").is_file());
        assert!(dest.join("Default").join("Preferences").is_file());
        assert!(!dest.join("SingletonLock").exists());

        let stat = fs_store.stat(&clone_id).await.unwrap();
        assert!(stat.exists);
        assert_eq!(stat.file_count, 2);
        assert_eq!(stat.size, 16 + 2);

        fs_store.remove_directory(&clone_id).await.unwrap();
        assert!(!dest.exists());
        // 幂等重复删除
        fs_store.remove_directory(&clone_id).await.unwrap();

        let _ = fs::remove_dir_all(root);
    }
}
