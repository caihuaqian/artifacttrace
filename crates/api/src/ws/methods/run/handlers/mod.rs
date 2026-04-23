//! Run WebSocket handlers module.
//!
//! Dispatches runs.xxx methods to appropriate handlers.

mod list;
mod get;
mod start;
mod stop;
mod delete;
mod subscribe;
mod history;
mod token_stats;
mod estimate;
mod queue;
mod utils;
mod tool_cancel;

// Re-export handlers
pub use list::handle_runs_list;
pub use get::handle_runs_get;
pub use start::handle_runs_start;
pub use stop::handle_runs_stop;
pub use delete::handle_runs_delete;
pub use subscribe::handle_runs_subscribe;
pub use history::handle_runs_history;
pub use token_stats::handle_runs_token_stats;
pub use estimate::handle_runs_estimate;
pub use queue::{handle_runs_get_queue, handle_runs_cancel_queued, handle_runs_clear_queue};
pub use tool_cancel::handle_tools_cancel_by_tool_call_id;

use std::path::PathBuf;

use crate::ws::message::*;

use super::scheduler::start_scheduler;

/// 初始化调度器（在服务器启动时调用一次）
pub fn init_scheduler(workspace_root: PathBuf) {
    start_scheduler(workspace_root);
}

/// 处理 runs.xxx 方法（无订阅）
pub async fn handle_runs(msg: &ClientMessage) -> ServerMessage {
    match msg.msg_type.as_str() {
        MSG_RUNS_LIST => handle_runs_list(msg),
        MSG_RUNS_GET => handle_runs_get(msg),
        MSG_RUNS_START => handle_runs_start(msg, None).await,
        MSG_RUNS_STOP => handle_runs_stop(msg).await,
        MSG_RUNS_DELETE => handle_runs_delete(msg).await,
        MSG_RUNS_HISTORY => handle_runs_history(msg),
        MSG_RUNS_TOKEN_STATS => handle_runs_token_stats(msg),
        MSG_RUNS_ESTIMATE => handle_runs_estimate(msg).await,
        MSG_RUNS_GET_QUEUE => handle_runs_get_queue(msg).await,
        MSG_RUNS_CANCEL_QUEUED => handle_runs_cancel_queued(msg).await,
        MSG_RUNS_CLEAR_QUEUE => handle_runs_clear_queue(msg).await,
        _ => ServerMessage::error_str(&msg.msg_type, msg.id.clone(), ErrorCode::MethodNotFound.as_str(), "Unknown run method"),
    }
}

/// 处理 runs.xxx 方法（带订阅支持）
pub async fn handle_runs_with_sub(
    msg: &ClientMessage,
    event_tx: &tokio::sync::mpsc::Sender<crate::run_registry::TaskMessage>,
    subscription_tracker: &crate::ws::handler::SubscriptionTracker,
) -> ServerMessage {
    match msg.msg_type.as_str() {
        MSG_RUNS_LIST => handle_runs_list(msg),
        MSG_RUNS_GET => handle_runs_get(msg),
        MSG_RUNS_START => handle_runs_start(msg, Some(event_tx)).await,
        MSG_RUNS_STOP => handle_runs_stop(msg).await,
        MSG_RUNS_DELETE => handle_runs_delete(msg).await,
        MSG_RUNS_HISTORY => handle_runs_history(msg),
        MSG_RUNS_TOKEN_STATS => handle_runs_token_stats(msg),
        MSG_RUNS_ESTIMATE => handle_runs_estimate(msg).await,
        MSG_RUNS_SUBSCRIBE => handle_runs_subscribe(msg, event_tx, subscription_tracker).await,
        MSG_RUNS_UNSUBSCRIBE => {
            ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                "unsubscribed": true
            }))
        }
        MSG_RUNS_GET_QUEUE => handle_runs_get_queue(msg).await,
        MSG_RUNS_CANCEL_QUEUED => handle_runs_cancel_queued(msg).await,
        MSG_RUNS_CLEAR_QUEUE => handle_runs_clear_queue(msg).await,
        _ => ServerMessage::error_str(&msg.msg_type, msg.id.clone(), ErrorCode::MethodNotFound.as_str(), "Unknown run method"),
    }
}