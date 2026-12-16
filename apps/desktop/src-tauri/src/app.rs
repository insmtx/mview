//! Tauri 应用装配：注册状态、启动引导与白名单 Commands。

use std::sync::Arc;

use mview_application::EventBus;
use mview_infrastructure::AppPaths;
use tauri::Manager;

/// 进程级应用状态。WebView 重载不影响 Rust 侧会话管理。
pub struct AppState {
    pub paths: AppPaths,
    #[allow(dead_code)]
    pub events: EventBus,
}

pub fn run() {
    let paths = bootstrap::resolve_app_paths();
    let state = Arc::new(AppState {
        paths,
        events: EventBus::default(),
    });

    tauri::Builder::default()
        .manage(state)
        .setup(|app| {
            let state = app.state::<Arc<AppState>>();
            bootstrap::initialize(&state)?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_app_info,
            commands::list_sessions,
            commands::create_session,
            commands::delete_session,
            commands::start_session,
            commands::stop_session,
        ])
        .run(tauri::generate_context!())
        .expect("failed to run mview desktop application");
}
