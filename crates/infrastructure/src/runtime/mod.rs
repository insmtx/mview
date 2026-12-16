//! Chrome 浏览器运行时实现：启动/关闭/状态机/应用重启对账。
//!
//! 所有启停必须经此管理；禁止业务层直接拼命令行或操作进程。

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use mview_application::ports::{
    BrowserRuntime, LaunchRequest, LaunchSpec, OperationLogRepository, ProcessIdentity,
    ProcessSupervisor, RuntimeRepository, RuntimeSnapshot, SessionRepository,
};
use mview_application::services::audit::record_operation;
use mview_application::services::settings_service::SettingsService;
use mview_application::EventBus;
use mview_domain::browser::{transition, BrowserEvent, BrowserState};
use mview_domain::events::DomainEvent;
use mview_domain::port::{parse_devtools_active_port, DevToolsEndpoint, PortLease, PortMode};
use mview_domain::runtime::RuntimeInstance;
use mview_domain::settings::AppSettings;
use mview_shared::error::{AppError, AppResult};
use mview_shared::now_unix_secs;
use uuid::Uuid;

use crate::chrome::{build_launch_args, discover_chrome, LaunchArguments};
use crate::filesystem::AppPaths;
use crate::port::PortAllocator;

pub struct ChromeRuntime {
    sessions: Arc<dyn SessionRepository>,
    settings: Arc<dyn SettingsService>,
    instances: Arc<dyn RuntimeRepository>,
    logs: Arc<dyn OperationLogRepository>,
    events: EventBus,
    paths: AppPaths,
    processes: Arc<dyn ProcessSupervisor>,
    ports: Arc<PortAllocator>,
}

impl ChromeRuntime {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        sessions: Arc<dyn SessionRepository>,
        settings: Arc<dyn SettingsService>,
        instances: Arc<dyn RuntimeRepository>,
        logs: Arc<dyn OperationLogRepository>,
        events: EventBus,
        paths: AppPaths,
        processes: Arc<dyn ProcessSupervisor>,
        ports: Arc<PortAllocator>,
    ) -> Self {
        Self {
            sessions,
            settings,
            instances,
            logs,
            events,
            paths,
            processes,
            ports,
        }
    }

    async fn log(&self, session_id: &str, operation: &str, status: &str, message: &str) {
        record_operation(
            self.logs.as_ref(),
            Some(session_id),
            operation,
            status,
            message,
        )
        .await;
    }

    fn emit_state(&self, session_id: &str, from: BrowserState, to: BrowserState) {
        self.events.publish(DomainEvent::SessionStateChanged {
            session_id: session_id.to_string(),
            from,
            to,
        });
    }

    fn resolve_chrome(&self, settings: &AppSettings) -> AppResult<PathBuf> {
        match settings.chrome_path.as_deref() {
            Some(configured) if !configured.trim().is_empty() => {
                let path = PathBuf::from(configured);
                if path.is_file() {
                    Ok(path)
                } else {
                    Err(AppError::new(
                        "CHROME_NOT_FOUND",
                        "configured Chrome executable does not exist",
                    ))
                }
            }
            _ => discover_chrome().ok_or_else(|| {
                AppError::new(
                    "CHROME_NOT_FOUND",
                    "Chrome executable not found; configure it in settings",
                )
            }),
        }
    }

    fn identity_of(instance: &RuntimeInstance) -> Option<ProcessIdentity> {
        Some(ProcessIdentity {
            pid: instance.pid?,
            started_at: instance.process_started_at?,
            exe_path: instance.exe_path.clone()?,
            profile_dir: instance.profile_dir.clone(),
        })
    }

    async fn mark_failed_start(
        &self,
        instance: &mut RuntimeInstance,
        lease: &PortLease,
        err: &AppError,
        identity: Option<&ProcessIdentity>,
    ) {
        if let Some(identity) = identity {
            let _ = self.processes.terminate_tree(identity, 1_000).await;
        }
        let from = instance.state;
        if let Ok(next) = transition(from, BrowserEvent::Fail) {
            instance.state = next;
            self.emit_state(&instance.session_id, from, next);
        }
        instance.error_code = Some(err.code.clone());
        instance.stopped_at = Some(now_unix_secs());
        let _ = self.instances.save(instance).await;
        self.ports.release(lease);
    }
}

