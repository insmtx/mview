//! 远程设备身份与 scope 授权模型。

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    SessionRead,
    SessionControl,
    PageControl,
    SnapshotCreate,
    SnapshotRead,
    TemplateRead,
}

impl Scope {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SessionRead => "session:read",
            Self::SessionControl => "session:control",
            Self::PageControl => "page:control",
            Self::SnapshotCreate => "snapshot:create",
            Self::SnapshotRead => "snapshot:read",
            Self::TemplateRead => "template:read",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceStatus {
    Online,
    Offline,
    Revoked,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    pub device_id: String,
    pub name: String,
    pub public_key: String,
    pub paired_at: i64,
    pub last_seen_at: Option<i64>,
    pub status: DeviceStatus,
    #[serde(default)]
    pub scopes: Vec<Scope>,
}
