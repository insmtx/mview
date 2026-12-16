//! 诊断包导出：仅包含脱敏后的环境信息与配置，不含 Cookie/令牌/密码。

use std::path::PathBuf;

use mview_domain::settings::AppSettings;
use mview_shared::error::{AppError, AppResult};
use mview_shared::now_unix_secs;
use serde::Serialize;

use crate::filesystem::{write_atomic, AppPaths};
use crate::system::environment::EnvironmentInfo;
use crate::system::redaction::redact_json;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticsPackage {
    pub generated_at: i64,
    pub environment: EnvironmentInfo,
    pub settings: serde_json::Value,
}

pub fn export_diagnostics(
    paths: &AppPaths,
    environment: EnvironmentInfo,
    settings: &AppSettings,
) -> AppResult<PathBuf> {
    let settings_value = serde_json::to_value(settings)
        .map_err(|e| AppError::internal(format!("serialize settings: {e}")))?;
    let package = DiagnosticsPackage {
        generated_at: now_unix_secs(),
        environment,
        settings: redact_json(&settings_value),
    };
    let bytes = serde_json::to_vec_pretty(&package)
        .map_err(|e| AppError::internal(format!("serialize diagnostics: {e}")))?;
    std::fs::create_dir_all(paths.exports_dir())
        .map_err(|e| AppError::internal(format!("create exports dir: {e}")))?;
    let path = paths
        .exports_dir()
        .join(format!("diagnostics-{}.json", now_unix_secs()));
    write_atomic(&path, &bytes)?;
    Ok(path)
}
