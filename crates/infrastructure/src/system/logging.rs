//! `tracing` 结构化 JSONL 日志初始化（滚动日志由 tracing-appender 管理）。

use std::path::Path;

use mview_shared::error::{AppError, AppResult};

/// 初始化 JSONL 日志，写入 `<logs_dir>/mview.jsonl`。
/// 重复调用（例如测试）直接忽略 `try_init` 错误。
pub fn init_jsonl_logging(logs_dir: &Path, level: &str) -> AppResult<()> {
    std::fs::create_dir_all(logs_dir)
        .map_err(|e| AppError::internal(format!("create logs dir: {e}")))?;
    let writer = tracing_appender::rolling::never(logs_dir, "mview.jsonl");
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new(level));

    let result = tracing_subscriber::fmt()
        .json()
        .with_ansi(false)
        .with_env_filter(filter)
        .with_writer(writer)
        .try_init();
    if result.is_err() {
        // 已初始化（测试/重复启动）不是错误。
    }
    Ok(())
}
