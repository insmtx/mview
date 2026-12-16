//! 全局应用配置模型与校验规则。

use serde::{Deserialize, Serialize};

use crate::error::{DomainError, DomainResult};
use crate::port::PortMode;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CdpTimeouts {
    /// CDP 命令超时（毫秒）
    pub command_ms: u64,
    /// CDP 连接超时（毫秒）
    pub connect_ms: u64,
}

impl Default for CdpTimeouts {
    fn default() -> Self {
        Self {
            command_ms: 15_000,
            connect_ms: 10_000,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    /// Chrome 可执行文件覆盖路径；为空时自动探测。
    #[serde(default)]
    pub chrome_path: Option<String>,
    /// 端口策略：动态（默认）或固定区间。
    #[serde(default)]
    pub port_policy: PortMode,
    /// 存储根目录覆盖；为空时使用平台默认用户级应用数据目录。
    #[serde(default)]
    pub storage_root: Option<String>,
    #[serde(default = "default_max_batch_concurrency")]
    pub max_batch_concurrency: u32,
    /// 最大同时运行会话数（0 表示不额外限制，仅由资源决定）。
    #[serde(default = "default_max_running_sessions")]
    pub max_running_sessions: u32,
    /// Chrome 启动超时（毫秒）
    #[serde(default = "default_start_timeout_ms")]
    pub start_timeout_ms: u64,
    /// 优雅关闭等待（毫秒）
    #[serde(default = "default_graceful_shutdown_ms")]
    pub graceful_shutdown_ms: u64,
    #[serde(default)]
    pub cdp_timeouts: CdpTimeouts,
    #[serde(default = "default_log_level")]
    pub log_level: String,
    /// 远程控制显式开关，默认关闭；未启用不影响本地功能。
    #[serde(default)]
    pub remote_enabled: bool,
    /// 快照 TTL（秒），默认 10 分钟，上限 30 分钟。
    #[serde(default = "default_snapshot_ttl_secs")]
    pub snapshot_ttl_secs: i64,
}

fn default_max_batch_concurrency() -> u32 {
    3
}

fn default_max_running_sessions() -> u32 {
    0
}

fn default_start_timeout_ms() -> u64 {
    30_000
}

fn default_graceful_shutdown_ms() -> u64 {
    10_000
}

fn default_log_level() -> String {
    "info".to_string()
}

fn default_snapshot_ttl_secs() -> i64 {
    crate::snapshot::DEFAULT_SNAPSHOT_TTL_SECS
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            chrome_path: None,
            port_policy: PortMode::Dynamic,
            storage_root: None,
            max_batch_concurrency: default_max_batch_concurrency(),
            max_running_sessions: default_max_running_sessions(),
            start_timeout_ms: default_start_timeout_ms(),
            graceful_shutdown_ms: default_graceful_shutdown_ms(),
            cdp_timeouts: CdpTimeouts::default(),
            log_level: default_log_level(),
            remote_enabled: false,
            snapshot_ttl_secs: default_snapshot_ttl_secs(),
        }
    }
}

impl AppSettings {
    pub fn validate(&self) -> DomainResult<()> {
        self.port_policy.validate()?;
        if self.max_batch_concurrency == 0 {
            return Err(DomainError::Validation(
                "maxBatchConcurrency must be greater than zero".into(),
            ));
        }
        if self.cdp_timeouts.command_ms == 0 || self.cdp_timeouts.connect_ms == 0 {
            return Err(DomainError::Validation(
                "cdp timeouts must be greater than zero".into(),
            ));
        }
        if self.start_timeout_ms == 0 || self.graceful_shutdown_ms == 0 {
            return Err(DomainError::Validation(
                "runtime timeouts must be greater than zero".into(),
            ));
        }
        if self.snapshot_ttl_secs <= 0
            || self.snapshot_ttl_secs > crate::snapshot::MAX_SNAPSHOT_TTL_SECS
        {
            return Err(DomainError::Validation(format!(
                "snapshotTtlSecs must be between 1 and {}",
                crate::snapshot::MAX_SNAPSHOT_TTL_SECS
            )));
        }
        let level = self.log_level.to_ascii_lowercase();
        if !matches!(
            level.as_str(),
            "trace" | "debug" | "info" | "warn" | "error"
        ) {
            return Err(DomainError::Validation(format!(
                "unsupported log level: {}",
                self.log_level
            )));
        }
        if let Some(path) = &self.chrome_path {
            if path.trim().is_empty() {
                return Err(DomainError::Validation(
                    "chromePath must not be empty when provided".into(),
                ));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid() {
        let s = AppSettings::default();
        assert!(s.validate().is_ok());
        assert!(!s.remote_enabled);
        assert_eq!(s.max_batch_concurrency, 3);
    }

    #[test]
    fn rejects_invalid_settings() {
        let s = AppSettings {
            port_policy: PortMode::FixedRange {
                start: 30000,
                end: 20000,
            },
            ..Default::default()
        };
        assert!(s.validate().is_err());

        let s = AppSettings {
            snapshot_ttl_secs: 999_999,
            ..Default::default()
        };
        assert!(s.validate().is_err());

        let s = AppSettings {
            log_level: "verbose".into(),
            ..Default::default()
        };
        assert!(s.validate().is_err());
    }
}
