//! 浏览器运行时状态机：禁止使用 `isRunning: boolean`，状态只能由 Runtime 修改。

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::{DomainError, DomainResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrowserState {
    Stopped,
    Starting,
    Running,
    Stopping,
    Crashed,
    Recovering,
    Error,
}

impl BrowserState {
    /// 是否处于占用 Profile / 端口的活跃状态。
    pub const fn is_active(self) -> bool {
        matches!(
            self,
            Self::Starting | Self::Running | Self::Stopping | Self::Recovering
        )
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Stopped => "stopped",
            Self::Starting => "starting",
            Self::Running => "running",
            Self::Stopping => "stopping",
            Self::Crashed => "crashed",
            Self::Recovering => "recovering",
            Self::Error => "error",
        }
    }
}

impl fmt::Display for BrowserState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for BrowserState {
    type Err = DomainError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "stopped" => Ok(Self::Stopped),
            "starting" => Ok(Self::Starting),
            "running" => Ok(Self::Running),
            "stopping" => Ok(Self::Stopping),
            "crashed" => Ok(Self::Crashed),
            "recovering" => Ok(Self::Recovering),
            "error" => Ok(Self::Error),
            other => Err(DomainError::Validation(format!(
                "unknown browser state: {other}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BrowserEvent {
    /// 请求启动（创建进程 / 读取 DevToolsActivePort / 等待就绪）。
    Start,
    /// 进程与 CDP 就绪。
    Ready,
    /// 请求关闭。
    Stop,
    /// 进程已退出。
    Stopped,
    /// 非预期退出或调试失联。
    Crash,
    /// 启动或运行时明确失败。
    Fail,
    /// 应用重启对账 / 异常恢复。
    Recover,
    /// 恢复成功。
    Recovered,
}

/// 状态迁移纯函数。非法迁移返回领域错误，由调用方审计。
pub fn transition(state: BrowserState, event: BrowserEvent) -> DomainResult<BrowserState> {
    use BrowserEvent as E;
    use BrowserState as S;

    let next = match (state, event) {
        (S::Stopped, E::Start) => S::Starting,
        (S::Starting, E::Ready) => S::Running,
        (S::Starting, E::Fail) => S::Error,
        (S::Starting, E::Crash) => S::Crashed,
        (S::Starting, E::Stop) => S::Stopping,
        (S::Running, E::Stop) => S::Stopping,
        (S::Running, E::Crash) => S::Crashed,
        (S::Stopping, E::Stopped) => S::Stopped,
        (S::Stopping, E::Crash) => S::Crashed,
        (S::Crashed, E::Recover) => S::Recovering,
        (S::Crashed, E::Stop) => S::Stopped,
        (S::Crashed, E::Start) => S::Starting,
        (S::Recovering, E::Recovered) => S::Running,
        (S::Recovering, E::Crash) => S::Crashed,
        (S::Recovering, E::Stop) => S::Stopping,
        (S::Recovering, E::Fail) => S::Error,
        (S::Error, E::Start) => S::Starting,
        (S::Error, E::Stop) => S::Stopped,
        (from, event) => return Err(DomainError::InvalidTransition { from, event }),
    };

    Ok(next)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn happy_path_start_stop() {
        let s = transition(BrowserState::Stopped, BrowserEvent::Start).unwrap();
        let s = transition(s, BrowserEvent::Ready).unwrap();
        let s = transition(s, BrowserEvent::Stop).unwrap();
        let s = transition(s, BrowserEvent::Stopped).unwrap();
        assert_eq!(s, BrowserState::Stopped);
    }

    #[test]
    fn crash_recovery_path() {
        let s = transition(BrowserState::Running, BrowserEvent::Crash).unwrap();
        assert_eq!(s, BrowserState::Crashed);
        let s = transition(s, BrowserEvent::Recover).unwrap();
        assert_eq!(s, BrowserState::Recovering);
        let s = transition(s, BrowserEvent::Recovered).unwrap();
        assert_eq!(s, BrowserState::Running);
    }

    #[test]
    fn illegal_transition_is_rejected() {
        assert!(transition(BrowserState::Stopped, BrowserEvent::Stop).is_err());
        assert!(transition(BrowserState::Stopped, BrowserEvent::Ready).is_err());
    }

    #[test]
    fn active_states_lock_profile() {
        assert!(BrowserState::Running.is_active());
        assert!(BrowserState::Recovering.is_active());
        assert!(!BrowserState::Stopped.is_active());
        assert!(!BrowserState::Crashed.is_active());
    }
}
