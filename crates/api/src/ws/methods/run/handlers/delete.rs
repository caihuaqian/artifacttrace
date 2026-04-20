//! runs.delete handler.

use crate::config::get_workspace_root;
use crate::run_registry::get_run_registry;
use crate::ws::message::*;

use super::utils::find_run_anywhere;

/// runs.delete - 删除 Run
pub async fn handle_runs_delete(msg: &ClientMessage) -> ServerMessage {
    let params: Result<RunsDeleteParams, _> = msg.parse_payload();

    match params {
        Ok(p) => {
            let workspace_root = get_workspace_root();

            if let Some((task_id, run_dir, _agent_id)) = find_run_anywhere(&workspace_root, &p.run_id) {
                // 删除 run 目录
                if let Err(e) = std::fs::remove_dir_all(&run_dir) {
                    return ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError, &format!("Failed to delete run: {}", e));
                }

                // 使 HistoryManager 缓存失效
                let history_manager = crate::history::get_history_manager();
                history_manager.invalidate_cache(&task_id).await;

                // 发送 run.deleted 事件
                let registry = get_run_registry();
                registry.publish_run_deleted(&task_id, &p.run_id).await;

                // 重新计算 stats 并发送 task.history_stats_updated 事件
                let stats = history_manager.get_history_stats(&task_id).await;
                registry.publish_history_stats(
                    &task_id,
                    stats.history_summary_tokens,
                    stats.history_messages_tokens,
                    stats.has_summary,
                    stats.recent_messages_count,
                ).await;

                ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                    "deleted": true,
                    "run_id": p.run_id,
                    "task_id": task_id
                }))
            } else {
                ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError, "Run not found")
            }
        }
        Err(_) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid parameters"),
    }
}