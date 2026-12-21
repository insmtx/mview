//! Chrome 发现、路径探测与启动参数构建。
//!
//! 发现顺序：平台注册表 / 常见安装目录 → PATH；`Settings.chrome_path` 可覆盖。
//! 所有启动参数统一由 `build_launch_args` 构造，受控参数不允许被模板 extraArgs 覆盖。

use std::path::{Path, PathBuf};

use mview_shared::error::{AppError, AppResult};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChromeInfo {
    pub path: PathBuf,
    pub version: Option<String>,
}

/// 按平台常见路径（Windows 注册表 App Paths / 常见目录 / PATH）发现系统 Chrome。
pub fn discover_chrome() -> Option<PathBuf> {
    chrome_candidates()
        .into_iter()
        .find(|p| is_executable_file(p))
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

/// 设置页“探测 Chrome”入口：验证路径（或自动发现）并返回版本信息。
pub fn probe_chrome(path_override: Option<&str>) -> AppResult<ChromeInfo> {
    let path = match path_override.map(str::trim).filter(|p| !p.is_empty()) {
        Some(configured) => {
            let candidate = PathBuf::from(configured);
            if !candidate.is_file() {
                return Err(AppError::new(
                    "CHROME_NOT_FOUND",
                    "configured Chrome executable does not exist",
                ));
            }
            if !is_executable_file(&candidate) {
                return Err(AppError::new(
                    "CHROME_NOT_FOUND",
                    "configured path is not an executable Chrome binary",
                ));
            }
            candidate
        }
        None => discover_chrome().ok_or_else(|| {
            AppError::new(
                "CHROME_NOT_FOUND",
                "Chrome executable not found; configure it in settings",
            )
        })?,
    };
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

fn is_executable_file(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if !path.is_file() {
            return false;
        }
        if let Ok(meta) = std::fs::metadata(path) {
            return meta.permissions().mode() & 0o111 != 0;
        }
        false
    }
    #[cfg(not(unix))]
    {
        path.is_file()
    }
}

/// 通过 `--version` 检测浏览器版本（Windows 上可能返回 None，后续接入文件版本信息）。
pub fn detect_chrome_version(path: &Path) -> Option<String> {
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

fn push_path_env_candidates(paths: &mut Vec<PathBuf>) {
    let names: &[&str] = if cfg!(target_os = "windows") {
        &["chrome.exe"]
    } else if cfg!(target_os = "macos") {
        &["Google Chrome", "chromium"]
    } else {
        &[
            "google-chrome",
            "google-chrome-stable",
            "chromium",
            "chromium-browser",
        ]
    };
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            for name in names {
                paths.push(dir.join(name));
            }
        }
    }
}

#[cfg(target_os = "windows")]
fn chrome_candidates() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    // 1) 注册表 App Paths\chrome.exe
    if let Ok(output) = std::process::Command::new("reg")
        .args([
            "query",
            r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\chrome.exe",
            "/ve",
        ])
        .output()
    {
        if output.status.success() {
            let text = String::from_utf8_lossy(&output.stdout);
            for line in text.lines() {
                if let Some(idx) = line.find("REG_SZ") {
                    let value = line[idx + "REG_SZ".len()..].trim();
                    if !value.is_empty() {
                        paths.push(PathBuf::from(value.trim_matches('"')));
                    }
                }
            }
        }
    }
    // 2) 常见安装目录
    for key in ["PROGRAMFILES", "PROGRAMFILES(X86)", "LOCALAPPDATA"] {
        if let Ok(base) = std::env::var(key) {
            paths.push(PathBuf::from(base).join(r"Google\Chrome\Application\chrome.exe"));
        }
    }
    // 3) PATH
    push_path_env_candidates(&mut paths);
    paths
}

#[cfg(target_os = "macos")]
fn chrome_candidates() -> Vec<PathBuf> {
    let mut paths = vec![PathBuf::from(
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    )];
    if let Ok(home) = std::env::var("HOME") {
        paths.push(
            PathBuf::from(home).join("Applications/Google Chrome.app/Contents/MacOS/Google Chrome"),
        );
    }
    push_path_env_candidates(&mut paths);
    paths
}

#[cfg(all(unix, not(target_os = "macos")))]
fn chrome_candidates() -> Vec<PathBuf> {
    let mut paths = vec![
        PathBuf::from("/usr/bin/google-chrome"),
        PathBuf::from("/usr/bin/google-chrome-stable"),
        PathBuf::from("/usr/bin/chromium"),
        PathBuf::from("/usr/bin/chromium-browser"),
    ];
    push_path_env_candidates(&mut paths);
    paths
}

/// 统一启动参数构建入口（禁止业务模块自行拼命令行）。
/// 受控参数（调试端口、配置目录、调试地址、代理、扩展）不允许被模板 extraArgs 覆盖。
pub struct LaunchArguments {
    pub user_data_dir: PathBuf,
    pub remote_debugging_port: u16,
    pub window_size: Option<(u32, u32)>,
    pub start_url: Option<String>,
    pub proxy_server: Option<String>,
    pub load_extensions: Vec<PathBuf>,
    pub extra_args: Vec<String>,
}

