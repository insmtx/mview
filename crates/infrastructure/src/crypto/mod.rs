//! 快照加密封装：AEAD（XChaCha20-Poly1305 或 AES-256-GCM），
//! 算法标识写入密文头，AAD 绑定 snapshotId || deviceId || expiresAt。
//!
//! V1 实现阶段接入具体密码库；当前固定密文头格式常量。

pub const SNAPSHOT_CIPHER_MAGIC: &[u8; 4] = b"MVSN";
pub const SNAPSHOT_FORMAT_VERSION: u8 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapshotAlgorithm {
    XChaCha20Poly1305,
    Aes256Gcm,
}

impl SnapshotAlgorithm {
    pub const fn id(self) -> u8 {
        match self {
            Self::XChaCha20Poly1305 => 1,
            Self::Aes256Gcm => 2,
        }
    }
}
