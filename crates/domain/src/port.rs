//! 端口策略：默认动态模式（`--remote-debugging-port=0` + DevToolsActivePort），
//! 可选固定区间模式（租约分配 + OS 探测 + 启动后校验）。

use serde::{Deserialize, Serialize};

use crate::error::{DomainError, DomainResult};

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum PortMode {
    #[default]
    Dynamic,
    FixedRange {
        start: u16,
        end: u16,
    },
}

impl PortMode {
    pub fn validate(&self) -> DomainResult<()> {
        if let Self::FixedRange { start, end } = self {
            if *start == 0 || end < start {
                return Err(DomainError::Validation(format!(
                    "invalid port range: {start}-{end}"
                )));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortLease {
    pub session_id: String,
    pub port: u16,
}

/// 调试端点信息仅在 Runtime 内部使用，不写普通日志、不经远程接口下发。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DevToolsEndpoint {
    pub port: u16,
    pub browser_ws_path: String,
}

/// 解析 Chrome 写入 Profile 目录的 `DevToolsActivePort` 文件内容：
/// 第一行为端口，第二行为 browser WebSocket 路径。
pub fn parse_devtools_active_port(content: &str) -> DomainResult<DevToolsEndpoint> {
    let mut lines = content.lines().map(str::trim).filter(|l| !l.is_empty());
    let port_line = lines
        .next()
        .ok_or_else(|| DomainError::Validation("empty DevToolsActivePort".into()))?;
    let port: u16 = port_line
        .parse()
        .map_err(|_| DomainError::Validation(format!("invalid port: {port_line}")))?;
    if port == 0 {
        return Err(DomainError::Validation("port must not be zero".into()));
    }
    let path = lines
        .next()
        .ok_or_else(|| DomainError::Validation("missing browser ws path".into()))?;
    if !path.starts_with('/') {
        return Err(DomainError::Validation(
            "browser ws path must start with '/'".into(),
        ));
    }
    Ok(DevToolsEndpoint {
        port,
        browser_ws_path: path.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_devtools_active_port() {
        let ep = parse_devtools_active_port("9222\n/devtools/browser/abc\n").unwrap();
        assert_eq!(ep.port, 9222);
        assert_eq!(ep.browser_ws_path, "/devtools/browser/abc");
    }

    #[test]
    fn rejects_invalid_range() {
        assert!(PortMode::FixedRange {
            start: 30000,
            end: 20000
        }
        .validate()
        .is_err());
    }
}
