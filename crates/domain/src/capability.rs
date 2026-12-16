//! 能力声明与扩展点：只预留接口，不提前实现媒体等二期能力。

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Capability {
    Session,
    Page,
    Storage,
    Script,
    Screenshot,
    Extension,
    /// 二期媒体能力占位（V1 不声明启用）。
    Media,
}

impl Capability {
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Session => "session",
            Self::Page => "page",
            Self::Storage => "storage",
            Self::Script => "script",
            Self::Screenshot => "screenshot",
            Self::Extension => "extension",
            Self::Media => "media",
        }
    }
}
