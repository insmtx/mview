//! 系统凭据库适配器：代理密码、设备私钥等敏感信息只存 OS 凭据库，
//! 不落 SQLite 明文、不写日志。

use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use mview_application::ports::CredentialStore;
use mview_shared::error::{AppError, AppResult};

/// 内存凭据库（用于单测与无系统凭据库时的显式降级）。
#[derive(Default)]
pub struct MemoryCredentialStore {
    entries: Mutex<HashMap<String, Vec<u8>>>,
}

impl MemoryCredentialStore {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl CredentialStore for MemoryCredentialStore {
    async fn store(&self, key: &str, secret: &[u8]) -> AppResult<()> {
        self.entries
            .lock()
            .map_err(|_| AppError::internal("credential store lock poisoned"))?
            .insert(key.to_string(), secret.to_vec());
        Ok(())
    }

    async fn load(&self, key: &str) -> AppResult<Option<Vec<u8>>> {
        Ok(self
            .entries
            .lock()
            .map_err(|_| AppError::internal("credential store lock poisoned"))?
            .get(key)
            .cloned())
    }

    async fn delete(&self, key: &str) -> AppResult<()> {
        self.entries
            .lock()
            .map_err(|_| AppError::internal("credential store lock poisoned"))?
            .remove(key);
        Ok(())
    }
}

/// 系统凭据库（Windows Credential Manager / macOS Keychain / Linux Secret Service）。
pub struct SystemCredentialStore {
    service: String,
}

impl SystemCredentialStore {
    pub fn new(service: impl Into<String>) -> Self {
        Self {
            service: service.into(),
        }
    }

    fn entry(&self, key: &str) -> AppResult<keyring::Entry> {
        keyring::Entry::new(&self.service, key).map_err(|e| {
            AppError::new(
                "SYSTEM_CREDENTIAL_ERROR",
                format!("open credential entry: {e}"),
            )
        })
    }
}

#[async_trait]
impl CredentialStore for SystemCredentialStore {
    async fn store(&self, key: &str, secret: &[u8]) -> AppResult<()> {
        let entry = self.entry(key)?;
        entry
            .set_password(&hex_encode(secret))
            .map_err(|e| AppError::new("SYSTEM_CREDENTIAL_ERROR", format!("store credential: {e}")))
    }

    async fn load(&self, key: &str) -> AppResult<Option<Vec<u8>>> {
        let entry = self.entry(key)?;
        match entry.get_password() {
            Ok(encoded) => hex_decode(&encoded).map(Some).ok_or_else(|| {
                AppError::new("SYSTEM_CREDENTIAL_ERROR", "credential payload corrupted")
            }),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(AppError::new(
                "SYSTEM_CREDENTIAL_ERROR",
                format!("load credential: {e}"),
            )),
        }
    }

    async fn delete(&self, key: &str) -> AppResult<()> {
        let entry = self.entry(key)?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(AppError::new(
                "SYSTEM_CREDENTIAL_ERROR",
                format!("delete credential: {e}"),
            )),
        }
    }
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(out, "{b:02x}");
    }
    out
}

fn hex_decode(text: &str) -> Option<Vec<u8>> {
    if text.len() & 1 == 1 {
        return None;
    }
    let mut out = Vec::with_capacity(text.len() / 2);
    let bytes = text.as_bytes();
    for chunk in bytes.chunks_exact(2) {
        let hi = hex_value(chunk[0])?;
        let lo = hex_value(chunk[1])?;
        out.push((hi << 4) | lo);
    }
    Some(out)
}

fn hex_value(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn memory_store_roundtrip() {
        let store = MemoryCredentialStore::new();
        assert!(store.load("proxy:1").await.unwrap().is_none());
        store.store("proxy:1", b"secret-password").await.unwrap();
        assert_eq!(
            store.load("proxy:1").await.unwrap(),
            Some(b"secret-password".to_vec())
        );
        store.delete("proxy:1").await.unwrap();
        assert!(store.load("proxy:1").await.unwrap().is_none());
        // 幂等删除
        store.delete("proxy:1").await.unwrap();
    }

    #[test]
    fn hex_roundtrip() {
        let raw = [0u8, 1, 15, 16, 127, 128, 255];
        let encoded = hex_encode(&raw);
        assert_eq!(hex_decode(&encoded).unwrap(), raw);
        assert!(hex_decode("xyz").is_none());
    }
}
