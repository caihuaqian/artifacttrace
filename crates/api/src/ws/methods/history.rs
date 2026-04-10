//! History WebSocket 消息处理函数

use crate::ws::message::*;
use crate::history::get_history_manager;
use crate::run_registry::get_run_registry;
use tokio::sync::mpsc;
use crate::run_registry::TaskMessage;

/// 处理 history.xxx 方法
pub async fn handle_history(
    msg: &ClientMessage,
    event_tx: &mpsc::Sender<TaskMessage>,
) -> ServerMessage {
    match msg.msg_type.as_str() {
        MSG_HISTORY_COMPACT => handle_history_compact(msg, event_tx).await,
        _ => ServerMessage::error_str(&msg.msg_type, msg.id.clone(), ErrorCode::MethodNotFound.as_str(), "Unknown history method"),
    }
}

/// history.compact - 压缩历史消息
async fn handle_history_compact(
    msg: &ClientMessage,
    _event_tx: &mpsc::Sender<TaskMessage>,
) -> ServerMessage {
    let params: Result<HistoryCompactParams, _> = msg.parse_payload();

    match params {
        Ok(p) => {
            // 如果 keep_recent 为 0，使用 settings 中的默认值
            let keep_recent = if p.keep_recent == 0 {
                artifacttrace_core::settings()
                    .map(|s| s.compact_keep_recent)
                    .unwrap_or(5)
            } else {
                p.keep_recent
            };

            tracing::info!("[history.compact] task_id={}, agent_id={:?}, keep_recent={}",
                p.task_id, p.agent_id, keep_recent);

            let history_manager = get_history_manager();

            match history_manager
                .compact(&p.task_id, p.agent_id.as_deref(), keep_recent)
                .await
            {
                Ok(result) => {
                    tracing::info!("[history.compact] Success: compacted {} runs", result.compacted_runs);

                    // 发送 history.compacted 事件
                    let compacted_event = ServerMessage::event(EVT_HISTORY_COMPACTED, serde_json::json!({
                        "task_id": p.task_id,
                        "summary_id": result.summary_id,
                        "compacted_runs": result.compacted_runs,
                        "saved_tokens": result.saved_tokens,
                    }));
                    if let Ok(_json) = compacted_event.to_json() {
                        // 使用 registry 的 broadcast 发送
                        let registry = get_run_registry();
                        let _ = registry.publish_history_stats(
                            &p.task_id,
                            0, 0, false, 0,  // placeholder values, will be overwritten
                        ).await;
                    }

                    // 重新计算 stats 并发送 task.history_stats_updated 事件
                    let stats = history_manager.get_history_stats(&p.task_id).await;
                    let registry = get_run_registry();
                    registry.publish_history_stats(
                        &p.task_id,
                        stats.history_summary_tokens,
                        stats.history_messages_tokens,
                        stats.has_summary,
                        stats.recent_messages_count,
                    ).await;

                    ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                        "summary_id": result.summary_id,
                        "compacted_runs": result.compacted_runs,
                        "original_tokens": result.original_tokens,
                        "summary_tokens": result.summary_tokens,
                        "saved_tokens": result.saved_tokens,
                    }))
                },
                Err(e) => {
                    tracing::error!("[history.compact] Failed: {}", e);
                    if e.contains("No new runs to compact") {
                        ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                            "summary_id": null,
                            "compacted_runs": 0,
                            "original_tokens": 0,
                            "summary_tokens": 0,
                            "saved_tokens": 0,
                            "message": "历史消息太少，无需压缩。继续对话后再试。"
                        }))
                    } else {
                        ServerMessage::error_str(&msg.msg_type, msg.id.clone(), "COMPACT_ERROR", &e)
                    }
                }
            }
        },
        Err(_) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid parameters"),
    }
}