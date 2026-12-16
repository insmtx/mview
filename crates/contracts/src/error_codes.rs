//! 命名空间化错误码（契约与代码同源）。

use std::fmt;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    // 通用校验
    ValidationInvalid,
    ValidationNotFound,
    ValidationConflict,

    // 会话
    SessionNotFound,
    SessionAlreadyRunning,
    SessionProfileBusy,
    SessionCrashed,

    // Profile
    ProfileNotFound,
    ProfileBusy,
    ProfilePathInvalid,

    // Template
    TemplateNotFound,
    TemplateSchemaTooNew,

    // Chrome / Runtime
    ChromeNotFound,
    ChromeLaunchFailed,
    ChromePolicyBlocked,
    RuntimeStateInvalid,

    // 端口
    PortExhausted,
    PortUnavailable,

    // CDP
    CdpTimeout,
    CdpDisconnected,
    CdpCommandFailed,

    // 快照
    SnapshotNotFound,
    SnapshotGone,
    SnapshotExpired,

    // 远程与鉴权
    AuthUnauthorized,
    AuthForbidden,
    AuthReplayDetected,
    MethodNotSupported,
    Unsupported,
    RateLimited,

    // 调度
    QueueFull,
    Busy,

    // 系统
    Internal,
}

impl ErrorCode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ValidationInvalid => "VALIDATION_INVALID",
            Self::ValidationNotFound => "VALIDATION_NOT_FOUND",
            Self::ValidationConflict => "VALIDATION_CONFLICT",
            Self::SessionNotFound => "SESSION_NOT_FOUND",
            Self::SessionAlreadyRunning => "SESSION_ALREADY_RUNNING",
            Self::SessionProfileBusy => "SESSION_PROFILE_BUSY",
            Self::SessionCrashed => "SESSION_CRASHED",
            Self::ProfileNotFound => "PROFILE_NOT_FOUND",
            Self::ProfileBusy => "PROFILE_BUSY",
            Self::ProfilePathInvalid => "PROFILE_PATH_INVALID",
            Self::TemplateNotFound => "TEMPLATE_NOT_FOUND",
            Self::TemplateSchemaTooNew => "TEMPLATE_SCHEMA_TOO_NEW",
            Self::ChromeNotFound => "CHROME_NOT_FOUND",
            Self::ChromeLaunchFailed => "CHROME_LAUNCH_FAILED",
            Self::ChromePolicyBlocked => "CHROME_POLICY_BLOCKED",
            Self::RuntimeStateInvalid => "RUNTIME_STATE_INVALID",
            Self::PortExhausted => "PORT_EXHAUSTED",
            Self::PortUnavailable => "PORT_UNAVAILABLE",
            Self::CdpTimeout => "CDP_TIMEOUT",
            Self::CdpDisconnected => "CDP_DISCONNECTED",
            Self::CdpCommandFailed => "CDP_COMMAND_FAILED",
            Self::SnapshotNotFound => "SNAPSHOT_NOT_FOUND",
            Self::SnapshotGone => "SNAPSHOT_GONE",
            Self::SnapshotExpired => "SNAPSHOT_EXPIRED",
            Self::AuthUnauthorized => "AUTH_UNAUTHORIZED",
            Self::AuthForbidden => "AUTH_FORBIDDEN",
            Self::AuthReplayDetected => "AUTH_REPLAY_DETECTED",
            Self::MethodNotSupported => "METHOD_NOT_SUPPORTED",
            Self::Unsupported => "UNSUPPORTED",
            Self::RateLimited => "RATE_LIMITED",
            Self::QueueFull => "QUEUE_FULL",
            Self::Busy => "BUSY",
            Self::Internal => "INTERNAL",
        }
    }

    /// 是否属于可安全重试的错误（非幂等操作仍由调用方决定）。
    pub const fn default_retryable(self) -> bool {
        matches!(
            self,
            Self::RateLimited | Self::QueueFull | Self::Busy | Self::CdpTimeout
        )
    }
}

impl fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}
