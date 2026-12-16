//! 进程监管适配器：启动、身份四元组校验、优雅退出与进程树强制清理。
//!
//! 安全约束：绝不按映像名终止进程；终止前必须校验
//! `pid + started_at + exe_path + profile_dir` 完整身份，防止 PID 复用误杀。

use std::collections::HashMap;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;

use async_trait::async_trait;
use mview_application::ports::{
    LaunchSpec, LaunchedProcess, ProcessIdentity, ProcessSupervisor,
};
use mview_shared::error::{AppError, AppResult};
use mview_shared::now_unix_secs;

/// 允许的启动时间偏差（秒）：`ps etime` 只有秒级精度且会截断/进位。
pub const START_TIME_TOLERANCE_SECS: i64 = 5;

pub struct SystemProcessSupervisor {
    children: Mutex<HashMap<u32, Child>>,
}

impl Default for SystemProcessSupervisor {
    fn default() -> Self {
        Self::new()
    }
}

impl SystemProcessSupervisor {
    pub fn new() -> Self {
        Self {
            children: Mutex::new(HashMap::new()),
        }
    }

    /// 回收已退出子进程，避免僵尸进程并同步清理本地句柄。
    fn reap_exited(&self, pid: u32) -> bool {
        let Ok(mut children) = self.children.lock() else {
            return false;
        };
        if let Some(child) = children.get_mut(&pid) {
            match child.try_wait() {
                Ok(Some(_)) | Err(_) => {
                    children.remove(&pid);
                    return true;
                }
                Ok(None) => {}
            }
        }
        false
    }

    fn take_child(&self, pid: u32) -> Option<Child> {
        self.children.lock().ok()?.remove(&pid)
    }
}

#[async_trait]
impl ProcessSupervisor for SystemProcessSupervisor {
    async fn launch(&self, spec: LaunchSpec) -> AppResult<LaunchedProcess> {
        if spec.program.trim().is_empty() {
            return Err(AppError::new(
                "CHROME_LAUNCH_FAILED",
                "launch program must not be empty",
            ));
        }
        let mut command = Command::new(&spec.program);
        command
            .args(&spec.args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if let Some(dir) = &spec.working_dir {
            command.current_dir(dir);
        }

        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            // 独立进程组：显式关闭时可终止整棵进程树；管理器退出不会连带杀死它。
            command.process_group(0);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // CREATE_NEW_PROCESS_GROUP，便于后续按 PID 树清理。
            const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
            command.creation_flags(CREATE_NEW_PROCESS_GROUP);
        }

        let child = command.spawn().map_err(|e| {
            AppError::new(
                "CHROME_LAUNCH_FAILED",
                format!("failed to launch process: {e}"),
            )
        })?;
        let pid = child.id();
        let started_at = now_unix_secs();
        if let Ok(mut children) = self.children.lock() {
            children.insert(pid, child);
        }
        Ok(LaunchedProcess { pid, started_at })
    }

    async fn is_alive(&self, identity: &ProcessIdentity) -> AppResult<bool> {
        if self.reap_exited(identity.pid) {
            return Ok(false);
        }
        Ok(inspect_identity(identity.pid)
            .map(|current| identity_matches(identity, &current))
            .unwrap_or(false))
    }

