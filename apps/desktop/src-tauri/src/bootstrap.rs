//! 桌面端组合根：在共享装配逻辑之上初始化日志并附加 Tauri 状态。

use std::sync::Arc;

use mview_bootstrap::AppContext;
use mview_infrastructure::filesystem::AppPaths;
use mview_infrastructure::init_jsonl_logging;
use mview_shared::error::AppResult;

use crate::app::AppState;

pub fn resolve_app_paths() -> AppPaths {
    mview_bootstrap::resolve_app_paths()
}

pub fn build_state() -> AppResult<Arc<AppState>> {
    let paths = resolve_app_paths();
    paths.ensure_layout()?;

    let log_level = default_log_level();
    init_jsonl_logging(&paths.logs_dir(), &log_level)?;

    let AppContext {
        paths,
        events,
        settings,
        sessions,
        profiles,
        templates,
        lifecycle,
        runtime,
        runtime_impl,
        monitor,
        logs,
    } = mview_bootstrap::build_state(paths)?;

    Ok(Arc::new(AppState {
        paths,
        events,
        settings,
        sessions,
        profiles,
        templates,
        lifecycle,
        runtime,
        runtime_impl,
        monitor,
        logs,
    }))
}

fn default_log_level() -> String {
    "info".to_string()
}
