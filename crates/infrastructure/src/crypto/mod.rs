//! 快照加密封装：XChaCha20-Poly1305（AEAD），算法标识写入密文头，
//! AAD 绑定 snapshotId || deviceId || expiresAt。

use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{Key, XChaCha20Poly1305, XNonce};
use mview_application::ports::SnapshotCryptoPort;
use mview_shared::error::{AppError, AppResult};
use sha2::{Digest, Sha256};
use zeroize::Zeroize;

pub const SNAPSHOT_CIPHER_MAGIC: &[u8; 4] = b"MVSN";
pub const SNAPSHOT_FORMAT_VERSION: u8 = 1;
pub const SNAPSHOT_ALGORITHM: &str = "xchacha20poly1305-v1";

const KEY_LEN: usize = 32;
const NONCE_LEN: usize = 24;
const HEADER_LEN: usize = 4 + 1 + 1 + NONCE_LEN;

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

#[derive(Debug, Default, Clone, Copy)]
pub struct SnapshotCrypto;

impl SnapshotCrypto {
    pub fn new() -> Self {
        Self
    }
}

fn random_bytes(len: usize) -> AppResult<Vec<u8>> {
    let mut buf = vec![0u8; len];
    getrandom::getrandom(&mut buf)
        .map_err(|e| AppError::new("SYSTEM_CRYPTO_ERROR", format!("random unavailable: {e}")))?;
    Ok(buf)
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(out, "{b:02x}");
    }
    out
}

impl SnapshotCryptoPort for SnapshotCrypto {
    fn generate_key(&self) -> AppResult<Vec<u8>> {
        random_bytes(KEY_LEN)
    }

    fn encrypt(&self, key: &[u8], plaintext: &[u8], aad: &[u8]) -> AppResult<Vec<u8>> {
        if key.len() != KEY_LEN {
            return Err(AppError::new(
                "SYSTEM_CRYPTO_ERROR",
                "invalid snapshot key length",
            ));
        }
        let nonce_bytes = random_bytes(NONCE_LEN)?;
        let cipher = XChaCha20Poly1305::new(Key::from_slice(key));
        let ciphertext = cipher
            .encrypt(
                XNonce::from_slice(&nonce_bytes),
                Payload {
                    msg: plaintext,
                    aad,
                },
            )
            .map_err(|_| AppError::new("SYSTEM_CRYPTO_ERROR", "snapshot encryption failed"))?;

        let mut out = Vec::with_capacity(HEADER_LEN + ciphertext.len());
        out.extend_from_slice(SNAPSHOT_CIPHER_MAGIC);
        out.push(SNAPSHOT_FORMAT_VERSION);
        out.push(SnapshotAlgorithm::XChaCha20Poly1305.id());
        out.extend_from_slice(&nonce_bytes);
        out.extend_from_slice(&ciphertext);
        Ok(out)
    }

    fn decrypt(&self, key: &[u8], ciphertext: &[u8], aad: &[u8]) -> AppResult<Vec<u8>> {
        if key.len() != KEY_LEN {
            return Err(AppError::new(
                "SNAPSHOT_GONE",
                "snapshot token is invalid",
            ));
        }
        if ciphertext.len() < HEADER_LEN || &ciphertext[..4] != &SNAPSHOT_CIPHER_MAGIC[..] {
            return Err(AppError::new(
                "SNAPSHOT_GONE",
                "snapshot ciphertext header is invalid",
            ));
        }
        if ciphertext[4] != SNAPSHOT_FORMAT_VERSION {
            return Err(AppError::new(
                "SNAPSHOT_GONE",
                "unsupported snapshot format version",
            ));
        }
        if ciphertext[5] != SnapshotAlgorithm::XChaCha20Poly1305.id() {
            return Err(AppError::new(
                "UNSUPPORTED",
                "unsupported snapshot cipher algorithm",
            ));
        }
        let nonce = &ciphertext[6..HEADER_LEN];
        let body = &ciphertext[HEADER_LEN..];
        let cipher = XChaCha20Poly1305::new(Key::from_slice(key));
        cipher
            .decrypt(
                XNonce::from_slice(nonce),
                Payload { msg: body, aad },
            )
            .map_err(|_| AppError::new("SNAPSHOT_GONE", "snapshot decryption failed"))
    }

    fn hash_token(&self, token: &str) -> String {
        let mut hasher = Sha256::new();
        hasher.update(token.as_bytes());
        hex_encode(&hasher.finalize())
    }
}

/// 将密钥字节转为十六进制片段（供一次性令牌携带），调用方负责清零原始 key。
pub fn encode_key_material(key: &[u8]) -> String {
    hex_encode(key)
}

/// 解析并校验令牌中的密钥材料；解析失败返回 None。
pub fn decode_key_material(hex: &str) -> Option<Vec<u8>> {
    if hex.len() != KEY_LEN * 2 {
        return None;
    }
    let bytes = hex.as_bytes();
    let mut out = Vec::with_capacity(KEY_LEN);
    for pair in bytes.chunks_exact(2) {
        let hi = hex_val(pair[0])?;
        let lo = hex_val(pair[1])?;
        out.push((hi << 4) | lo);
    }
    Some(out)
}

fn hex_val(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

/// 清理内存中的密钥材料。
pub fn wipe(bytes: &mut [u8]) {
    bytes.zeroize();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encrypt_decrypt_roundtrip_and_aad_binding() {
        let crypto = SnapshotCrypto::new();
        let key = crypto.generate_key().unwrap();
        let plaintext = br#"{"cookies":[]}"#;
        let aad = b"snap-1|device-1|1700000000";
        let ciphertext = crypto.encrypt(&key, plaintext, aad).unwrap();
        assert_eq!(&ciphertext[..4], &SNAPSHOT_CIPHER_MAGIC[..]);
        assert_ne!(ciphertext.as_slice(), &plaintext[..]);

        let decrypted = crypto.decrypt(&key, &ciphertext, aad).unwrap();
        assert_eq!(decrypted.as_slice(), &plaintext[..]);

        // 错误 AAD / 篡改密文 / 错误密钥均失败
        assert!(crypto
            .decrypt(&key, &ciphertext, b"snap-1|device-1|1700000001")
            .is_err());
        let mut tampered = ciphertext.clone();
        let last = tampered.len() - 1;
        tampered[last] ^= 0xff;
        assert!(crypto.decrypt(&key, &tampered, aad).is_err());
        let wrong_key = crypto.generate_key().unwrap();
        assert!(crypto.decrypt(&wrong_key, &ciphertext, aad).is_err());
    }

    #[test]
    fn key_material_hex_roundtrip() {
        let crypto = SnapshotCrypto::new();
        let key = crypto.generate_key().unwrap();
        let encoded = encode_key_material(&key);
        assert_eq!(decode_key_material(&encoded).unwrap(), key);
        assert!(decode_key_material("abcd").is_none());
    }

    #[test]
    fn token_hash_is_stable_and_one_way() {
        let crypto = SnapshotCrypto::new();
        let token = "v1.snap.keymaterial";
        let hash = crypto.hash_token(token);
        assert_eq!(hash.len(), 64);
        assert_eq!(hash, crypto.hash_token(token));
        assert!(!hash.contains("keymaterial"));
    }
}
