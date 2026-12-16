//! 组合根（Composition Root）：初始化数据目录、日志、SQLite 迁移并装配服务依赖。

use std::path::PathBuf;
use std::sync::Arc;

use mview_application::ports::{
    BrowserRuntime, GroupRepository, OperationLogRepository, ProfileRepository, ResourceMonitor,
    RuntimeQuery, RuntimeRepository, SessionRepository, SettingsRepository, TemplateRepository,
};
use mview_application::services::lifecycle_service::{LifecycleService, LifecycleServiceImpl};
use mview_application::services::profile_service::{ProfileService, ProfileServiceImpl};
use mview_application::services::session_service::{SessionService, SessionServiceImpl};
use mview_application::services::settings_service::{SettingsService, SettingsServiceImpl};
use mview_application::services::template_service::{TemplateService, TemplateServiceImpl};
use mview_application::{EventBus, SchedulerConfig, TaskScheduler};
use mview_infrastructure::database::{
    Db, SqliteGroupRepository, SqliteOperationLogRepository, SqliteProfileRepository,
    SqliteRuntimeQuery, SqliteRuntimeRepository, SqliteSessionRepository, SqliteSettingsRepository,
    SqliteTemplateRepository,
};
use mview_infrastructure::filesystem::FileSystemProfileFs;
use mview_infrastructure::{
    init_jsonl_logging, AppPaths, ChromeRuntime, PortAllocator, SystemProcessSupervisor,
    SystemResourceMonitor,
};
use mview_shared::error::{AppError, AppResult};

use crate::app::AppState;

pub fn resolve_app_paths() -> AppPaths {
    AppPaths::new(default_data_dir())
}

pub fn build_state() -> AppResult<Arc<AppState>> {
    let paths = resolve_app_paths();
    paths.ensure_layout()?;

    let log_level = default_log_level();
    init_jsonl_logging(&paths.logs_dir(), &log_level)?;

    let db = Db::open(&paths.db_path()).map_err(|e| e.into_app_error())?;
    tracing::info!(root = %paths.root().display(), "sqlite database migrated");

    let session_repo: Arc<dyn SessionRepository> =
        Arc::new(SqliteSessionRepository::new(db.clone()));
    let group_repo: Arc<dyn GroupRepository> = Arc::new(SqliteGroupRepository::new(db.clone()));
    let profile_repo: Arc<dyn ProfileRepository> =
        Arc::new(SqliteProfileRepository::new(db.clone()));
    let template_repo: Arc<dyn TemplateRepository> =
        Arc::new(SqliteTemplateRepository::new(db.clone()));
    let log_repo: Arc<dyn OperationLogRepository> =
        Arc::new(SqliteOperationLogRepository::new(db.clone()));
    let settings_repo: Arc<dyn SettingsRepository> =
        Arc::new(SqliteSettingsRepository::new(db.clone()));
    let runtime_query: Arc<dyn RuntimeQuery> = Arc::new(SqliteRuntimeQuery::new(db.clone()));
    let runtime_repo: Arc<dyn RuntimeRepository> =
        Arc::new(SqliteRuntimeRepository::new(db.clone()));

    let profile_fs = Arc::new(FileSystemProfileFs::new(paths.clone()));
    let profile_service: Arc<dyn ProfileService> = Arc::new(ProfileServiceImpl::new(
        profile_repo.clone(),
        profile_fs,
        runtime_query.clone(),
    ));

    let session_service: Arc<dyn SessionService> = Arc::new(SessionServiceImpl::new(
        session_repo.clone(),
        group_repo,
        template_repo.clone(),
        profile_service.clone(),
        runtime_query,
        log_repo.clone(),
    ));

    let template_service: Arc<dyn TemplateService> = Arc::new(TemplateServiceImpl::new(
        template_repo.clone(),
        session_service.clone(),
    ));

    let settings_service: Arc<dyn SettingsService> =
        Arc::new(SettingsServiceImpl::new(settings_repo));

    let events = EventBus::default();
    let processes: Arc<dyn mview_application::ports::ProcessSupervisor> =
        Arc::new(SystemProcessSupervisor::new());
    let ports = Arc::new(PortAllocator::new());
    let runtime_impl = Arc::new(ChromeRuntime::new(
        session_repo,
        template_repo,
        profile_repo,
        settings_service.clone(),
        runtime_repo.clone(),
        log_repo.clone(),
        events.clone(),
        paths.clone(),
        processes,
        ports,
    ));
    // 后台心跳/崩溃识别（约 3 秒间隔）。
    let _monitor_handle = runtime_impl.spawn_monitor();
    let runtime: Arc<dyn BrowserRuntime> = runtime_impl;
    let scheduler = Arc::new(TaskScheduler::new(SchedulerConfig::default())?);
    let lifecycle: Arc<dyn LifecycleService> = Arc::new(LifecycleServiceImpl::new(
        runtime.clone(),
        log_repo.clone(),
        events.clone(),
        scheduler,
    ));
    let monitor: Arc<dyn ResourceMonitor> = Arc::new(SystemResourceMonitor::new(runtime_repo));

    Ok(Arc::new(AppState {
        paths,
        events,
        settings: settings_service,
        sessions: session_service,
        profiles: profile_service,
        templates: template_service,
        lifecycle,
        runtime,
        monitor,
        logs: log_repo,
    }))
}

fn default_log_level() -> String {
    "info".to_string()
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

#[allow(dead_code)]
fn startup_error(code: &str, message: impl Into<String>) -> AppError {
    AppError::new(code, message)
}
