//! 版本常量。架构要求版本分离：
//! Application Version / Database Version / Profile Format (Chrome Native) /
//! Snapshot Format Version / Protocol Version。

use serde::{Deserialize, Serialize};

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const DB_SCHEMA_VERSION: u32 = 1;
pub const SNAPSHOT_FORMAT_VERSION: u32 = 1;
pub const PROTOCOL_VERSION: ProtocolVersion = ProtocolVersion::new(1);

/// 远程 / 本地同构协议版本号（信封字段 `v`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ProtocolVersion(pub u32);

impl ProtocolVersion {
    pub const fn new(v: u32) -> Self {
        Self(v)
    }

    pub const fn get(self) -> u32 {
        self.0
    }
}

impl Default for ProtocolVersion {
    fn default() -> Self {
        PROTOCOL_VERSION
    }
}
