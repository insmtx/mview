//! 启动引导：初始化日志、存储目录，后续在此接入 SQLite 迁移与运行时对账。

use std::path::PathBuf;

use crate::app::AppState;

pub fn resolve_app_paths() -> mview_infrastructure::AppPaths {
    mview_infrastructure::AppPaths::new(default_data_dir())
}

pub fn initialize(state: &AppState) -> Result<(), Box<dyn std::error::Error>> {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "mview=info".into()),
        )
        .try_init();

    state.paths.ensure_layout()?;
    tracing::info!(root = %state.paths.root().display(), "mview storage initialized");
    // M0: 目录初始化完成；M1 在此接入 database::run_migrations、runtime reconcile 等。
    Ok(())
}

#[cfg(target_os = "windows")]
fn default_data_dir() -> PathBuf {
    match std::env::var_os("LOCALAPPDATA") {
        Some(base) => PathBuf::from(base).join("mview"),
        None => PathBuf::from("mview-data"),
    }
}

#[cfg(target_os = "macos")]
fn default_data_dir() -> PathBuf {
    match std::env::var_os("HOME") {
        Some(home) => PathBuf::from(home)
            .join("Library")
            .join("Application Support")
            .join("mview"),
        None => PathBuf::from("mview-data"),
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
fn default_data_dir() -> PathBuf {
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
        return PathBuf::from(xdg).join("mview");
    }
    match std::env::var_os("HOME") {
        Some(home) => PathBuf::from(home).join(".local/share/mview"),
        None => PathBuf::from("mview-data"),
    }
}