#[async_trait]
impl BrowserRuntime for ChromeRuntime {
    async fn start(&self, request: LaunchRequest) -> AppResult<RuntimeSnapshot> {
        let session_id = request.session_id;
        if let Some(existing) = self.instances.find_active_for_session(&session_id).await? {
            return Err(AppError::new(
                "SESSION_ALREADY_RUNNING",
                format!("session is already active ({})", existing.state),
            ));
        }
        let session = self
            .sessions
            .get(&session_id)
            .await?
            .ok_or_else(|| AppError::new("SESSION_NOT_FOUND", "session not found"))?;
        if let Some(active) = self
            .instances
            .find_active_for_profile(&session.profile_id)
            .await?
        {
            return Err(AppError::new(
                "PROFILE_BUSY",
                format!("profile is in use by session {}", active.session_id),
            ));
        }

        let profile_dir = self.paths.profile_dir(&session.profile_id)?;
        if !profile_dir.is_dir() {
            return Err(AppError::new(
                "PROFILE_PATH_INVALID",
                "profile directory does not exist",
            ));
        }

        let settings = self.settings.get().await?;
        let chrome_path = self.resolve_chrome(&settings)?;
        let lease = self.ports.acquire(&settings.port_policy, &session_id)?;

        let now = now_unix_secs();
        let mut instance = RuntimeInstance {
            id: Uuid::new_v4().to_string(),
            session_id: session_id.clone(),
            profile_id: session.profile_id.clone(),
            pid: None,
            process_started_at: None,
            exe_path: None,
            profile_dir: profile_dir.display().to_string(),
            debug_port: None,
            ws_endpoint: None,
            state: BrowserState::Starting,
            last_heartbeat_at: None,
            error_code: None,
            started_at: now,
            stopped_at: None,
        };
        if let Err(err) = self.instances.save(&instance).await {
            self.ports.release(&lease);
            if err.code == "VALIDATION_CONFLICT" {
                return Err(AppError::new(
                    "SESSION_ALREADY_RUNNING",
                    "session or profile already has an active runtime",
                ));
            }
            return Err(err);
        }
        self.emit_state(&session_id, BrowserState::Stopped, BrowserState::Starting);

        // 清理上次残留的端点文件，避免误读旧端口。
        let active_port_file = profile_dir.join("DevToolsActivePort");
        let _ = std::fs::remove_file(&active_port_file);

        let args = match build_launch_args(&LaunchArguments {
            user_data_dir: profile_dir.clone(),
            remote_debugging_port: lease.port,
            window_size: None,
            proxy_server: None,
            load_extensions: Vec::new(),
            extra_args: Vec::new(),
        }) {
            Ok(args) => args,
            Err(err) => {
                self.mark_failed_start(&mut instance, &lease, &err, None).await;
                self.log(&session_id, "runtime.start", "failed", &err.code).await;
                return Err(err);
            }
        };

        let launched = match self
            .processes
            .launch(LaunchSpec {
                program: chrome_path.display().to_string(),
                args,
                working_dir: None,
            })
            .await
        {
            Ok(launched) => launched,
            Err(err) => {
                self.mark_failed_start(&mut instance, &lease, &err, None).await;
                self.log(&session_id, "runtime.start", "failed", &err.code).await;
                return Err(err);
            }
        };

        let identity = ProcessIdentity {
            pid: launched.pid,
            started_at: launched.started_at,
            exe_path: chrome_path.display().to_string(),
            profile_dir: profile_dir.display().to_string(),
        };
        instance.pid = Some(identity.pid);
        instance.process_started_at = Some(identity.started_at);
        instance.exe_path = Some(identity.exe_path.clone());

        let endpoint = match wait_for_ready(
            self.processes.as_ref(),
            &identity,
            &active_port_file,
            &settings.port_policy,
            lease.port,
            settings.start_timeout_ms,
        )
        .await
        {
            Ok(endpoint) => endpoint,
            Err(err) => {
                self.mark_failed_start(&mut instance, &lease, &err, Some(&identity))
                    .await;
                self.log(&session_id, "runtime.start", "failed", &err.code).await;
                return Err(err);
            }
        };

        instance.debug_port = Some(endpoint.port);
        instance.ws_endpoint = Some(format!(
            "ws://127.0.0.1:{}{}",
            endpoint.port, endpoint.browser_ws_path
        ));
        let from = instance.state;
        let next =
            transition(from, BrowserEvent::Ready).map_err(mview_application::to_app_error)?;
        instance.state = next;
        instance.last_heartbeat_at = Some(now_unix_secs());
        if let Err(err) = self.instances.save(&instance).await {
            let _ = self.processes.terminate_tree(&identity, 1_000).await;
            self.ports.release(&lease);
            let from = instance.state;
            if let Ok(next) = transition(from, BrowserEvent::Crash) {
                instance.state = next;
                self.emit_state(&session_id, from, next);
            }
            instance.error_code = Some(err.code.clone());
            instance.stopped_at = Some(now_unix_secs());
            let _ = self.instances.save(&instance).await;
            return Err(err);
        }
        self.emit_state(&session_id, from, next);
        self.log(
            &session_id,
            "runtime.start",
            "success",
            "browser process ready",
        )
        .await;
        Ok(RuntimeSnapshot {
            session_id,
            state: instance.state,
            error: None,
        })
    }

