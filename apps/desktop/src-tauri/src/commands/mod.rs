//! Tauri Commands：只做 IPC 参数转换、权限校验与应用服务调用，不含业务逻辑。

use std::sync::Arc;

use mview_application::commands::{
    CloneSessionCommand, CreateGroupCommand, CreateSessionCommand, DeleteSessionOptions,
    SaveTemplateCommand, SessionQuery, UpdateSessionCommand,
};
use mview_application::ports::ResourceUsage;
use mview_application::ports::RuntimeSnapshot;
use mview_application::scheduler::BatchTaskSummary;
use mview_contracts::commands::{
    AppInfo, BatchSessionsInput, CdpTimeoutsDto, ChromeProbeDto, ChromeProbeInput,
    CloneSessionInput, CreateGroupInput, CreateSessionInput, DeleteSessionInput,
    DiagnosticsExportDto, EnvironmentDto, ExportSessionDto, ExportTemplateDto, ImportSessionInput,
    ImportTemplateInput, InstantiateTemplateInput, LaunchConfigDto, ListOperationLogsInput,
    OperationLogDto, PortPolicyDto, ProfileConsistencyIssueDto, ProfileConsistencyReportDto,
    ResourceUsageDto, RuntimeSnapshotDto, SaveTemplateInput, SessionDto, SessionGroupDto,
    SessionIdInput, SessionQueryInput, SessionTemplateDto, SettingsDto, TaskDetailDto, TaskIdInput,
    UpdateSessionInput,
};
use mview_contracts::events::{TaskErrorPayload, TaskItemSummary};
use mview_domain::operation::OperationLog;
use mview_domain::port::PortMode;
use mview_domain::session::{Session, SessionGroup};
use mview_domain::settings::{AppSettings, CdpTimeouts};
use mview_domain::template::{LaunchConfig, SessionTemplate};
use mview_shared::error::AppResult;
use mview_shared::version::{
    APP_VERSION, DB_SCHEMA_VERSION, PROTOCOL_VERSION, SNAPSHOT_FORMAT_VERSION,
};
use tauri::State;

use crate::app::AppState;

type AppStateRef<'a> = State<'a, Arc<AppState>>;

// ---------------------------------------------------------------------------
// Mappers
// ---------------------------------------------------------------------------

fn session_to_dto(session: Session) -> SessionDto {
    SessionDto {
        id: session.id,
        name: session.name,
        note: session.note,
        start_url: session.start_url,
        group_id: session.group_id,
        tags: session.tags,
        profile_id: session.profile_id,
        proxy_id: session.proxy_id,
        template_id: session.template_id,
        extension_ids: session.extension_ids,
        ua_override: session.ua_override,
        created_at: session.created_at,
        updated_at: session.updated_at,
    }
}

fn group_to_dto(group: SessionGroup) -> SessionGroupDto {
    SessionGroupDto {
        id: group.id,
        name: group.name,
        sort_order: group.sort_order,
    }
}

fn template_to_dto(template: SessionTemplate) -> SessionTemplateDto {
    SessionTemplateDto {
        id: template.id,
        name: template.name,
        description: template.description,
        proxy_id: template.proxy_id,
        extension_ids: template.extension_ids,
        launch_config: launch_config_to_dto(template.launch_config),
        tags: template.tags,
        schema_version: template.schema_version,
    }
}

fn launch_config_to_dto(cfg: LaunchConfig) -> LaunchConfigDto {
    LaunchConfigDto {
        window_width: cfg.window_width,
        window_height: cfg.window_height,
        start_url: cfg.start_url,
        extra_args: cfg.extra_args,
    }
}

fn launch_config_from_dto(dto: LaunchConfigDto) -> LaunchConfig {
    LaunchConfig {
        window_width: dto.window_width,
        window_height: dto.window_height,
        start_url: dto.start_url,
        extra_args: dto.extra_args,
    }
}

