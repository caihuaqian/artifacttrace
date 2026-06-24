//! External Agents Delete Handler
//!
//! external_agents.delete - 删除外部 agent 实例

use crate::config::get_workspace_root;
use crate::ws::message::*;
use artifacttrace_executor::get_external_agent_queue;
use artifacttrace_core::SessionYaml;
use crate::run_registry::get_run_registry;

use serde::Deserialize;

/// Request params for delete
#[derive(Debug, Deserialize)]
pub struct ExternalAgentsDeleteParams {
    pub task_id: String,
    pub agent_id: String,
}

/// external_agents.delete - 删除外部 agent 实例
///
/// 删除 session.yaml 文件和对应的 agent 目录
pub async fn handle_delete(msg: &ClientMessage) -> ServerMessage {
    let params: Result<ExternalAgentsDeleteParams, _> = msg.parse_payload();

    match params {
        Ok(request) => {
            tracing::info!("external_agents.delete: task_id={}, agent_id={}",
                request.task_id, request.agent_id);

            let workspace_root = get_workspace_root();
            let agents_dir = workspace_root
                .join("tasks")
                .join(&request.task_id)
                .join(".at")
                .join("external_agents");

            // 删除 session.yaml 文件
            let session_yaml_path = agents_dir.join(format!("{}.yaml", request.agent_id));
            if session_yaml_path.exists() {
                if let Err(e) = std::fs::remove_file(&session_yaml_path) {
                    tracing::error!("external_agents.delete: failed to remove session.yaml: {}", e);
                    return ServerMessage::error(
                        &msg.msg_type,
                        msg.id.clone(),
                        ErrorCode::InternalError,
                        &format!("Failed to delete session.yaml: {}", e),
                    );
                }
                tracing::info!("external_agents.delete: removed {}", session_yaml_path.display());
            } else {
                tracing::warn!("external_agents.delete: session.yaml not found: {}", session_yaml_path.display());
            }

            // 删除 agent 目录（包含 init/status/takeover 等运行记录）
            let agent_dir = agents_dir.join(&request.agent_id);
            if agent_dir.exists() {
                if let Err(e) = std::fs::remove_dir_all(&agent_dir) {
                    tracing::error!("external_agents.delete: failed to remove agent dir: {}", e);
                    return ServerMessage::error(
                        &msg.msg_type,
                        msg.id.clone(),
                        ErrorCode::InternalError,
                        &format!("Failed to delete agent directory: {}", e),
                    );
                }
                tracing::info!("external_agents.delete: removed agent dir {}", agent_dir.display());
            }

            // 推送 deleted 事件给前端，附带最新的 agents 列表
            let run_registry = get_run_registry();

            // 获取最新的 agents 列表
            let agents_dir = workspace_root
                .join("tasks")
                .join(&request.task_id)
                .join(".at")
                .join("external_agents");

            let mut agents = Vec::new();
            if let Ok(entries) = std::fs::read_dir(&agents_dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.extension().map(|e| e == "yaml").unwrap_or(false) {
                        if let Some(_agent_id) = path.file_stem().and_then(|s| s.to_str()) {
                            if let Ok(session) = SessionYaml::from_file(&path) {
                                // 查询队列状态
                                let session_id = session.custom_env_vars.as_ref()
                                    .and_then(|v| v.get("SESSION_ID").cloned());
                                let external_queue = get_external_agent_queue();
                                let session_id_ref = session_id.as_deref().unwrap_or("");
                                let is_running = external_queue.is_running(session_id_ref).await;
                                let queue_length = external_queue.get_queue_length(session_id_ref).await;
                                let queue_items = external_queue.list_queued_for_session(session_id_ref).await;

                                agents.push(serde_json::json!({
                                    "agent_id": session.agent_id,
                                    "template_id": session.template_id,
                                    "agent_type": format!("{}", session.agent_type),
                                    "status": format!("{}", session.status),
                                    "last_run_id": session.last_run_id,
                                    "last_run_summary": session.last_run_summary,
                                    "session_id": session_id,
                                    "is_running": is_running,
                                    "queue_length": queue_length,
                                    "queue_items": queue_items,
                                }));
                            }
                        }
                    }
                }
            }

            let deleted_event = serde_json::json!({
                "type": "external_agent_deleted",
                "task_id": request.task_id,
                "agent_id": request.agent_id,
                "agents": agents,
                "count": agents.len(),
            });
            run_registry.publish_raw_to_task(&request.task_id, deleted_event).await;

            ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                "deleted": true,
                "agent_id": request.agent_id,
                "message": format!("Agent {} deleted", request.agent_id)
            }))
        }
        Err(e) => {
            tracing::error!("external_agents.delete: invalid params: {:?}", e);
            ServerMessage::error(
                &msg.msg_type,
                msg.id.clone(),
                ErrorCode::InvalidParams,
                "Invalid parameters. Required: task_id, agent_id",
            )
        }
    }
}