    async fn stop(&self, session_id: &str) -> AppResult<RuntimeSnapshot> {
        let Some(mut instance) = self.instances.find_active_for_session(session_id).await? else {
            return Ok(RuntimeSnapshot {
                session_id: session_id.to_string(),
                state: BrowserState::Stopped,
                error: None,
            });
        };

        let from = instance.state;
        let next = if from == BrowserState::Stopping {
            BrowserState::Stopping
        } else {
            let next =
                transition(from, BrowserEvent::Stop).map_err(mview_application::to_app_error)?;
            instance.state = next;
            self.emit_state(session_id, from, next);
            next
        };
        instance.error_code = None;
        instance.last_heartbeat_at = Some(now_unix_secs());
        self.instances.save(&instance).await?;

        if let Some(identity) = Self::identity_of(&instance) {
            let timeout_ms = match self.settings.get().await {
                Ok(settings) => settings.graceful_shutdown_ms,
                Err(_) => 10_000,
            };
            if let Err(err) = self.processes.terminate_tree(&identity, timeout_ms).await {
                // 进程可能仍存活：保留 active 状态阻止重复启动，允许重试关闭。
                instance.error_code = Some(err.code.clone());
                let _ = self.instances.save(&instance).await;
                self.log(session_id, "runtime.stop", "failed", &err.code).await;
                return Err(err);
            }
        }

        let stopped =
            transition(next, BrowserEvent::Stopped).map_err(mview_application::to_app_error)?;
        instance.state = stopped;
        instance.stopped_at = Some(now_unix_secs());
        instance.last_heartbeat_at = Some(now_unix_secs());
        self.instances.save(&instance).await?;
        if let Some(port) = instance.debug_port {
            self.ports.release(&PortLease {
                session_id: session_id.to_string(),
                port,
            });
        } else {
            self.ports.release_session(session_id);
        }
        self.emit_state(session_id, next, stopped);
        self.log(
            session_id,
            "runtime.stop",
            "success",
            "browser process stopped",
        )
        .await;
        Ok(RuntimeSnapshot {
            session_id: session_id.to_string(),
            state: stopped,
            error: None,
        })
    }

    async fn status(&self, session_id: &str) -> AppResult<Option<RuntimeSnapshot>> {
        let Some(mut instance) = self.instances.find_active_for_session(session_id).await? else {
            return Ok(None);
        };
        if matches!(
            instance.state,
            BrowserState::Starting | BrowserState::Running | BrowserState::Recovering
        ) {
            let alive = match Self::identity_of(&instance) {
                Some(identity) => self.processes.is_alive(&identity).await.unwrap_or(false),
                None => false,
            };
            if !alive {
                let from = instance.state;
                instance.state = BrowserState::Crashed;
                instance.error_code = Some("RUNTIME_PROCESS_EXITED".to_string());
                instance.stopped_at = Some(now_unix_secs());
                instance.last_heartbeat_at = Some(now_unix_secs());
                let _ = self.instances.save(&instance).await;
                self.ports.release_session(session_id);
                self.emit_state(session_id, from, BrowserState::Crashed);
                self.events.publish(DomainEvent::SessionCrashed {
                    session_id: session_id.to_string(),
                    reason: "browser process exited unexpectedly".to_string(),
                });
            }
        }
        Ok(Some(RuntimeSnapshot {
            session_id: session_id.to_string(),
            state: instance.state,
            error: instance.error_code,
        }))
    }

