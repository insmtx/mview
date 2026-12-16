//! 事件出口：将领域事件转换为统一 RuntimeEvent 推送给前端。
//!
//! 事件只是状态变化通知，不是唯一数据来源；UI 收到事件后应更新缓存或重新查询。

use mview_contracts::events::RuntimeEvent;
use tauri::{AppHandle, Emitter};

#[allow(dead_code)]
pub const RUNTIME_EVENT_CHANNEL: &str = "runtime-event";

#[allow(dead_code)]
pub fn emit_runtime_event(app: &AppHandle, event: &RuntimeEvent) -> Result<(), String> {
    app.emit(RUNTIME_EVENT_CHANNEL, event)
        .map_err(|e| format!("emit runtime-event failed: {e}"))
}