fn settings_from_dto(dto: SettingsDto) -> AppSettings {
    AppSettings {
        chrome_path: dto.chrome_path,
        port_policy: match dto.port_policy {
            PortPolicyDto::Dynamic => PortMode::Dynamic,
            PortPolicyDto::FixedRange { start, end } => PortMode::FixedRange { start, end },
        },
        storage_root: dto.storage_root,
        max_batch_concurrency: dto.max_batch_concurrency,
        max_running_sessions: dto.max_running_sessions,
        start_timeout_ms: dto.start_timeout_ms,
        graceful_shutdown_ms: dto.graceful_shutdown_ms,
        cdp_timeouts: CdpTimeouts {
            command_ms: dto.cdp_timeouts.command_ms,
            connect_ms: dto.cdp_timeouts.connect_ms,
        },
        log_level: dto.log_level,
        remote_enabled: dto.remote_enabled,
        snapshot_ttl_secs: dto.snapshot_ttl_secs,
    }
}

fn settings_to_dto(settings: AppSettings) -> SettingsDto {
    SettingsDto {
        chrome_path: settings.chrome_path,
        port_policy: match settings.port_policy {
            PortMode::Dynamic => PortPolicyDto::Dynamic,
            PortMode::FixedRange { start, end } => PortPolicyDto::FixedRange { start, end },
        },
        storage_root: settings.storage_root,
        max_batch_concurrency: settings.max_batch_concurrency,
        max_running_sessions: settings.max_running_sessions,
        start_timeout_ms: settings.start_timeout_ms,
        graceful_shutdown_ms: settings.graceful_shutdown_ms,
        cdp_timeouts: CdpTimeoutsDto {
            command_ms: settings.cdp_timeouts.command_ms,
            connect_ms: settings.cdp_timeouts.connect_ms,
        },
        log_level: settings.log_level,
        remote_enabled: settings.remote_enabled,
        snapshot_ttl_secs: settings.snapshot_ttl_secs,
    }
}

fn log_to_dto(log: OperationLog) -> OperationLogDto {
    OperationLogDto {
        id: log.id,
        session_id: log.session_id,
        actor: log.actor,
        operation: log.operation,
        status: log.status,
        message: log.message,
        trace_id: log.trace_id,
        created_at: log.created_at,
    }
}

// ---------------------------------------------------------------------------
// System Commands
// ---------------------------------------------------------------------------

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
pub async fn get_settings(state: AppStateRef<'_>) -> AppResult<SettingsDto> {
    Ok(settings_to_dto(state.settings.get().await?))
}

#[tauri::command]
pub async fn update_settings(state: AppStateRef<'_>, input: SettingsDto) -> AppResult<SettingsDto> {
    let saved = state.settings.update(settings_from_dto(input)).await?;
    state
        .lifecycle
        .set_max_concurrency(saved.max_batch_concurrency)
        .await?;
    Ok(settings_to_dto(saved))
}

#[tauri::command]
pub fn probe_chrome(input: ChromeProbeInput) -> AppResult<ChromeProbeDto> {
    let info = mview_infrastructure::probe_chrome(input.path.as_deref())?;
    Ok(ChromeProbeDto {
        path: info.path.display().to_string(),
        version: info.version,
    })
}

#[tauri::command]
pub async fn check_profile_consistency(
    state: AppStateRef<'_>,
) -> AppResult<ProfileConsistencyReportDto> {
    let report = state.profiles.check_consistency().await?;
    Ok(ProfileConsistencyReportDto {
        profile_count: report.profile_count,
        directory_count: report.directory_count,
        issues: report
            .issues
            .into_iter()
            .map(|issue| ProfileConsistencyIssueDto {
                kind: issue.kind,
                profile_id: issue.profile_id,
                directory: issue.directory,
                message: issue.message,
            })
            .collect(),
    })
}

#[tauri::command]
pub async fn get_environment(state: AppStateRef<'_>) -> AppResult<EnvironmentDto> {
    let settings = state.settings.get().await?;
    let env =
        mview_infrastructure::detect_environment(&state.paths, settings.chrome_path.as_deref());
    Ok(EnvironmentDto {
        os: env.os,
        arch: env.arch,
        app_version: env.app_version,
        protocol_version: env.protocol_version,
        db_schema_version: env.db_schema_version,
        storage_root: env.storage_root,
        db_path: env.db_path,
        chrome_path: env.chrome_path,
        chrome_version: env.chrome_version,
        remote_default_enabled: env.remote_default_enabled,
    })
}

