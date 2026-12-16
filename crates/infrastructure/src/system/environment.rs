//! 系统环境检测：OS/架构、Chrome 路径与版本占位、存储目录与版本信息。

use serde::{Deserialize, Serialize};

use crate::filesystem::AppPaths;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentInfo {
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

pub fn detect_environment(paths: &AppPaths, chrome_path_override: Option<&str>) -> EnvironmentInfo {
    let chrome_info = match chrome_path_override {
        Some(path) if !path.trim().is_empty() => {
            let candidate = std::path::PathBuf::from(path);
            if candidate.is_file() {
                Some(crate::chrome::ChromeInfo {
                    version: crate::chrome::detect_chrome_version(&candidate),
                    path: candidate,
                })
            } else {
                None
            }
        }
        _ => crate::chrome::discover_chrome_info().ok(),
    };

    let (chrome_path, chrome_version) = match chrome_info {
        Some(info) => (Some(info.path.display().to_string()), info.version),
        None => (None, None),
    };

    EnvironmentInfo {
        os: format!("{} {}", std::env::consts::OS, std::env::consts::FAMILY),
        arch: std::env::consts::ARCH.to_string(),
        app_version: mview_shared::APP_VERSION.to_string(),
        protocol_version: mview_shared::PROTOCOL_VERSION.get(),
        db_schema_version: mview_shared::DB_SCHEMA_VERSION,
        storage_root: paths.root().display().to_string(),
        db_path: paths.db_path().display().to_string(),
        chrome_path,
        chrome_version,
        remote_default_enabled: false,
    }
}
