//! Chrome 浏览器运行时实现：启动/关闭/状态机/应用重启对账/崩溃心跳监控。
//!
//! 所有启停必须经此管理；禁止业务层直接拼命令行或操作进程。

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use mview_application::ports::{
    BrowserRuntime, LaunchRequest, LaunchSpec, OperationLogRepository, ProcessIdentity,
    ProcessSupervisor, ProfileRepository, RuntimeRepository, RuntimeSnapshot, SessionRepository,
    TemplateRepository,
};
use mview_application::services::audit::record_operation;
use mview_application::services::settings_service::SettingsService;
use mview_application::EventBus;
use mview_domain::browser::{transition, BrowserEvent, BrowserState};
use mview_domain::events::DomainEvent;
use mview_domain::port::{parse_devtools_active_port, DevToolsEndpoint, PortLease, PortMode};
use mview_domain::runtime::RuntimeInstance;
use mview_domain::settings::AppSettings;
use mview_domain::template::LaunchConfig;
use mview_shared::error::{AppError, AppResult};
use mview_shared::now_unix_secs;
use uuid::Uuid;

use crate::chrome::{build_launch_args, detect_chrome_version, discover_chrome, LaunchArguments};
use crate::filesystem::AppPaths;
use crate::port::PortAllocator;

/// 后台心跳检查间隔（毫秒）：约 3 秒检查一次进程存活。
pub const HEARTBEAT_INTERVAL_MS: u64 = 3_000;

