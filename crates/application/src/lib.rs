//! 应用层：用例编排、Ports 抽象、事件总线与任务调度。
//!
//! 只依赖 Domain 与抽象接口；不直接操作操作系统进程、SQLite 或 Chrome。

pub mod commands;
pub mod error;
pub mod events;
pub mod ports;
pub mod scheduler;
pub mod services;

pub use error::{to_app_error, AppResult};
pub use events::EventBus;
pub use scheduler::{
    BatchOperation, BatchTaskItem, BatchTaskSummary, SchedulerConfig, TaskItemStatus, TaskOutcome,
    TaskScheduler,
};
