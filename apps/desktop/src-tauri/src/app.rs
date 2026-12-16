//! Tauri 应用装配：注册状态、启动引导与白名单 Commands。

use std::sync::Arc;

use mview_application::ports::{OperationLogRepository, ResourceMonitor};
use mview_application::services::lifecycle_service::LifecycleService;
use mview_application::services::profile_service::ProfileService;
use mview_application::services::session_service::SessionService;
use mview_application::services::settings_service::SettingsService;
use mview_application::services::template_service::TemplateService;
use mview_application::EventBus;
use mview_contracts::events::{RuntimeEvent, TaskErrorPayload, TaskItemSummary, TaskSummary};
use mview_domain::browser::BrowserState;
use mview_domain::events::DomainEvent;
use mview_infrastructure::{AppPaths, ChromeRuntime};
use tauri::Manager;

use crate::commands;
use crate::events::emit_runtime_event;

/// 进程级应用状态。WebView 重载不影响 Rust 侧会话管理。
pub struct AppState {
    pub paths: AppPaths,
    pub events: EventBus,
    pub settings: Arc<dyn SettingsService>,
    pub sessions: Arc<dyn SessionService>,
    pub profiles: Arc<dyn ProfileService>,
    pub templates: Arc<dyn TemplateService>,
    pub lifecycle: Arc<dyn LifecycleService>,
    pub runtime: Arc<dyn mview_application::ports::BrowserRuntime>,
    pub runtime_impl: Arc<ChromeRuntime>,
    pub monitor: Arc<dyn ResourceMonitor>,
    pub logs: Arc<dyn OperationLogRepository>,
}

fn to_runtime_event(event: &DomainEvent) -> Option<RuntimeEvent> {
    match event {
        DomainEvent::SessionStateChanged { session_id, to, .. } => match to {
            BrowserState::Starting => Some(RuntimeEvent::SessionStarting {
                session_id: session_id.clone(),
            }),
            BrowserState::Running => Some(RuntimeEvent::SessionRunning {
                session_id: session_id.clone(),
            }),
            BrowserState::Stopping => Some(RuntimeEvent::SessionStopping {
                session_id: session_id.clone(),
            }),
            BrowserState::Stopped => Some(RuntimeEvent::SessionStopped {
                session_id: session_id.clone(),
            }),
            BrowserState::Crashed => Some(RuntimeEvent::SessionCrashed {
                session_id: session_id.clone(),
                reason: "browser process crashed".to_string(),
            }),
            BrowserState::Recovering | BrowserState::Error => None,
        },
        DomainEvent::SessionCrashed { session_id, reason } => Some(RuntimeEvent::SessionCrashed {
            session_id: session_id.clone(),
            reason: reason.clone(),
        }),
        DomainEvent::TaskProgress {
            task_id,
            status,
            total,
            succeeded,
            failed,
            skipped,
            cancelled,
            items,
            ..
        } => Some(RuntimeEvent::TaskProgress {
            task_id: task_id.clone(),
            status: status.clone(),
            summary: TaskSummary {
                total: *total,
                succeeded: *succeeded,
                failed: *failed,
                skipped: *skipped,
                cancelled: *cancelled,
                items: items
                    .iter()
                    .map(|item| TaskItemSummary {
                        session_id: item.session_id.clone(),
                        task_id: item.task_id.clone(),
                        status: item.status.clone(),
                        error: item.error_code.as_ref().map(|code| TaskErrorPayload {
                            code: code.clone(),
                            message: item.error_message.clone().unwrap_or_default(),
                            retryable: item.retryable,
                        }),
                    })
                    .collect(),
            },
        }),
        DomainEvent::SnapshotChanged { .. } => None,
    }
}

pub fn run() {
    let state = match crate::bootstrap::build_state() {
        Ok(state) => state,
        Err(err) => {
            eprintln!("mview startup failed: {err}");
            return;
        }
    };

    tauri::Builder::default()
        .manage(state)
        .setup(|app| {
            let state = app.state::<Arc<AppState>>().inner().clone();

            // 后台心跳/崩溃识别（约 3 秒间隔），在 Tauri 异步运行时中启动。
            let monitor_runtime = state.runtime_impl.clone();
            tauri::async_runtime::spawn(async move {
                monitor_runtime.run_heartbeat_loop().await;
            });

            // 启动对账：恢复可识别实例，修正已退出实例与端口租约。
            let reconcile_state = state.clone();
            tauri::async_runtime::spawn(async move {
                if let Err(err) = reconcile_state.lifecycle.reconcile().await {
                    tracing::warn!(%err, "runtime reconcile failed");
                }
                // 应用持久化的批量并发上限。
                if let Ok(settings) = reconcile_state.settings.get().await {
                    if let Err(err) = reconcile_state
                        .lifecycle
                        .set_max_concurrency(settings.max_batch_concurrency)
                        .await
                    {
                        tracing::warn!(%err, "apply batch concurrency failed");
                    }
                }
            });

            // 领域事件 → 前端 RuntimeEvent 桥接。
            let handle = app.handle().clone();
            let event_state = app.state::<Arc<AppState>>().inner().clone();
            tauri::async_runtime::spawn(async move {
                let mut receiver = event_state.events.subscribe();
                while let Ok(event) = receiver.recv().await {
                    if let Some(runtime_event) = to_runtime_event(&event) {
                        let _ = emit_runtime_event(&handle, &runtime_event);
                    }
                }
            });

            tracing::info!("mview desktop initialized");
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_app_info,
            commands::get_settings,
            commands::update_settings,
            commands::get_environment,
            commands::export_diagnostics,
            commands::list_sessions,
            commands::get_session,
            commands::create_session,
            commands::update_session,
            commands::clone_session,
            commands::delete_session,
            commands::list_groups,
            commands::create_group,
            commands::delete_group,
            commands::list_templates,
            commands::save_template,
            commands::delete_template,
            commands::instantiate_template,
            commands::export_template,
            commands::import_template,
            commands::list_operation_logs,
            commands::start_session,
            commands::stop_session,
            commands::restart_session,
            commands::get_session_runtime,
            commands::list_session_runtimes,
            commands::batch_start_sessions,
            commands::batch_stop_sessions,
            commands::batch_restart_sessions,
            commands::get_task,
            commands::cancel_task,
            commands::probe_chrome,
            commands::check_profile_consistency,
            commands::export_session,
            commands::import_session,
            commands::list_session_resource_usage,
            commands::get_session_resource_usage,
        ])
        .run(tauri::generate_context!())
        .expect("failed to run mview desktop application");
}
