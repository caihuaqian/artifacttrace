//! ApiExternalAgentQueueNextHandler Implementation
//!
//! Implementation of ExternalAgentQueueNextHandler for triggering queued requests.
//!
//! 注意：现在使用 enqueue_only() 入队，scheduler worker 后台执行
//! 此 handler 主要用于处理特殊命令（status, update_context, takeover）

use std::future::Future;
use std::pin::Pin;
use artifacttrace_executor::{ExternalAgentQueueNextHandler, get_external_agent_queue, ExternalAgentRegistry};
use artifacttrace_core::{InjectionPlan, RunStartContext};
use crate::run_registry::get_run_registry;
use crate::ws::message::RunsStartParams;
use crate::config::get_workspace_root;

use super::event_handler_impl::push_external_agents_list;

/// Implementation of ExternalAgentQueueNextHandler for the API layer
pub struct ApiExternalAgentQueueNextHandler;

impl ExternalAgentQueueNextHandler for ApiExternalAgentQueueNextHandler {
    /// Handle a queued request that should be executed
    fn handle_queued_request(
        &self,
        task_id: &str,
        agent_id: &str,
        command: &str,
        params: serde_json::Value,
    ) -> Pin<Box<dyn Future<Output = Result<String, String>> + Send + '_>> {
        let task_id = task_id.to_string();
        let agent_id = agent_id.to_string();
        let command = command.to_string();
        let params = params.clone();

        Box::pin(async move {
            match command.as_str() {
                "send" => {
                    // 从 params 提取参数
                    let prompt = params.get("prompt")
                        .and_then(|p| p.as_str())
                        .map(|s| s.to_string())
                        .unwrap_or_default();
                    let context = params.get("context")
                        .and_then(|c| serde_json::from_value::<RunStartContext>(c.clone()).ok());
                    let injection_plan = params.get("injection_plan")
                        .and_then(|p| serde_json::from_value::<InjectionPlan>(p.clone()).ok());

                    // Extract caller info for return run
                    let parent_agent_id = params.get("parent_agent_id")
                        .and_then(|p| p.as_str())
                        .map(|s| s.to_string());
                    let parent_run_id = params.get("parent_run_id")
                        .and_then(|p| p.as_str())
                        .map(|s| s.to_string());
                    let depth = params.get("depth")
                        .and_then(|p| p.as_u64())
                        .map(|d| d as u32)
                        .unwrap_or(1);
                    let root_run_id = params.get("root_run_id")
                        .and_then(|p| p.as_str())
                        .map(|s| s.to_string());

                    let workspace_root = get_workspace_root();

                    // Check if this agent is external
                    if let Ok(registry) = ExternalAgentRegistry::load(&task_id, &workspace_root) {
                        if let Some(Some(session)) = registry.get(&agent_id).ok() {
                            // External agent - use enqueue_only
                            let session_id = session.custom_env_vars.as_ref()
                                .and_then(|v| v.get("SESSION_ID").cloned())
                                .unwrap_or_else(|| agent_id.clone());

                            // 构造 queue_params
                            let queue_params = serde_json::json!({
                                "prompt": prompt.clone(),
                                "context": context.clone(),
                                "injection_plan": injection_plan.clone(),
                                "parent_agent_id": parent_agent_id.clone(),
                                "parent_run_id": parent_run_id.clone(),
                                "depth": depth,
                                "root_run_id": root_run_id.clone(),
                            });

                            // 直接入队，scheduler worker 后台执行
                            let external_queue = get_external_agent_queue();
                            let queue_id = external_queue.enqueue_only(
                                &session_id,
                                &agent_id,
                                &task_id,
                                "send",
                                queue_params,
                                parent_agent_id.as_deref(),
                                parent_run_id.as_deref(),
                                depth,
                                root_run_id.as_deref(),
                            ).await;

                            tracing::info!(
                                "ExternalAgentQueueNextHandler: queued send request for external agent {} (session {}), request_id={}",
                                agent_id, session_id, queue_id
                            );

                            // 推送队列状态更新
                            let run_registry = get_run_registry();
                            push_external_agents_list(&task_id, &workspace_root, &run_registry).await;

                            return Ok(queue_id);
                        }
                    }

                    // Not external - use RunRegistry
                    let request = RunsStartParams {
                        task_id: Some(task_id.clone()),
                        agent_id: Some(agent_id.clone()),
                        mode: Some("task".to_string()),
                        inputs: Some(serde_json::json!({ "prompt": prompt })),
                        context,
                        injection_plan,
                        depth,
                        parent_run_id,
                        root_run_id,
                        parent_agent_id,
                        run_mode: Some("delegate".to_string()),
                        ..Default::default()
                    };

                    let registry = get_run_registry();
                    let queue_id = registry.enqueue_only(&task_id, &agent_id, request).await;

                    tracing::info!(
                        "ExternalAgentQueueNextHandler: enqueued send request for ({}, {}) with queue_id={}",
                        task_id, agent_id, queue_id
                    );

                    Ok(queue_id)
                }
                "status" | "update_context" | "takeover" => {
                    // 其他命令暂时返回错误，后续完善
                    tracing::warn!(
                        "ExternalAgentQueueNextHandler: unsupported command {} for ({}, {})",
                        command, task_id, agent_id
                    );
                    Err(format!("Unsupported queued command: {}", command))
                }
                _ => {
                    Err(format!("Unknown queued command: {}", command))
                }
            }
        })
    }
}