#[tauri::command]
pub async fn export_diagnostics(state: AppStateRef<'_>) -> AppResult<DiagnosticsExportDto> {
    let settings = state.settings.get().await?;
    let env =
        mview_infrastructure::detect_environment(&state.paths, settings.chrome_path.as_deref());
    let path = mview_infrastructure::export_diagnostics(&state.paths, env, &settings)?;
    Ok(DiagnosticsExportDto {
        path: path.display().to_string(),
    })
}

// ---------------------------------------------------------------------------
// Session Commands
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn list_sessions(
    state: AppStateRef<'_>,
    input: SessionQueryInput,
) -> AppResult<Vec<SessionDto>> {
    let sessions = state
        .sessions
        .list(SessionQuery {
            keyword: input.keyword,
            group_id: input.group_id,
            tag: input.tag,
            state: input.state,
        })
        .await?;
    Ok(sessions.into_iter().map(session_to_dto).collect())
}

#[tauri::command]
pub async fn get_session(
    state: AppStateRef<'_>,
    input: SessionIdInput,
) -> AppResult<Option<SessionDto>> {
    Ok(state.sessions.get(&input.id).await?.map(session_to_dto))
}

#[tauri::command]
pub async fn create_session(
    state: AppStateRef<'_>,
    input: CreateSessionInput,
) -> AppResult<SessionDto> {
    let session = state
        .sessions
        .create(CreateSessionCommand {
            name: input.name,
            note: input.note,
            start_url: input.start_url,
            group_id: input.group_id,
            tags: input.tags,
            template_id: input.template_id,
            proxy_id: input.proxy_id,
            extension_ids: input.extension_ids,
            ua_override: input.ua_override,
        })
        .await?;
    Ok(session_to_dto(session))
}

#[tauri::command]
pub async fn update_session(
    state: AppStateRef<'_>,
    id: String,
    input: UpdateSessionInput,
) -> AppResult<SessionDto> {
    let session = state
        .sessions
        .update(
            &id,
            UpdateSessionCommand {
                name: input.name,
                note: input.note,
                start_url: input.start_url,
                group_id: input.group_id,
                tags: input.tags,
                proxy_id: input.proxy_id,
                extension_ids: input.extension_ids,
            },
        )
        .await?;
    Ok(session_to_dto(session))
}

#[tauri::command]
pub async fn clone_session(
    state: AppStateRef<'_>,
    input: CloneSessionInput,
) -> AppResult<SessionDto> {
    let session = state
        .sessions
        .clone_session(
            &input.id,
            CloneSessionCommand {
                new_name: input.new_name,
            },
        )
        .await?;
    Ok(session_to_dto(session))
}

#[tauri::command]
pub async fn delete_session(state: AppStateRef<'_>, input: DeleteSessionInput) -> AppResult<()> {
    state
        .sessions
        .delete(
            &input.id,
            DeleteSessionOptions {
                remove_profile_directory: input.delete_profile,
                confirmed: input.confirmed,
            },
        )
        .await
}

#[tauri::command]
pub async fn list_groups(state: AppStateRef<'_>) -> AppResult<Vec<SessionGroupDto>> {
    Ok(state
        .sessions
        .list_groups()
        .await?
        .into_iter()
        .map(group_to_dto)
        .collect())
}

#[tauri::command]
pub async fn create_group(
    state: AppStateRef<'_>,
    input: CreateGroupInput,
) -> AppResult<SessionGroupDto> {
    let group = state
        .sessions
        .create_group(CreateGroupCommand {
            name: input.name,
            sort_order: input.sort_order,
        })
        .await?;
    Ok(group_to_dto(group))
}

