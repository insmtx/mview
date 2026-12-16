//! 统一信封：本地 IPC 与远程控制面同构（不同传输与鉴权）。

use mview_shared::ProtocolVersion;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error_codes::ErrorCode;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EnvelopeType {
    Request,
    Response,
    Event,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProtocolError {
    pub code: ErrorCode,
    pub message: String,
    #[serde(default)]
    pub retryable: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Envelope {
    /// 协议版本，字段只增不改。
    pub v: ProtocolVersion,
    #[serde(rename = "type")]
    pub kind: EnvelopeType,
    pub id: String,
    pub method: String,
    #[serde(default)]
    pub params: Option<Value>,
    /// Unix 时间戳（秒），用于防重放时间窗校验。
    pub ts: i64,
    pub trace_id: String,
    #[serde(default)]
    pub device_id: Option<String>,
    /// 防重放随机数。
    #[serde(default)]
    pub nonce: Option<String>,
    #[serde(default)]
    pub error: Option<ProtocolError>,
}

impl ProtocolError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            retryable: code.default_retryable(),
        }
    }
}
