//! mview 命令行工具：每次调用创建一个全新的隔离浏览器会话并打开指定初始页面。
//!
//! 与桌面端共用同一数据目录与 SQLite 元数据，新会话可在桌面端会话列表中看到。

use std::process::ExitCode;

use mview_application::commands::{CreateSessionCommand, DeleteSessionOptions};
use mview_application::ports::RuntimeSnapshot;
use mview_bootstrap::{build_state, resolve_app_paths, AppContext};
use mview_shared::error::AppResult;
use mview_shared::now_unix_secs;

/// 未指定初始页面时默认打开的 URL。
pub const DEFAULT_START_URL: &str = "https://sxs.dongao.cn/";

const USAGE: &str = "\
mview-cli — 创建并打开一个新的隔离浏览器会话

用法：
  mview-cli [URL]
  mview-cli --url <URL>
  mview-cli --help
  mview-cli --version

参数：
  URL        初始页面地址，省略时默认 https://sxs.dongao.cn/

说明：
  每次执行都会创建一个新会话与独立 Profile，并在后台启动 Chrome 进程后退出。";

#[derive(Debug, Clone, PartialEq, Eq)]
enum Invocation {
    Open { url: String },
    Help,
    Version,
}

fn parse_args<I>(args: I) -> Result<Invocation, String>
where
    I: IntoIterator<Item = String>,
{
    let mut iter = args.into_iter();
    let mut url: Option<String> = None;

    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(Invocation::Help),
            "-V" | "--version" => return Ok(Invocation::Version),
            "--url" => {
                let value = iter
                    .next()
                    .ok_or_else(|| "--url 需要一个 URL 参数".to_string())?;
                set_url(&mut url, value)?;
            }
            other => {
                if let Some(value) = other.strip_prefix("--url=") {
                    set_url(&mut url, value.to_string())?;
                } else if other.starts_with('-') {
                    return Err(format!("未知选项：{other}"));
                } else {
                    set_url(&mut url, other.to_string())?;
                }
            }
        }
    }

    let url = match url {
        Some(url) => url,
        None => DEFAULT_START_URL.to_string(),
    };
    Ok(Invocation::Open { url })
}

fn set_url(slot: &mut Option<String>, raw: String) -> Result<(), String> {
    if slot.is_some() {
        return Err("只能指定一个初始页面 URL".to_string());
    }
    let trimmed = raw.trim().to_string();
    if trimmed.is_empty() {
        return Err("初始页面 URL 不能为空".to_string());
    }
    *slot = Some(trimmed);
    Ok(())
}

struct OpenedSession {
    session_id: String,
    name: String,
    url: String,
    snapshot: RuntimeSnapshot,
}

async fn open_new_session(state: &AppContext, url: &str) -> AppResult<OpenedSession> {
    // 先对账（例如清理上次已退出的 Chrome 实例），避免残留运行态阻塞本次启动。
    state.lifecycle.reconcile().await?;

    let session = state
        .sessions
        .create(CreateSessionCommand {
            name: format!("CLI 会话 {}", now_unix_secs()),
            start_url: url.to_string(),
            ..Default::default()
        })
        .await?;

    match state.lifecycle.start_session(&session.id).await {
        Ok(snapshot) => Ok(OpenedSession {
            session_id: session.id,
            name: session.name,
            url: url.to_string(),
            snapshot,
        }),
        Err(err) => {
            // 启动失败时回滚刚创建的会话与 Profile，保持会话列表干净。
            if let Err(cleanup_err) = state
                .sessions
                .delete(
                    &session.id,
                    DeleteSessionOptions {
                        remove_profile_directory: true,
                        confirmed: true,
                    },
                )
                .await
            {
                eprintln!(
                    "清理启动失败的会话 {} 时出错：[{}] {}",
                    session.id, cleanup_err.code, cleanup_err.message
                );
            }
            Err(err)
        }
    }
}

async fn run(url: &str) -> AppResult<OpenedSession> {
    let state = build_state(resolve_app_paths())?;
    open_new_session(&state, url).await
}

#[tokio::main]
async fn main() -> ExitCode {
    let invocation = match parse_args(std::env::args().skip(1)) {
        Ok(invocation) => invocation,
        Err(message) => {
            eprintln!("参数错误：{message}");
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };

    match invocation {
        Invocation::Help => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Invocation::Version => {
            println!("mview-cli {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Invocation::Open { url } => match run(&url).await {
            Ok(opened) => {
                println!("已打开新的浏览器会话：{}", opened.name);
                println!("session_id: {}", opened.session_id);
                println!("url: {}", opened.url);
                if let Some(pid) = opened.snapshot.pid {
                    println!("pid: {pid}");
                }
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("打开浏览器会话失败：[{}] {}", err.code, err.message);
                ExitCode::FAILURE
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Invocation, String> {
        parse_args(args.iter().map(|arg| arg.to_string()))
    }

    #[test]
    fn defaults_to_dongao_url() {
        assert_eq!(
            parse(&[]).unwrap(),
            Invocation::Open {
                url: DEFAULT_START_URL.to_string()
            }
        );
        assert_eq!(DEFAULT_START_URL, "https://sxs.dongao.cn/");
    }

    #[test]
    fn accepts_positional_and_flagged_url() {
        let expected = Invocation::Open {
            url: "https://example.com/path?q=1".to_string(),
        };
        assert_eq!(parse(&["https://example.com/path?q=1"]).unwrap(), expected);
        assert_eq!(
            parse(&["--url", "https://example.com/path?q=1"]).unwrap(),
            expected
        );
        assert_eq!(
            parse(&["--url=https://example.com/path?q=1"]).unwrap(),
            expected
        );
    }

    #[test]
    fn parses_help_and_version() {
        assert_eq!(parse(&["--help"]).unwrap(), Invocation::Help);
        assert_eq!(parse(&["-h"]).unwrap(), Invocation::Help);
        assert_eq!(parse(&["--version"]).unwrap(), Invocation::Version);
        assert_eq!(parse(&["-V"]).unwrap(), Invocation::Version);
    }

    #[test]
    fn rejects_invalid_arguments() {
        assert!(parse(&["https://a.example", "https://b.example"]).is_err());
        assert!(parse(&["--url"]).is_err());
        assert!(parse(&["--url="]).is_err());
        assert!(parse(&["--unknown"]).is_err());
        assert!(parse(&["   "]).is_err());
    }
}
