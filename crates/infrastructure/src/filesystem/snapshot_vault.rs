//! 快照密文 Vault：受管目录、随机文件名、权限收紧、原子写入、覆写销毁。

use std::fs::OpenOptions;
use std::io::{Seek, SeekFrom, Write};
use std::path::PathBuf;

use async_trait::async_trait;
use mview_application::ports::SnapshotVault;
use mview_shared::error::{AppError, AppResult};
use uuid::Uuid;

use super::{write_atomic, AppPaths};

pub struct FileSystemSnapshotVault {
    paths: AppPaths,
}

impl FileSystemSnapshotVault {
    pub fn new(paths: AppPaths) -> Self {
        Self { paths }
    }

    fn resolve(&self, blob_path: &str) -> AppResult<PathBuf> {
        let mut parts = blob_path.split('/');
        let first = parts.next();
        let file_name = parts.next();
        let has_extra = parts.next().is_some();
        let Some(file_name) = file_name else {
            return Err(AppError::new(
                "VALIDATION_INVALID",
                "snapshot blob path escapes managed vault",
            ));
        };
        if first != Some("snapshots") || has_extra || file_name.is_empty() {
            return Err(AppError::new(
                "VALIDATION_INVALID",
                "snapshot blob path escapes managed vault",
            ));
        }
        if file_name == "."
            || file_name == ".."
            || !file_name.starts_with("snap-")
            || !file_name.ends_with(".bin")
            || !file_name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
        {
            return Err(AppError::new(
                "VALIDATION_INVALID",
                "snapshot blob file name is invalid",
            ));
        }
        let base = self.paths.snapshots_dir();
        std::fs::create_dir_all(&base)
            .map_err(|e| AppError::internal(format!("create snapshots dir: {e}")))?;
        Ok(base.join(file_name))
    }
}

#[async_trait]
impl SnapshotVault for FileSystemSnapshotVault {
    async fn write_ciphertext(&self, _snapshot_id: &str, bytes: &[u8]) -> AppResult<String> {
        self.paths.ensure_layout()?;
        let file_name = format!("snap-{}.bin", Uuid::new_v4());
        let relative = format!("snapshots/{file_name}");
        let path = self.resolve(&relative)?;
        write_atomic(&path, bytes)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))
                .map_err(|e| AppError::internal(format!("restrict snapshot permissions: {e}")))?;
        }
        Ok(relative)
    }

    async fn read_ciphertext(&self, blob_path: &str) -> AppResult<Vec<u8>> {
        let path = self.resolve(blob_path)?;
        std::fs::read(&path).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                AppError::new("SNAPSHOT_GONE", "snapshot ciphertext no longer exists")
            } else {
                AppError::internal(format!("read snapshot ciphertext: {e}"))
            }
        })
    }

    async fn destroy(&self, blob_path: &str) -> AppResult<()> {
        let path = self.resolve(blob_path)?;
        if !path.exists() {
            // 幂等：已销毁视为成功。
            return Ok(());
        }
        // 先覆写随机/零字节再删除，降低磁盘残留风险。
        let len = std::fs::metadata(&path)
            .map_err(|e| AppError::internal(format!("stat snapshot ciphertext: {e}")))?
            .len();
        let mut file = OpenOptions::new()
            .write(true)
            .open(&path)
            .map_err(|e| AppError::internal(format!("open snapshot ciphertext: {e}")))?;
        file.seek(SeekFrom::Start(0))
            .map_err(|e| AppError::internal(format!("seek snapshot ciphertext: {e}")))?;
        let zeros = vec![0u8; 64 * 1024];
        let mut remaining = len;
        while remaining > 0 {
            let chunk = remaining.min(zeros.len() as u64) as usize;
            file.write_all(&zeros[..chunk])
                .map_err(|e| AppError::internal(format!("overwrite snapshot ciphertext: {e}")))?;
            remaining -= chunk as u64;
        }
        file.sync_all()
            .map_err(|e| AppError::internal(format!("sync snapshot ciphertext: {e}")))?;
        drop(file);
        std::fs::remove_file(&path)
            .map_err(|e| AppError::internal(format!("remove snapshot ciphertext: {e}")))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mview-vault-{name}-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[tokio::test]
    async fn write_read_destroy_roundtrip() {
        let root = temp_root("roundtrip");
        let vault = FileSystemSnapshotVault::new(AppPaths::new(&root));
        let blob = vault
            .write_ciphertext("snap-1", b"ciphertext")
            .await
            .unwrap();
        assert!(blob.starts_with("snapshots/snap-"));
        assert_eq!(
            vault.read_ciphertext(&blob).await.unwrap().as_slice(),
            &b"ciphertext"[..]
        );
        vault.destroy(&blob).await.unwrap();
        assert_eq!(
            vault.read_ciphertext(&blob).await.unwrap_err().code,
            "SNAPSHOT_GONE"
        );
        // 幂等销毁
        vault.destroy(&blob).await.unwrap();
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn rejects_path_traversal_and_outside_files() {
        let root = temp_root("traversal");
        let vault = FileSystemSnapshotVault::new(AppPaths::new(&root));
        for path in [
            "../secret.txt",
            "snapshots/../../secret.txt",
            "snapshots/a/b",
            "other/file.bin",
            "/etc/passwd",
            "snapshots/.",
            "snapshots/..",
            "snapshots/secret.txt",
        ] {
            assert!(vault.read_ciphertext(path).await.is_err());
            assert!(vault.destroy(path).await.is_err());
        }
        let _ = std::fs::remove_dir_all(root);
    }
}
