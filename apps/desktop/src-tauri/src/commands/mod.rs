//! Tauri Commands：只做 IPC 参数转换、权限校验与应用服务调用，不含业务逻辑。

use std::sync::Arc;

use mview_contracts::commands::{
    AppInfo, CreateSessionInput, DeleteSessionInput, SessionDto, SessionIdInput,
};
use mview_shared::error::AppError;
use mview_shared::version::{
    APP_VERSION, DB_SCHEMA_VERSION, PROTOCOL_VERSION, SNAPSHOT_FORMAT_VERSION,
};
use tauri::State;

use crate::app::AppState;

#[tauri::command]
pub fn get_app_info() -> AppInfo {
    AppInfo {
        app_version: APP_VERSION.to_string(),
        protocol_version: PROTOCOL_VERSION.get(),
        db_schema_version: DB_SCHEMA_VERSION,
        snapshot_format_version: SNAPSHOT_FORMAT_VERSION,
    }
}

#[tauri::command]
pub fn list_sessions(
    _state: State<'_, Arc<AppState>>,
) -> Result<Vec<SessionDto>, AppError> {
    // M1 接入 SessionService 后替换。
    Err(AppError::new(
        "UNSUPPORTED",
        "session repository is not wired yet (M0 skeleton)",
    ))
}

#[tauri::command]
pub fn create_session(
    _state: State<'_, Arc<AppState>>,
    _input: CreateSessionInput,
) -> Result<SessionDto, AppError> {
    Err(AppError::new(
        "UNSUPPORTED",
        "session service is not wired yet (M0 skeleton)",
    ))
}

#[tauri::command]
pub fn delete_session(
    _state: State<'_, Arc<AppState>>,
    _input: DeleteSessionInput,
) -> Result<(), AppError> {
    Err(AppError::new(
        "UNSUPPORTED",
        "session service is not wired yet (M0 skeleton)",
    ))
}

#[tauri::command]
pub fn start_session(
    _state: State<'_, Arc<AppState>>,
    _input: SessionIdInput,
) -> Result<(), AppError> {
    Err(AppError::new(
        "UNSUPPORTED",
        "lifecycle service is not wired yet (M0 skeleton)",
    ))
}

#[tauri::command]
pub fn stop_session(
    _state: State<'_, Arc<AppState>>,
    _input: SessionIdInput,
) -> Result<(), AppError> {
    Err(AppError::new(
        "UNSUPPORTED",
        "lifecycle service is not wired yet (M0 skeleton)",
    ))
}
