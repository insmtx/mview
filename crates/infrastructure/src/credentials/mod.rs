//! 系统凭据库适配器（Windows Credential Manager/DPAPI，macOS Keychain）。
//! 代理密码、设备私钥只存系统凭据库，不落 SQLite 明文。

use async_trait::async_trait;
use mview_application::ports::CredentialStore;
use mview_shared::error::{AppError, AppResult};

pub struct SystemCredentialStore;

#[async_trait]
impl CredentialStore for SystemCredentialStore {
    async fn store(&self, _key: &str, _secret: &[u8]) -> AppResult<()> {
        Err(AppError::new(
            "UNSUPPORTED",
            "system credential store adapter not implemented yet",
        ))
    }

    async fn load(&self, _key: &str) -> AppResult<Option<Vec<u8>>> {
        Err(AppError::new(
            "UNSUPPORTED",
            "system credential store adapter not implemented yet",
        ))
    }

    async fn delete(&self, _key: &str) -> AppResult<()> {
        Err(AppError::new(
            "UNSUPPORTED",
            "system credential store adapter not implemented yet",
        ))
    }
}
