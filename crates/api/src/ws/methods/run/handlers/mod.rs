//! Run WebSocket handlers module.
//!
//! Dispatches runs.xxx methods to appropriate handlers.

mod delete;
mod estimate;
mod get;
mod list;
mod queue;
mod start;
mod stop;
mod token_stats;
mod utils;

// Re-export handlers
pub use delete::handle_runs_delete;
pub use estimate::handle_runs_estimate;
pub use get::handle_runs_get;
pub use list::handle_runs_list;
pub use queue::{handle_runs_cancel_queued, handle_runs_clear_queue, handle_runs_get_queue};
pub use start::handle_runs_start;
pub use stop::handle_runs_stop;
pub use token_stats::handle_runs_token_stats;

use std::path::PathBuf;
use std::sync::Arc;

use crate::ws::message::*;

use artifacttrace_file_memory::FileMemoryService;

use super::scheduler::{start_external_agent_scheduler, start_scheduler};

/// 初始化调度器（在服务器启动时调用一次）
pub fn init_scheduler(workspace_root: PathBuf, file_memory: Option<Arc<FileMemoryService>>) {
    // 启动内置智能体调度器
    start_scheduler(workspace_root.clone(), file_memory);
    // 启动外置智能体调度器
    start_external_agent_scheduler(workspace_root);
}

/// 处理 runs.xxx 方法（无订阅）
pub async fn handle_runs(msg: &ClientMessage) -> ServerMessage {
    match msg.msg_type.as_str() {
        MSG_RUNS_GET => handle_runs_get(msg),
        MSG_RUNS_START => handle_runs_start(msg, None).await,
        MSG_RUNS_STOP => handle_runs_stop(msg).await,
        MSG_RUNS_DELETE => handle_runs_delete(msg).await,
        MSG_RUNS_LIST => handle_runs_list(msg),
        MSG_RUNS_TOKEN_STATS => handle_runs_token_stats(msg),
        MSG_RUNS_ESTIMATE => handle_runs_estimate(msg).await,
        MSG_RUNS_GET_QUEUE => handle_runs_get_queue(msg).await,
        MSG_RUNS_CANCEL_QUEUED => handle_runs_cancel_queued(msg).await,
        MSG_RUNS_CLEAR_QUEUE => handle_runs_clear_queue(msg).await,
        _ => ServerMessage::error_str(
            &msg.msg_type,
            msg.id.clone(),
            ErrorCode::MethodNotFound.as_str(),
            "Unknown run method",
        ),
    }
}

/// 处理 runs.xxx 方法（带订阅支持）
pub async fn handle_runs_with_sub(
    msg: &ClientMessage,
    event_tx: &tokio::sync::mpsc::Sender<crate::run_registry::TaskMessage>,
    _subscription_tracker: &crate::ws::handler::SubscriptionTracker,
) -> ServerMessage {
    match msg.msg_type.as_str() {
        MSG_RUNS_GET => handle_runs_get(msg),
        MSG_RUNS_START => handle_runs_start(msg, Some(event_tx)).await,
        MSG_RUNS_STOP => handle_runs_stop(msg).await,
        MSG_RUNS_DELETE => handle_runs_delete(msg).await,
        MSG_RUNS_LIST => handle_runs_list(msg),
        MSG_RUNS_TOKEN_STATS => handle_runs_token_stats(msg),
        MSG_RUNS_ESTIMATE => handle_runs_estimate(msg).await,
        MSG_RUNS_GET_QUEUE => handle_runs_get_queue(msg).await,
        MSG_RUNS_CANCEL_QUEUED => handle_runs_cancel_queued(msg).await,
        MSG_RUNS_CLEAR_QUEUE => handle_runs_clear_queue(msg).await,
        _ => ServerMessage::error_str(
            &msg.msg_type,
            msg.id.clone(),
            ErrorCode::MethodNotFound.as_str(),
            "Unknown run method",
        ),
    }
}