#[tauri::command]
pub async fn delete_group(state: AppStateRef<'_>, input: SessionIdInput) -> AppResult<()> {
    state.sessions.delete_group(&input.id).await
}

// ---------------------------------------------------------------------------
// Template Commands
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn list_templates(state: AppStateRef<'_>) -> AppResult<Vec<SessionTemplateDto>> {
    Ok(state
        .templates
        .list()
        .await?
        .into_iter()
        .map(template_to_dto)
        .collect())
}

#[tauri::command]
pub async fn save_template(
    state: AppStateRef<'_>,
    input: SaveTemplateInput,
) -> AppResult<SessionTemplateDto> {
    let template = state
        .templates
        .save(SaveTemplateCommand {
            id: input.id,
            name: input.name,
            description: input.description,
            proxy_id: input.proxy_id,
            extension_ids: input.extension_ids,
            launch_config: launch_config_from_dto(input.launch_config),
            tags: input.tags,
        })
        .await?;
    Ok(template_to_dto(template))
}

#[tauri::command]
pub async fn delete_template(state: AppStateRef<'_>, input: SessionIdInput) -> AppResult<()> {
    state.templates.delete(&input.id).await
}

#[tauri::command]
pub async fn instantiate_template(
    state: AppStateRef<'_>,
    input: InstantiateTemplateInput,
) -> AppResult<SessionDto> {
    let session = state
        .templates
        .instantiate(&input.template_id, &input.name)
        .await?;
    Ok(session_to_dto(session))
}

#[tauri::command]
pub async fn export_template(
    state: AppStateRef<'_>,
    input: SessionIdInput,
) -> AppResult<ExportTemplateDto> {
    let json = state.templates.export_template(&input.id).await?;
    Ok(ExportTemplateDto { json })
}

#[tauri::command]
pub async fn import_template(
    state: AppStateRef<'_>,
    input: ImportTemplateInput,
) -> AppResult<SessionTemplateDto> {
    let template = state.templates.import_template(&input.json).await?;
    Ok(template_to_dto(template))
}

// ---------------------------------------------------------------------------
// Operation Log Commands
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn list_operation_logs(
    state: AppStateRef<'_>,
    input: ListOperationLogsInput,
) -> AppResult<Vec<OperationLogDto>> {
    let logs = state
        .logs
        .list(input.session_id.as_deref(), input.limit)
        .await?;
    Ok(logs.into_iter().map(log_to_dto).collect())
}

// ---------------------------------------------------------------------------
// Runtime Commands
// ---------------------------------------------------------------------------

fn snapshot_to_dto(snapshot: RuntimeSnapshot) -> RuntimeSnapshotDto {
    RuntimeSnapshotDto {
        session_id: snapshot.session_id,
        state: snapshot.state.as_str().to_string(),
        error: snapshot.error,
        pid: snapshot.pid,
        chrome_version: snapshot.chrome_version,
        exe_path: snapshot.exe_path,
    }
}

#[tauri::command]
pub async fn start_session(
    state: AppStateRef<'_>,
    input: SessionIdInput,
) -> AppResult<RuntimeSnapshotDto> {
    Ok(snapshot_to_dto(
        state.lifecycle.start_session(&input.id).await?,
    ))
}

#[tauri::command]
pub async fn stop_session(
    state: AppStateRef<'_>,
    input: SessionIdInput,
) -> AppResult<RuntimeSnapshotDto> {
    Ok(snapshot_to_dto(
        state.lifecycle.stop_session(&input.id).await?,
    ))
}

#[tauri::command]
pub async fn restart_session(
    state: AppStateRef<'_>,
    input: SessionIdInput,
) -> AppResult<RuntimeSnapshotDto> {
    Ok(snapshot_to_dto(
        state.lifecycle.restart_session(&input.id).await?,
    ))
}

#[tauri::command]
pub async fn get_session_runtime(
    state: AppStateRef<'_>,
    input: SessionIdInput,
) -> AppResult<Option<RuntimeSnapshotDto>> {
    Ok(state.runtime.status(&input.id).await?.map(snapshot_to_dto))
}

