//! External Agents Update Context Handler
//!
//! external_agents.update_context - 更新某个外部 agent 的上下文
//! 使用 ExternalAgentQueue 基于 SESSION_ID 排队，scheduler 后台执行

use crate::config::get_workspace_root;
use crate::ws::message::*;
use artifacttrace_executor::get_external_agent_queue;
use artifacttrace_core::SessionYaml;
use crate::run_registry::get_run_registry;

use super::{get_session_id, ExternalAgentsUpdateContextParams};

/// external_agents.update_context - 更新某个外部 agent 的上下文
pub async fn handle_update_context(msg: &ClientMessage) -> ServerMessage {
    let params: Result<ExternalAgentsUpdateContextParams, _> = msg.parse_payload();

    match params {
        Ok(request) => {
            tracing::info!("external_agents.update_context: task_id={}, agent_id={}",
                request.task_id, request.agent_id);

            let workspace_root = get_workspace_root();

            // 加载 session.yaml
            let session_path = workspace_root
                .join("tasks")
                .join(&request.task_id)
                .join(".at")
                .join("external_agents")
                .join(format!("{}.yaml", request.agent_id));

            if !session_path.exists() {
                return ServerMessage::error(
                    &msg.msg_type,
                    msg.id.clone(),
                    ErrorCode::InternalError,
                    &format!("Agent session not found: {}", request.agent_id),
                );
            }

            let session = match SessionYaml::from_file(&session_path) {
                Ok(s) => s,
                Err(e) => {
                    return ServerMessage::error(
                        &msg.msg_type,
                        msg.id.clone(),
                        ErrorCode::InternalError,
                        &format!("Failed to load session: {}", e),
                    );
                }
            };

            // 获取 SESSION_ID 作为排队 key
            let session_id = get_session_id(&session, &request.agent_id);

            // 构造 queue_params
            let queue_params = serde_json::json!({
                "history_summary": request.history_summary.clone(),
                "recent_conversation": request.recent_conversation.clone(),
                "context_update": request.context_update.clone(),
            });

            // 直接入队，scheduler worker 后台执行
            let external_queue = get_external_agent_queue();
            let queue_id = external_queue.enqueue_only(
                &session_id,
                &request.agent_id,
                &request.task_id,
                "update_context",
                queue_params,
                None,
                None,
                0,
                None,
            ).await;

            tracing::info!("External agent {} (session {}) update_context request queued, request_id={}",
                request.agent_id, session_id, queue_id);

            // 发送 queued 事件
            let run_registry = get_run_registry();
            let queued_event = serde_json::json!({
                "type": "external_agent_update_context_queued",
                "task_id": request.task_id,
                "agent_id": request.agent_id,
                "queue_id": queue_id,
                "session_id": session_id,
            });
            run_registry.publish_raw_to_task(&request.task_id, queued_event).await;

            return ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                "queue_id": queue_id,
                "status": "queued",
                "session_id": session_id,
                "message": "Update context request enqueued, scheduler will execute when session is idle"
            }));
        }
        Err(e) => {
            tracing::error!("external_agents.update_context: invalid params: {:?}", e);
            ServerMessage::error(
                &msg.msg_type,
                msg.id.clone(),
                ErrorCode::InvalidParams,
                "Invalid parameters. Required: task_id, agent_id",
            )
        }
    }
}