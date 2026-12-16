//! 运行态实例：Runtime 与 Session / Profile 分表存储，状态只能由 Runtime 修改。

use serde::{Deserialize, Serialize};

use crate::browser::BrowserState;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeInstance {
    pub id: String,
    pub session_id: String,
    pub profile_id: String,
    pub pid: Option<u32>,
    /// 进程启动时间（Unix 秒），与 PID / exePath / profileDir 组成身份四元组。
    pub process_started_at: Option<i64>,
    pub exe_path: Option<String>,
    pub profile_dir: String,
    pub debug_port: Option<u16>,
    pub ws_endpoint: Option<String>,
    pub state: BrowserState,
    pub last_heartbeat_at: Option<i64>,
    pub error_code: Option<String>,
    pub started_at: i64,
    pub stopped_at: Option<i64>,
}

impl RuntimeInstance {
    pub fn is_active(&self) -> bool {
        self.state.is_active()
    }
}
