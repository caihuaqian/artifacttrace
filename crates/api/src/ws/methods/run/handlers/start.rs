//! runs.start handler.

use artifacttrace_core::TraceEvent;
use crate::config::get_workspace_root;
use crate::run_registry::get_run_registry;
use crate::ws::message::*;

use super::super::utils;
use super::utils::validate_request;

/// runs.start - 启动 Run（入队，立即返回）
pub async fn handle_runs_start(
    msg: &ClientMessage,
    _event_tx: Option<&tokio::sync::mpsc::Sender<crate::run_registry::TaskMessage>>,
) -> ServerMessage {
    let params: Result<RunsStartParams, _> = msg.parse_payload();

    match params {
        Ok(request) => {
            let workspace_root = get_workspace_root();

            // 验证参数
            let mode = request.mode.as_deref().unwrap_or("task");
            let (task_id, agent_id) = match validate_request(&workspace_root, &request, mode) {
                Ok(ids) => ids,
                Err(e) => {
                    return ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, &e);
                }
            };

            // 入队
            let registry = get_run_registry();
            let queue_id = registry.enqueue(&task_id, &agent_id, request.clone()).await;

            // 发送 run_queued 事件
            let prompt_summary = utils::extract_prompt_summary(&request.inputs);
            let queued_event = TraceEvent::run_queued(&queue_id, &task_id, &agent_id, &prompt_summary);
            registry.publish(&task_id, &agent_id, queued_event).await;

            // 唤醒调度器
            registry.wakeup_scheduler();

            tracing::info!("Enqueued run.start for ({}, {}), queue_id={}", task_id, agent_id, queue_id);

            ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                "queue_id": queue_id,
                "status": "queued",
                "message": "Request enqueued, will start when agent is available"
            }))
        }
        Err(_) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid parameters"),
    }
}