pub struct ChromeRuntime {
    sessions: Arc<dyn SessionRepository>,
    templates: Arc<dyn TemplateRepository>,
    profiles: Arc<dyn ProfileRepository>,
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
        templates: Arc<dyn TemplateRepository>,
        profiles: Arc<dyn ProfileRepository>,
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
            templates,
            profiles,
            settings,
            instances,
            logs,
            events,
            paths,
            processes,
            ports,
        }
    }

    /// 启动后台心跳监控任务（每 3 秒检查活跃进程，发现崩溃立即收敛状态并发布事件）。
    pub fn spawn_monitor(self: &Arc<Self>) -> tokio::task::JoinHandle<()> {
        let runtime = Arc::clone(self);
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(Duration::from_millis(HEARTBEAT_INTERVAL_MS));
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                ticker.tick().await;
                if let Err(err) = runtime.heartbeat_tick().await {
                    tracing::warn!(code = %err.code, "runtime heartbeat check failed");
                }
            }
        })
    }

    async fn heartbeat_tick(&self) -> AppResult<()> {
        let active = self.instances.list_active().await?;
        for mut instance in active {
            if !matches!(
                instance.state,
                BrowserState::Starting | BrowserState::Running | BrowserState::Recovering
            ) {
                continue;
            }
            let crashed = self.refresh_active(&mut instance).await?;
            if !crashed && instance.state == BrowserState::Running {
                instance.last_heartbeat_at = Some(now_unix_secs());
                let _ = self.instances.save(&instance).await;
            }
        }
        Ok(())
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

    fn snapshot_of(instance: &RuntimeInstance) -> RuntimeSnapshot {
        RuntimeSnapshot {
            session_id: instance.session_id.clone(),
            state: instance.state,
            error: instance.error_code.clone(),
            pid: instance.pid,
            chrome_version: instance.chrome_version.clone(),
            exe_path: instance.exe_path.clone(),
        }
    }

    /// 检查活跃实例进程是否存活；若已退出则收敛为 Crashed 并发布事件。
    /// 返回 true 表示本次检查刚识别到崩溃。
    async fn refresh_active(&self, instance: &mut RuntimeInstance) -> AppResult<bool> {
        if !matches!(
            instance.state,
            BrowserState::Starting | BrowserState::Running | BrowserState::Recovering
        ) {
            return Ok(false);
        }
        let alive = match Self::identity_of(instance) {
            Some(identity) => self.processes.is_alive(&identity).await.unwrap_or(false),
            None => false,
        };
        if alive {
            return Ok(false);
        }
        let from = instance.state;
        instance.state = BrowserState::Crashed;
        instance.error_code = Some("RUNTIME_PROCESS_EXITED".to_string());
        instance.stopped_at = Some(now_unix_secs());
        instance.last_heartbeat_at = Some(now_unix_secs());
        let _ = self.instances.save(instance).await;
        self.ports.release_session(&instance.session_id);
        self.emit_state(&instance.session_id, from, BrowserState::Crashed);
        self.events.publish(DomainEvent::SessionCrashed {
            session_id: instance.session_id.clone(),
            reason: "browser process exited unexpectedly".to_string(),
        });
        Ok(true)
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
        if settings.max_running_sessions > 0 {
            let active_count = self.instances.list_active().await?.len() as u32;
            if active_count >= settings.max_running_sessions {
                return Err(AppError::new(
                    "BUSY",
                    format!(
                        "maximum running sessions reached ({})",
                        settings.max_running_sessions
                    ),
                )
                .retryable(true));
            }
        }
        let chrome_path = self.resolve_chrome(&settings)?;
        let chrome_version = detect_chrome_version(&chrome_path);
        let lease = self.ports.acquire(&settings.port_policy, &session_id)?;

        let launch_config = match &session.template_id {
            Some(template_id) => self
                .templates
                .get(template_id)
                .await?
                .map(|template| template.launch_config)
                .unwrap_or_default(),
            None => LaunchConfig::default(),
        };

        let now = now_unix_secs();
        let mut instance = RuntimeInstance {
            id: Uuid::new_v4().to_string(),
            session_id: session_id.clone(),
            profile_id: session.profile_id.clone(),
            pid: None,
            process_started_at: None,
            exe_path: None,
            chrome_version: chrome_version.clone(),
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
            window_size: launch_config.window_size(),
            start_url: {
                let session_url = session.start_url.trim();
                if session_url.is_empty() {
                    launch_config.start_url.clone()
                } else {
                    Some(session_url.to_string())
                }
            },
            proxy_server: None,
            load_extensions: Vec::new(),
            extra_args: launch_config.extra_args.clone(),
        }) {
            Ok(args) => args,
            Err(err) => {
                self.mark_failed_start(&mut instance, &lease, &err, None)
                    .await;
                self.log(&session_id, "runtime.start", "failed", &err.code)
                    .await;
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
                self.mark_failed_start(&mut instance, &lease, &err, None)
                    .await;
                self.log(&session_id, "runtime.start", "failed", &err.code)
                    .await;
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
                self.log(&session_id, "runtime.start", "failed", &err.code)
                    .await;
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

        // Chrome 版本/路径写入运行态与 Profile 元数据。
        if let Some(mut profile) = self.profiles.get(&session.profile_id).await? {
            profile.chrome_version = chrome_version;
            profile.last_used_at = Some(now_unix_secs());
            let _ = self.profiles.save(&profile).await;
        }

        self.emit_state(&session_id, from, next);
        self.log(
            &session_id,
            "runtime.start",
            "success",
            "browser process ready",
        )
        .await;
        Ok(Self::snapshot_of(&instance))
    }

    async fn stop(&self, session_id: &str) -> AppResult<RuntimeSnapshot> {
        let Some(mut instance) = self.instances.find_active_for_session(session_id).await? else {
            return Ok(RuntimeSnapshot {
                session_id: session_id.to_string(),
                state: BrowserState::Stopped,
                error: None,
                pid: None,
                chrome_version: None,
                exe_path: None,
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
                self.log(session_id, "runtime.stop", "failed", &err.code)
                    .await;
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
        Ok(Self::snapshot_of(&instance))
    }

    async fn status(&self, session_id: &str) -> AppResult<Option<RuntimeSnapshot>> {
        let mut instance = match self.instances.find_active_for_session(session_id).await? {
            Some(instance) => instance,
            None => match self.instances.latest_for_session(session_id).await? {
                Some(instance) => instance,
                None => return Ok(None),
            },
        };
        self.refresh_active(&mut instance).await?;
        Ok(Some(Self::snapshot_of(&instance)))
    }

    async fn list_statuses(&self) -> AppResult<Vec<RuntimeSnapshot>> {
        let latest = self.instances.list_latest().await?;
        let mut statuses = Vec::with_capacity(latest.len());
        for mut instance in latest {
            self.refresh_active(&mut instance).await?;
            statuses.push(Self::snapshot_of(&instance));
        }
        Ok(statuses)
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
