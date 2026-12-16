//! 本地 Tauri Commands 的请求/响应 DTO（Rust 为校验权威，前端 Zod 仅做前置校验）。

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub app_version: String,
    pub protocol_version: u32,
    pub db_schema_version: u32,
    pub snapshot_format_version: u32,
}

// ---------------------------------------------------------------------------
// Settings / Environment / Diagnostics
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum PortPolicyDto {
    #[default]
    Dynamic,
    FixedRange {
        start: u16,
        end: u16,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CdpTimeoutsDto {
    pub command_ms: u64,
    pub connect_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsDto {
    #[serde(default)]
    pub chrome_path: Option<String>,
    #[serde(default)]
    pub port_policy: PortPolicyDto,
    #[serde(default)]
    pub storage_root: Option<String>,
    #[serde(default = "default_max_batch_concurrency")]
    pub max_batch_concurrency: u32,
    #[serde(default)]
    pub max_running_sessions: u32,
    #[serde(default = "default_start_timeout_ms")]
    pub start_timeout_ms: u64,
    #[serde(default = "default_graceful_shutdown_ms")]
    pub graceful_shutdown_ms: u64,
    #[serde(default)]
    pub cdp_timeouts: CdpTimeoutsDto,
    #[serde(default = "default_log_level")]
    pub log_level: String,
    #[serde(default)]
    pub remote_enabled: bool,
    #[serde(default = "default_snapshot_ttl_secs")]
    pub snapshot_ttl_secs: i64,
}

fn default_max_batch_concurrency() -> u32 {
    3
}

fn default_start_timeout_ms() -> u64 {
    30_000
}

fn default_graceful_shutdown_ms() -> u64 {
    10_000
}

fn default_log_level() -> String {
    "info".to_string()
}

fn default_snapshot_ttl_secs() -> i64 {
    600
}

impl Default for CdpTimeoutsDto {
    fn default() -> Self {
        Self {
            command_ms: 15_000,
            connect_ms: 10_000,
        }
    }
}

impl Default for SettingsDto {
    fn default() -> Self {
        Self {
            chrome_path: None,
            port_policy: PortPolicyDto::Dynamic,
            storage_root: None,
            max_batch_concurrency: default_max_batch_concurrency(),
            max_running_sessions: 0,
            start_timeout_ms: default_start_timeout_ms(),
            graceful_shutdown_ms: default_graceful_shutdown_ms(),
            cdp_timeouts: CdpTimeoutsDto::default(),
            log_level: default_log_level(),
            remote_enabled: false,
            snapshot_ttl_secs: default_snapshot_ttl_secs(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentDto {
    pub os: String,
    pub arch: String,
    pub app_version: String,
    pub protocol_version: u32,
    pub db_schema_version: u32,
    pub storage_root: String,
    pub db_path: String,
    pub chrome_path: Option<String>,
    pub chrome_version: Option<String>,
    pub remote_default_enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticsExportDto {
    pub path: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChromeProbeInput {
    /// 为空时自动探测系统 Chrome。
    #[serde(default)]
    pub path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChromeProbeDto {
    pub path: String,
    pub version: Option<String>,
}

/// Profile 数据库元数据与文件系统目录一致性检查报告。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileConsistencyIssueDto {
    /// missing_directory / orphan_directory / size_mismatch
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_id: Option<String>,
    pub directory: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileConsistencyReportDto {
    pub profile_count: u32,
    pub directory_count: u32,
    pub issues: Vec<ProfileConsistencyIssueDto>,
}

// ---------------------------------------------------------------------------
// Sessions / Groups
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateSessionInput {
    pub name: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub start_url: String,
    #[serde(default)]
    pub group_id: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub template_id: Option<String>,
    #[serde(default)]
    pub proxy_id: Option<String>,
    #[serde(default)]
    pub extension_ids: Vec<String>,
    #[serde(default)]
    pub ua_override: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateSessionInput {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub start_url: Option<String>,
    #[serde(default)]
    pub group_id: Option<Option<String>>,
    #[serde(default)]
    pub tags: Option<Vec<String>>,
    #[serde(default)]
    pub proxy_id: Option<Option<String>>,
    #[serde(default)]
    pub extension_ids: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteSessionInput {
    pub id: String,
    /// 是否同时清理 Profile 目录（需 UI 二次确认）。
    #[serde(default)]
    pub delete_profile: bool,
    /// 二次确认标记；缺失时领域层拒绝删除。
    #[serde(default)]
    pub confirmed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionIdInput {
    pub id: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionQueryInput {
    #[serde(default)]
    pub keyword: Option<String>,
    #[serde(default)]
    pub group_id: Option<String>,
    #[serde(default)]
    pub tag: Option<String>,
    #[serde(default)]
    pub state: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloneSessionInput {
    pub id: String,
    #[serde(default)]
    pub new_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionDto {
    pub id: String,
    pub name: String,
    pub note: String,
    pub start_url: String,
    pub group_id: Option<String>,
    pub tags: Vec<String>,
    pub profile_id: String,
    pub proxy_id: Option<String>,
    pub template_id: Option<String>,
    pub extension_ids: Vec<String>,
    pub ua_override: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionGroupDto {
    pub id: String,
    pub name: String,
    pub sort_order: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeSnapshotDto {
    pub session_id: String,
    /// 状态机取值：stopped/starting/running/stopping/crashed/recovering/error。
    pub state: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chrome_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exe_path: Option<String>,
}

// ---------------------------------------------------------------------------
// Session Import / Export (configuration only, no Cookie/browser data)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportSessionDto {
    pub json: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportSessionInput {
    pub json: String,
}

// ---------------------------------------------------------------------------
// Batch Operations / Task Summary
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchSessionsInput {
    pub session_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskIdInput {
    pub task_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskDetailDto {
    pub task_id: String,
    pub operation: String,
    /// pending / running / completed / cancelled
    pub status: String,
    pub summary: crate::events::TaskSummary,
}

// ---------------------------------------------------------------------------
// Resource Usage
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResourceUsageDto {
    pub session_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpu_percent: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handle_count: Option<u32>,
    pub process_count: u32,
    pub sampled_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateGroupInput {
    pub name: String,
    #[serde(default)]
    pub sort_order: i32,
}

// ---------------------------------------------------------------------------
// Templates
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchConfigDto {
    #[serde(default)]
    pub window_width: Option<u32>,
    #[serde(default)]
    pub window_height: Option<u32>,
    #[serde(default)]
    pub start_url: Option<String>,
    #[serde(default)]
    pub extra_args: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionTemplateDto {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub proxy_id: Option<String>,
    #[serde(default)]
    pub extension_ids: Vec<String>,
    #[serde(default)]
    pub launch_config: LaunchConfigDto,
    #[serde(default)]
    pub tags: Vec<String>,
    pub schema_version: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveTemplateInput {
    #[serde(default)]
    pub id: Option<String>,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub proxy_id: Option<String>,
    #[serde(default)]
    pub extension_ids: Vec<String>,
    #[serde(default)]
    pub launch_config: LaunchConfigDto,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportTemplateDto {
    pub json: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportTemplateInput {
    pub json: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstantiateTemplateInput {
    pub template_id: String,
    pub name: String,
}

// ---------------------------------------------------------------------------
// Operation Logs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OperationLogDto {
    pub id: String,
    pub session_id: Option<String>,
    pub actor: String,
    pub operation: String,
    pub status: String,
    pub message: String,
    pub trace_id: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListOperationLogsInput {
    #[serde(default)]
    pub session_id: Option<String>,
    #[serde(default = "default_log_limit")]
    pub limit: u32,
}

fn default_log_limit() -> u32 {
    200
}
