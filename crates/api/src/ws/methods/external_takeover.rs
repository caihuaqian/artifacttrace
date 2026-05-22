//! External Agents Takeover Handler
//!
//! external_agents.takeover - 接管某个外部 agent 的会话
//! 调用 execute_takeover() 执行 runner.sh takeover
//! 返回 takeover_url 或 takeover_command
//! 使用 ExternalAgentQueue 基于 SESSION_ID 排队

use crate::config::get_workspace_root;
use crate::ws::message::*;
use artifacttrace_executor::get_external_agent_queue;
use artifacttrace_core::SessionYaml;

use super::{get_session_id, ExternalAgentsTakeoverParams};

/// external_agents.takeover - 接管某个外部 agent 的会话
/// 调用 execute_takeover() 执行 runner.sh takeover
/// 返回 takeover_url 或 takeover_command
/// 使用 ExternalAgentQueue 基于 SESSION_ID 排队
pub async fn handle_takeover(msg: &ClientMessage) -> ServerMessage {
    let params: Result<ExternalAgentsTakeoverParams, _> = msg.parse_payload();

    match params {
        Ok(request) => {
            tracing::info!("external_agents.takeover: task_id={}, agent_id={}",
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

            // 直接入队，scheduler worker 后台执行
            let external_queue = get_external_agent_queue();
            let queue_params = serde_json::json!({});
            let queue_id = external_queue.enqueue_only(
                &session_id,
                &request.agent_id,
                &request.task_id,
                "takeover",
                queue_params,
                None,
                None,
                0,
                None,
            ).await;

            tracing::info!("External agent {} (session {}) takeover request queued, request_id={}",
                request.agent_id, session_id, queue_id);

            return ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                "queue_id": queue_id,
                "status": "queued",
                "session_id": session_id,
                "message": "Takeover request enqueued, scheduler will execute when session is idle"
            }));
        }
        Err(e) => {
            tracing::error!("external_agents.takeover: invalid params: {:?}", e);
            ServerMessage::error(
                &msg.msg_type,
                msg.id.clone(),
                ErrorCode::InvalidParams,
                "Invalid parameters. Required: task_id, agent_id",
            )
        }
    }
}