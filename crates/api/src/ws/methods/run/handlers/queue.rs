//! Queue management handlers.

use crate::run_registry::get_run_registry;
use crate::ws::message::*;
use artifacttrace_executor::get_external_agent_queue;

/// runs.get_queue - 获取队列状态
pub async fn handle_runs_get_queue(msg: &ClientMessage) -> ServerMessage {
    let params: Result<RunsGetQueueParams, _> = msg.parse_payload();

    match params {
        Ok(p) => {
            let registry = get_run_registry();
            let queued_items = registry.get_queue(&p.task_id, p.agent_id.as_deref()).await;

            let items: Vec<serde_json::Value> = queued_items.iter().map(|r| serde_json::json!({
                "queue_id": r.queue_id,
                "enqueued_at": r.enqueued_at,
                "prompt_summary": r.request.inputs.as_ref()
                    .and_then(|v: &serde_json::Value| v.get("prompt"))
                    .and_then(|p: &serde_json::Value| p.as_str())
                    .unwrap_or("")
            })).collect();

            ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                "task_id": p.task_id,
                "agent_id": p.agent_id,
                "items": items,
                "count": items.len()
            }))
        }
        Err(_) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid parameters"),
    }
}

/// runs.cancel_queued - 取消队列中的请求（支持内置和外部智能体）
pub async fn handle_runs_cancel_queued(msg: &ClientMessage) -> ServerMessage {
    let params: Result<RunsCancelQueuedParams, _> = msg.parse_payload();

    match params {
        Ok(p) => {
            // 先尝试内置智能体队列
            let registry = get_run_registry();
            let removed = registry.cancel_queued(&p.queue_id).await;

            if removed {
                return ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                    "cancelled": true,
                    "queue_id": p.queue_id,
                    "queue_type": "internal"
                }));
            }

            // 如果内置队列没找到，尝试外部智能体队列
            let external_queue = get_external_agent_queue();
            let external_removed = external_queue.cancel_queued_request(&p.queue_id).await;

            if external_removed {
                return ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                    "cancelled": true,
                    "queue_id": p.queue_id,
                    "queue_type": "external"
                }));
            }

            // 都没找到
            ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError, "Queue item not found or already started")
        }
        Err(_) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid parameters"),
    }
}

/// runs.clear_queue - 清空队列
pub async fn handle_runs_clear_queue(msg: &ClientMessage) -> ServerMessage {
    let params: Result<RunsClearQueueParams, _> = msg.parse_payload();

    match params {
        Ok(p) => {
            let registry = get_run_registry();
            let count = registry.clear_queue(&p.task_id, p.agent_id.as_deref()).await;

            ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                "cleared": count
            }))
        }
        Err(_) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid parameters"),
    }
}