    async fn reconcile(&self) -> AppResult<()> {
        let active = self.instances.list_active().await?;
        let graceful_timeout_ms = self
            .settings
            .get()
            .await
            .map(|s| s.graceful_shutdown_ms)
            .unwrap_or(10_000);

        for mut instance in active {
            if instance.state == BrowserState::Stopping {
                if let Some(identity) = Self::identity_of(&instance) {
                    let _ = self
                        .processes
                        .terminate_tree(&identity, graceful_timeout_ms)
                        .await;
                }
                let from = instance.state;
                instance.state = BrowserState::Stopped;
                instance.stopped_at = Some(now_unix_secs());
                instance.last_heartbeat_at = Some(now_unix_secs());
                let _ = self.instances.save(&instance).await;
                self.ports.release_session(&instance.session_id);
                self.emit_state(&instance.session_id, from, BrowserState::Stopped);
                continue;
            }

            let alive = match Self::identity_of(&instance) {
                Some(identity) => self.processes.is_alive(&identity).await.unwrap_or(false),
                None => false,
            };

            if alive {
                if let Some(port) = instance.debug_port {
                    self.ports.reserve(port, &instance.session_id);
                }
                if instance.state != BrowserState::Running {
                    let from = instance.state;
                    instance.state = BrowserState::Running;
                    instance.error_code = None;
                    instance.last_heartbeat_at = Some(now_unix_secs());
                    self.instances.save(&instance).await?;
                    self.emit_state(&instance.session_id, from, BrowserState::Running);
                } else {
                    instance.last_heartbeat_at = Some(now_unix_secs());
                    self.instances.save(&instance).await?;
                }
            } else {
                let from = instance.state;
                instance.state = BrowserState::Crashed;
                instance.error_code = Some("RUNTIME_PROCESS_EXITED".to_string());
                instance.stopped_at = Some(now_unix_secs());
                instance.last_heartbeat_at = Some(now_unix_secs());
                self.instances.save(&instance).await?;
                self.ports.release_session(&instance.session_id);
                self.emit_state(&instance.session_id, from, BrowserState::Crashed);
                self.events.publish(DomainEvent::SessionCrashed {
                    session_id: instance.session_id.clone(),
                    reason: "process not found during startup reconciliation".to_string(),
                });
            }
        }
        Ok(())
    }
}

async fn wait_for_ready(
    processes: &dyn ProcessSupervisor,
    identity: &ProcessIdentity,
    active_port_file: &Path,
    mode: &PortMode,
    leased_port: u16,
    timeout_ms: u64,
) -> AppResult<DevToolsEndpoint> {
    let deadline = Instant::now() + Duration::from_millis(timeout_ms.max(1));
    loop {
        if !processes.is_alive(identity).await? {
            return Err(AppError::new(
                "CHROME_LAUNCH_FAILED",
                "browser process exited before debugging endpoint became ready",
            ));
        }
        if let Ok(content) = std::fs::read_to_string(active_port_file) {
            if let Ok(endpoint) = parse_devtools_active_port(&content) {
                if matches!(mode, PortMode::FixedRange { .. }) && endpoint.port != leased_port {
                    return Err(AppError::new(
                        "PORT_UNAVAILABLE",
                        format!(
                            "browser bound port {} instead of leased port {}",
                            endpoint.port, leased_port
                        ),
                    ));
                }
                return Ok(endpoint);
            }
        }
        if Instant::now() >= deadline {
            return Err(AppError::new(
                "CHROME_START_TIMEOUT",
                "timed out waiting for DevToolsActivePort",
            )
            .retryable(true));
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}