#[tauri::command]
pub async fn list_session_runtimes(state: AppStateRef<'_>) -> AppResult<Vec<RuntimeSnapshotDto>> {
    Ok(state
        .runtime
        .list_statuses()
        .await?
        .into_iter()
        .map(snapshot_to_dto)
        .collect())
}

fn task_to_dto(summary: BatchTaskSummary) -> TaskDetailDto {
    TaskDetailDto {
        task_id: summary.task_id,
        operation: summary.operation.as_str().to_string(),
        status: summary.status,
        summary: mview_contracts::events::TaskSummary {
            total: summary.total,
            succeeded: summary.succeeded,
            failed: summary.failed,
            skipped: summary.skipped,
            cancelled: summary.cancelled,
            items: summary
                .items
                .into_iter()
                .map(|item| TaskItemSummary {
                    session_id: item.session_id,
                    task_id: item.task_id,
                    status: item.status.as_str().to_string(),
                    error: item.error.map(|err| TaskErrorPayload {
                        code: err.code,
                        message: err.message,
                        retryable: err.retryable,
                    }),
                })
                .collect(),
        },
    }
}

#[tauri::command]
pub async fn batch_start_sessions(
    state: AppStateRef<'_>,
    input: BatchSessionsInput,
) -> AppResult<TaskDetailDto> {
    Ok(task_to_dto(
        state.lifecycle.start_batch(input.session_ids).await?,
    ))
}

#[tauri::command]
pub async fn batch_stop_sessions(
    state: AppStateRef<'_>,
    input: BatchSessionsInput,
) -> AppResult<TaskDetailDto> {
    Ok(task_to_dto(
        state.lifecycle.stop_batch(input.session_ids).await?,
    ))
}

#[tauri::command]
pub async fn batch_restart_sessions(
    state: AppStateRef<'_>,
    input: BatchSessionsInput,
) -> AppResult<TaskDetailDto> {
    Ok(task_to_dto(
        state.lifecycle.restart_batch(input.session_ids).await?,
    ))
}

#[tauri::command]
pub async fn get_task(state: AppStateRef<'_>, input: TaskIdInput) -> AppResult<TaskDetailDto> {
    Ok(task_to_dto(state.lifecycle.get_task(&input.task_id).await?))
}

#[tauri::command]
pub async fn cancel_task(state: AppStateRef<'_>, input: TaskIdInput) -> AppResult<TaskDetailDto> {
    Ok(task_to_dto(
        state.lifecycle.cancel_task(&input.task_id).await?,
    ))
}

fn usage_to_dto(usage: ResourceUsage) -> ResourceUsageDto {
    ResourceUsageDto {
        session_id: usage.session_id,
        pid: usage.pid,
        cpu_percent: usage.cpu_percent,
        memory_bytes: usage.memory_bytes,
        handle_count: usage.handle_count,
        process_count: usage.process_count,
        sampled_at_ms: usage.sampled_at_ms,
    }
}

#[tauri::command]
pub async fn list_session_resource_usage(
    state: AppStateRef<'_>,
) -> AppResult<Vec<ResourceUsageDto>> {
    Ok(state
        .monitor
        .sample_all()
        .await?
        .into_iter()
        .map(usage_to_dto)
        .collect())
}

#[tauri::command]
pub async fn get_session_resource_usage(
    state: AppStateRef<'_>,
    input: SessionIdInput,
) -> AppResult<Option<ResourceUsageDto>> {
    Ok(state.monitor.sample(&input.id).await?.map(usage_to_dto))
}

#[tauri::command]
pub async fn export_session(
    state: AppStateRef<'_>,
    input: SessionIdInput,
) -> AppResult<ExportSessionDto> {
    let json = state.sessions.export_session(&input.id).await?;
    Ok(ExportSessionDto { json })
}

#[tauri::command]
pub async fn import_session(
    state: AppStateRef<'_>,
    input: ImportSessionInput,
) -> AppResult<SessionDto> {
    let session = state.sessions.import_session(&input.json).await?;
    Ok(session_to_dto(session))
}