pub fn build_launch_args(args: &LaunchArguments) -> AppResult<Vec<String>> {
    let mut out = vec![
        format!("--user-data-dir={}", args.user_data_dir.display()),
        format!("--remote-debugging-port={}", args.remote_debugging_port),
        "--remote-debugging-address=127.0.0.1".to_string(),
        // Chrome 使用 --remote-debugging-port=0 时会开启 AutomationControlled，
        // 使 navigator.webdriver 为 true，触发网站的人机验证。
        "--disable-blink-features=AutomationControlled".to_string(),
        "--no-first-run".to_string(),
        "--no-default-browser-check".to_string(),
        "--disable-session-crashed-bubble".to_string(),
    ];

    if let Some((w, h)) = args.window_size {
        if w == 0 || h == 0 {
            return Err(AppError::new(
                "VALIDATION_INVALID",
                "window size must be greater than zero",
            ));
        }
        out.push(format!("--window-size={w},{h}"));
    }
    if let Some(proxy) = &args.proxy_server {
        let proxy = proxy.trim();
        if proxy.is_empty() || proxy.starts_with('-') {
            return Err(AppError::new(
                "VALIDATION_INVALID",
                "invalid proxy server value",
            ));
        }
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
        "--proxy-server",
        "--load-extension",
    ];
    for arg in &args.extra_args {
        if arg.trim().is_empty() || !arg.starts_with("--") {
            return Err(AppError::new(
                "VALIDATION_INVALID",
                format!("extraArgs must be a --flag argument: {arg}"),
            ));
        }
        if arg.contains('\n') || arg.contains('\r') {
            return Err(AppError::new(
                "VALIDATION_INVALID",
                "extraArgs must not contain line breaks",
            ));
        }
        if FORBIDDEN_PREFIXES
            .iter()
            .any(|prefix| arg == *prefix || arg.starts_with(&format!("{prefix}=")))
        {
            return Err(AppError::new(
                "VALIDATION_INVALID",
                format!("argument overrides controlled option: {arg}"),
            ));
        }
        out.push(arg.clone());
    }

    if let Some(start_url) = &args.start_url {
        let url = start_url.trim();
        if !url.is_empty() {
            if url.starts_with('-')
                || !(url.starts_with("http://")
                    || url.starts_with("https://")
                    || url == "about:blank")
            {
                return Err(AppError::new(
                    "VALIDATION_INVALID",
                    format!("unsupported startUrl: {url}"),
                ));
            }
            if url.contains('\n') || url.contains('\r') {
                return Err(AppError::new(
                    "VALIDATION_INVALID",
                    "startUrl must not contain line breaks",
                ));
            }
            out.push(url.to_string());
        }
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_args() -> LaunchArguments {
        LaunchArguments {
            user_data_dir: PathBuf::from("/tmp/mview/profiles/p1"),
            remote_debugging_port: 0,
            window_size: Some((1280, 800)),
            start_url: Some("https://example.com".into()),
            proxy_server: None,
            load_extensions: Vec::new(),
            extra_args: vec!["--lang=zh-CN".into()],
        }
    }

    #[test]
    fn builds_required_and_optional_arguments() {
        let args = build_launch_args(&base_args()).unwrap();
        assert!(args.contains(&"--user-data-dir=/tmp/mview/profiles/p1".to_string()));
        assert!(args.contains(&"--remote-debugging-port=0".to_string()));
        assert!(args.contains(&"--remote-debugging-address=127.0.0.1".to_string()));
        assert!(args.contains(&"--disable-blink-features=AutomationControlled".to_string()));
        assert!(args.contains(&"--no-first-run".to_string()));
        assert!(args.contains(&"--window-size=1280,800".to_string()));
        assert!(args.contains(&"--lang=zh-CN".to_string()));
        assert_eq!(args.last().map(String::as_str), Some("https://example.com"));
    }

    #[test]
    fn rejects_controlled_option_override() {
        let mut input = base_args();
        input.extra_args = vec!["--remote-debugging-port=9222".into()];
        assert_eq!(
            build_launch_args(&input).unwrap_err().code,
            "VALIDATION_INVALID"
        );

        let mut input = base_args();
        input.extra_args = vec!["--proxy-server=http://evil".into()];
        assert_eq!(
            build_launch_args(&input).unwrap_err().code,
            "VALIDATION_INVALID"
        );

        let mut input = base_args();
        input.extra_args = vec!["not-a-flag".into()];
        assert_eq!(
            build_launch_args(&input).unwrap_err().code,
            "VALIDATION_INVALID"
        );
    }

    #[test]
    fn rejects_unsupported_start_url() {
        let mut input = base_args();
        input.start_url = Some("javascript:alert(1)".into());
        assert_eq!(
            build_launch_args(&input).unwrap_err().code,
            "VALIDATION_INVALID"
        );

        let mut input = base_args();
        input.start_url = Some("--user-data-dir=/evil".into());
        assert_eq!(
            build_launch_args(&input).unwrap_err().code,
            "VALIDATION_INVALID"
        );
    }

    #[test]
    fn probe_rejects_missing_binary() {
        let err = probe_chrome(Some("/definitely/not/chrome")).unwrap_err();
        assert_eq!(err.code, "CHROME_NOT_FOUND");
    }
}
