//! runs.start handler.
//!
//! 改进：与内置智能体行为一致
//! - 外置智能体：直接调用 enqueue_only() 入队
//! - scheduler worker 后台执行
//! - 完成后创建 return_run

use artifacttrace_core::{TraceEvent, SessionYaml};
use artifacttrace_executor::{ExternalAgentRegistry, get_external_agent_queue};
use crate::config::get_workspace_root;
use crate::run_registry::get_run_registry;
use crate::ws::message::*;
use crate::ws::methods::run::utils::generate_run_id;

use super::super::utils;
use super::utils::validate_request;

/// Helper: Push updated external agents list to frontend
async fn push_external_agents_list(
    task_id: &str,
    workspace_root: &std::path::Path,
    run_registry: &crate::run_registry::RunRegistry,
) {
    use crate::ws::methods::run::scheduler::push_external_agent_queue_status;
    push_external_agent_queue_status(task_id, workspace_root, run_registry).await;
}

/// runs.start - 启动 Run（入队，scheduler 后台执行）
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

            // 检查是否为外部 agent
            if !utils::is_agent_mode(&task_id) {
                // 尝试加载 External Agent Registry
                if let Ok(registry) = ExternalAgentRegistry::load(&task_id, &workspace_root) {
                    if let Some(Some(session)) = registry.get(&agent_id).ok() {
                        // 外部 agent - 直接入队，scheduler 后台执行
                        tracing::info!("Detected external agent: {}", agent_id);

                        // 从 session.custom_env_vars 获取 SESSION_ID（排队 key）
                        let session_id = session.custom_env_vars.as_ref()
                            .and_then(|v| v.get("SESSION_ID").cloned())
                            .unwrap_or_else(|| {
                                tracing::warn!("External agent {} has no SESSION_ID, using agent_id as queue key", agent_id);
                                agent_id.clone()
                            });

                        tracing::info!("External agent session_id for queue: {}", session_id);

                        // 提取用户消息用于 params
                        let prompt = request.inputs
                            .as_ref()
                            .and_then(|i| i.get("prompt"))
                            .and_then(|p| p.as_str())
                            .map(|s| s.to_string());

                        // 构造 params（用于 scheduler worker 执行）
                        let queue_params = serde_json::json!({
                            "prompt": prompt,
                            "context": request.context,
                            "injection_plan": request.injection_plan,
                            "inputs": request.inputs,
                            "parent_agent_id": request.parent_agent_id,
                            "parent_run_id": request.parent_run_id,
                            "depth": request.depth,
                            "root_run_id": request.root_run_id,
                        });

                        // 直接入队（与内置智能体行为一致）
                        let external_queue = get_external_agent_queue();
                        let queue_id = external_queue.enqueue_only(
                            &session_id,
                            &agent_id,
                            &task_id,
                            "send",
                            queue_params,
                            request.parent_agent_id.as_deref(),
                            request.parent_run_id.as_deref(),
                            request.depth,
                            request.root_run_id.as_deref(),
                        ).await;

                        tracing::info!("External agent {} (session {}) queued, request_id={}",
                            agent_id, session_id, queue_id);

                        // 发送 run_queued 事件
                        let run_registry = get_run_registry();
                        let prompt_summary = utils::extract_prompt_summary(&request.inputs);
                        let queued_event = TraceEvent::run_queued(&queue_id, &task_id, &agent_id, &prompt_summary);
                        run_registry.publish_to_task(&task_id, &queued_event).await;

                        // 推送更新后的 external agents 列表
                        push_external_agents_list(&task_id, &workspace_root, &run_registry).await;

                        return ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                            "queue_id": queue_id,
                            "status": "queued",
                            "session_id": session_id,
                            "message": "Request enqueued, scheduler will start when session is idle"
                        }));
                    }
                }
            }

            // 内置 agent：入队
            let registry = get_run_registry();
            let queue_id = registry.enqueue_only(&task_id, &agent_id, request.clone()).await;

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