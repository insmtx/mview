//! Chrome 发现与启动参数构建（M1 实现完整逻辑，当前提供发现骨架）。

use std::path::PathBuf;

use mview_shared::error::{AppError, AppResult};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChromeInfo {
    pub path: PathBuf,
    pub version: Option<String>,
}

/// 按平台常见路径发现系统 Chrome，并校验可执行文件存在。
pub fn discover_chrome() -> Option<PathBuf> {
    chrome_candidates()
        .into_iter()
        .find(|p| p.is_file())
}

pub fn discover_chrome_info() -> AppResult<ChromeInfo> {
    let path = discover_chrome().ok_or_else(|| {
        AppError::new(
            "CHROME_NOT_FOUND",
            "Chrome executable not found; configure it in settings",
        )
    })?;
    let version = detect_chrome_version(&path);
    Ok(ChromeInfo { path, version })
}

pub fn ensure_chrome() -> AppResult<PathBuf> {
    discover_chrome().ok_or_else(|| {
        AppError::new(
            "CHROME_NOT_FOUND",
            "Chrome executable not found; configure it in settings",
        )
    })
}

/// 通过 `--version` 检测浏览器版本（Windows 上可能返回 None，后续接入文件版本信息）。
pub fn detect_chrome_version(path: &std::path::Path) -> Option<String> {
    let output = std::process::Command::new(path)
        .arg("--version")
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let line = combined.lines().map(str::trim).find(|l| !l.is_empty())?;
    Some(line.to_string())
}

#[cfg(target_os = "windows")]
fn chrome_candidates() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    for key in ["PROGRAMFILES", "PROGRAMFILES(X86)", "LOCALAPPDATA"] {
        if let Ok(base) = std::env::var(key) {
            paths.push(PathBuf::from(base).join(r"Google\Chrome\Application\chrome.exe"));
        }
    }
    paths
}

#[cfg(target_os = "macos")]
fn chrome_candidates() -> Vec<PathBuf> {
    vec![PathBuf::from(
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    )]
}

#[cfg(all(unix, not(target_os = "macos")))]
fn chrome_candidates() -> Vec<PathBuf> {
    vec![
        PathBuf::from("/usr/bin/google-chrome"),
        PathBuf::from("/usr/bin/google-chrome-stable"),
        PathBuf::from("/usr/bin/chromium"),
    ]
}

/// 统一启动参数构建入口（禁止业务模块自行拼命令行）。
/// 受控参数（调试端口、配置目录、调试地址）不允许被模板 extraArgs 覆盖。
pub struct LaunchArguments {
    pub user_data_dir: PathBuf,
    pub remote_debugging_port: u16,
    pub window_size: Option<(u32, u32)>,
    pub proxy_server: Option<String>,
    pub load_extensions: Vec<PathBuf>,
    pub extra_args: Vec<String>,
}

pub fn build_launch_args(args: &LaunchArguments) -> AppResult<Vec<String>> {
    let mut out = vec![
        format!("--user-data-dir={}", args.user_data_dir.display()),
        format!("--remote-debugging-port={}", args.remote_debugging_port),
        "--remote-debugging-address=127.0.0.1".to_string(),
        "--no-first-run".to_string(),
        "--no-default-browser-check".to_string(),
        "--disable-session-crashed-bubble".to_string(),
    ];

    if let Some((w, h)) = args.window_size {
        out.push(format!("--window-size={w},{h}"));
    }
    if let Some(proxy) = &args.proxy_server {
        out.push(format!("--proxy-server={proxy}"));
    }
    if !args.load_extensions.is_empty() {
        let joined = args
            .load_extensions
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join(",");
        out.push(format!("--load-extension={joined}"));
    }

    const FORBIDDEN_PREFIXES: &[&str] = &[
        "--user-data-dir",
        "--remote-debugging-port",
        "--remote-debugging-address",
        "--remote-debugging-pipe",
    ];
    for arg in &args.extra_args {
        if FORBIDDEN_PREFIXES
            .iter()
            .any(|prefix| arg.starts_with(prefix))
        {
            return Err(AppError::new(
                "VALIDATION_INVALID",
                format!("argument overrides controlled option: {arg}"),
            ));
        }
        out.push(arg.clone());
    }

    Ok(out)
}