    async fn terminate_tree(
        &self,
        identity: &ProcessIdentity,
        graceful_timeout_ms: u64,
    ) -> AppResult<()> {
        // 关键安全门：身份不匹配或进程已不存在时绝不发送信号。
        if !self.is_alive(identity).await? {
            if let Some(mut child) = self.take_child(identity.pid) {
                let _ = child.try_wait();
            }
            return Ok(());
        }

        #[cfg(unix)]
        {
            send_group_signal(identity.pid, libc::SIGTERM);
        }
        #[cfg(windows)]
        {
            let _ = run_taskkill(identity.pid, false);
        }

        let polls = (graceful_timeout_ms / 50).max(1);
        for _ in 0..polls {
            if !raw_process_exists(identity.pid) {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }

        if raw_process_exists(identity.pid) {
            // 强制清理前再次核对身份，防止原进程退出后 PID 被复用。
            if self.is_alive(identity).await? {
                #[cfg(unix)]
                {
                    send_group_signal(identity.pid, libc::SIGKILL);
                }
                #[cfg(windows)]
                {
                    let _ = run_taskkill(identity.pid, true);
                }
                for _ in 0..40 {
                    if !raw_process_exists(identity.pid) {
                        break;
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                }
            }
        }

        if raw_process_exists(identity.pid) {
            return Err(AppError::new(
                "CHROME_TERMINATION_FAILED",
                format!("process {} did not exit after termination", identity.pid),
            )
            .retryable(true));
        }

        if let Some(mut child) = self.take_child(identity.pid) {
            let _ = child.wait();
        }
        Ok(())
    }
}

/// 观察到的进程信息（用于身份校验）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessObservation {
    pub pid: u32,
    pub started_at: i64,
    pub exe_path: String,
    pub profile_dir: Option<String>,
    pub command_line: String,
}

/// 身份四元组匹配（纯函数，便于安全单测）。
pub fn identity_matches(observed_identity: &ProcessIdentity, current: &ProcessObservation) -> bool {
    if observed_identity.pid != current.pid {
        return false;
    }
    if (observed_identity.started_at - current.started_at).abs() > START_TIME_TOLERANCE_SECS {
        return false;
    }
    if !exe_matches(&observed_identity.exe_path, &current.exe_path, &current.command_line) {
        return false;
    }
    if observed_identity.profile_dir.is_empty() {
        return current.profile_dir.is_none() || current.profile_dir.as_deref() == Some("");
    }
    current.profile_dir.as_deref() == Some(observed_identity.profile_dir.as_str())
}

fn exe_matches(stored_exe: &str, observed_exe: &str, command_line: &str) -> bool {
    if stored_exe == observed_exe {
        return true;
    }
    if !stored_exe.is_empty() && command_line.starts_with(stored_exe) {
        return true;
    }
    // 符号链接/规范化路径差异：比较 canonicalize 结果（失败时忽略）。
    match (
        std::fs::canonicalize(stored_exe),
        std::fs::canonicalize(observed_exe),
    ) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

pub fn extract_user_data_dir(command_line: &str) -> Option<String> {
    const FLAG: &str = "--user-data-dir=";
    let idx = command_line.find(FLAG)?;
    let rest = &command_line[idx + FLAG.len()..];
    // 路径可能包含空格；参数值直到下一个以 ` --` 开头的独立参数之前。
    // Chrome 的所有受控参数均以 `--` 开头且由 Command::arg 以空格分隔。
    let end = rest.find(" --").unwrap_or(rest.len());
    let value = rest[..end].trim();
    if value.is_empty() {
        None
    } else {
        Some(value.trim_matches('"').to_string())
    }
}

/// 解析 `ps etime` 输出：`[[dd-]hh:]mm:ss`。
pub fn parse_elapsed_secs(raw: &str) -> Option<i64> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    let (days, time_part) = if let Some((d, rest)) = raw.split_once('-') {
        (d.parse::<i64>().ok()?, rest)
    } else {
        (0, raw)
    };
    let parts: Vec<&str> = time_part.split(':').collect();
    let (hours, minutes, seconds) = match parts.as_slice() {
        [m, s] => (0, m.parse::<i64>().ok()?, s.parse::<i64>().ok()?),
        [h, m, s] => (
            h.parse::<i64>().ok()?,
            m.parse::<i64>().ok()?,
            s.parse::<i64>().ok()?,
        ),
        _ => return None,
    };
    if minutes < 0 || minutes >= 60 || seconds < 0 || seconds >= 60 || hours < 0 || days < 0 {
        return None;
    }
    Some(days * 86_400 + hours * 3_600 + minutes * 60 + seconds)
}

#[cfg(unix)]
fn inspect_identity(pid: u32) -> Option<ProcessObservation> {
    let output = Command::new("ps")
        .args(["-ww", "-p", &pid.to_string(), "-o", "etime=", "-o", "args="])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let line = stdout.lines().find(|l| !l.trim().is_empty())?.trim();
    let (elapsed_raw, command_line) = line.split_once(char::is_whitespace)?;
    let elapsed = parse_elapsed_secs(elapsed_raw)?;
    let command_line = command_line.trim();
    if command_line.is_empty() {
        return None;
    }
    let started_at = now_unix_secs() - elapsed;
    // argv0 可包含空格（如 macOS Chrome 路径），因此优先取到参数开始处。
    let exe_path = command_line
        .split(" --")
        .next()
        .unwrap_or(command_line)
        .trim()
        .trim_matches('"')
        .to_string();
    Some(ProcessObservation {
        pid,
        started_at,
        exe_path,
        profile_dir: extract_user_data_dir(command_line),
        command_line: command_line.to_string(),
    })
}

#[cfg(windows)]
fn inspect_identity(pid: u32) -> Option<ProcessObservation> {
    let script = format!(
        "$p = Get-CimInstance Win32_Process -Filter \"ProcessId = {pid}\"; \
         if ($p) {{ \
           $start = [DateTimeOffset]$p.CreationDate; \
           $unix = [int64](($start.ToUniversalTime() - [DateTime]'1970-01-01').TotalSeconds); \
           Write-Output (\"$unix|\" + $p.ExecutablePath + \"|\" + $p.CommandLine) \
         }}"
    );
    let output = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let line = stdout.lines().find(|l| !l.trim().is_empty())?.trim();
    let mut parts = line.splitn(3, '|');
    let started_at = parts.next()?.trim().parse::<i64>().ok()?;
    let exe_path = parts.next()?.trim().to_string();
    let command_line = parts.next().unwrap_or("").trim().to_string();
    if !command_line.is_empty() && started_at > 0 {
        Some(ProcessObservation {
            pid,
            started_at,
            exe_path,
            profile_dir: extract_user_data_dir(&command_line),
            command_line,
        })
    } else {
        None
    }
}

#[cfg(unix)]
fn raw_process_exists(pid: u32) -> bool {
    // 信号 0 只探测存在性，不发送实际信号；EPERM 说明进程存在但属于其他用户。
    let rc = unsafe { libc::kill(pid as libc::pid_t, 0) };
    if rc == 0 {
        return true;
    }
    std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

#[cfg(windows)]
fn raw_process_exists(pid: u32) -> bool {
    let output = Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/NH"])
        .output();
    match output {
        Ok(out) if out.status.success() => {
            let text = String::from_utf8_lossy(&out.stdout);
            text.contains(&pid.to_string())
        }
        _ => false,
    }
}

#[cfg(unix)]
fn send_group_signal(pid: u32, signal: libc::c_int) {
    // 先向独立进程组发送；若该进程并非进程组组长（如旧版本残留），回退到单进程。
    let rc = unsafe { libc::kill(-(pid as libc::pid_t), signal) };
    if rc != 0 {
        let err = std::io::Error::last_os_error().raw_os_error();
        if err == Some(libc::ESRCH) {
            unsafe {
                libc::kill(pid as libc::pid_t, signal);
            }
        }
    }
}

#[cfg(windows)]
fn run_taskkill(pid: u32, force: bool) -> std::io::Result<std::process::ExitStatus> {
    let mut args = vec!["/PID".to_string(), pid.to_string(), "/T".to_string()];
    if force {
        args.push("/F".to_string());
    }
    Command::new("taskkill").args(args).status()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ps_elapsed_formats() {
        assert_eq!(parse_elapsed_secs("00:42"), Some(42));
        assert_eq!(parse_elapsed_secs("01:02:03"), Some(3723));
        assert_eq!(parse_elapsed_secs("2-01:02:03"), Some(2 * 86_400 + 3723));
        assert_eq!(parse_elapsed_secs("03:99"), None);
        assert_eq!(parse_elapsed_secs(""), None);
    }

    #[test]
    fn extracts_profile_dir_including_spaces() {
        assert_eq!(
            extract_user_data_dir(
                "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome --user-data-dir=/tmp/profiles/abc --no-first-run"
            ),
            Some("/tmp/profiles/abc".to_string())
        );
        assert_eq!(
            extract_user_data_dir("chrome --user-data-dir=/tmp/with space/profile"),
            Some("/tmp/with space/profile".to_string())
        );
        assert_eq!(extract_user_data_dir("chrome --no-first-run"), None);
    }

    #[test]
    fn identity_requires_all_quadrants() {
        let stored = ProcessIdentity {
            pid: 4242,
            started_at: 1_700_000_000,
            exe_path: "/opt/chrome/chrome".into(),
            profile_dir: "/data/profiles/p1".into(),
        };
        let matching = ProcessObservation {
            pid: 4242,
            started_at: 1_700_000_001,
            exe_path: "/opt/chrome/chrome".into(),
            profile_dir: Some("/data/profiles/p1".into()),
            command_line: "/opt/chrome/chrome --user-data-dir=/data/profiles/p1".into(),
        };
        assert!(identity_matches(&stored, &matching));

        let mut wrong_pid = matching.clone();
        wrong_pid.pid = 4243;
        assert!(!identity_matches(&stored, &wrong_pid));

        let mut reused_time = matching.clone();
        reused_time.started_at += 60;
        assert!(!identity_matches(&stored, &reused_time));

        let mut wrong_exe = matching.clone();
        wrong_exe.exe_path = "/usr/bin/sleep".into();
        wrong_exe.command_line = "/usr/bin/sleep --user-data-dir=/data/profiles/p1".into();
        assert!(!identity_matches(&stored, &wrong_exe));

        let mut wrong_profile = matching;
        wrong_profile.profile_dir = Some("/data/profiles/other".into());
        assert!(!identity_matches(&stored, &wrong_profile));
    }

    #[test]
    fn nonexistent_pid_is_not_alive() {
        let identity = ProcessIdentity {
            pid: 999_999_999,
            started_at: now_unix_secs(),
            exe_path: "/bin/sh".into(),
            profile_dir: "/tmp/mview-none".into(),
        };
        assert!(!identity_matches(
            &identity,
            &ProcessObservation {
                pid: 999_999_999,
                started_at: now_unix_secs(),
                exe_path: "/bin/sh".into(),
                profile_dir: Some("/other".into()),
                command_line: String::new(),
            }
        ));
        assert!(!raw_process_exists(999_999_999));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn launches_verifies_and_terminates_process_tree() {
        let supervisor = SystemProcessSupervisor::new();
        let profile_dir = format!("/tmp/mview-test-profile-{}", std::process::id());
        let launched = supervisor
            .launch(LaunchSpec {
                program: "/bin/sh".into(),
                args: vec![
                    "-c".into(),
                    "sleep 30 & wait".into(),
                    "sh".into(),
                    format!("--user-data-dir={profile_dir}"),
                ],
                working_dir: None,
            })
            .await
            .unwrap();
        let identity = ProcessIdentity {
            pid: launched.pid,
            started_at: launched.started_at,
            exe_path: "/bin/sh".into(),
            profile_dir,
        };
        // 给 ps 一点时间读取子进程信息
        tokio::time::sleep(std::time::Duration::from_millis(80)).await;
        assert!(supervisor.is_alive(&identity).await.unwrap());

        // 身份不符不得终止
        let mut wrong = identity.clone();
        wrong.profile_dir = "/tmp/other-profile".into();
        assert!(!supervisor.is_alive(&wrong).await.unwrap());
        supervisor.terminate_tree(&wrong, 200).await.unwrap();
        assert!(supervisor.is_alive(&identity).await.unwrap());

        supervisor.terminate_tree(&identity, 500).await.unwrap();
        assert!(!supervisor.is_alive(&identity).await.unwrap());
    }
}
