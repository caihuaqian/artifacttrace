//! CallAgent handler implementation
//!
//! Implements the CallAgentHandler trait for the API layer,
//! handling the actual enqueueing of delegated runs.
//!
//! Also implements ExternalAgentEventHandler for pushing events to frontend.
//!
//! Also implements ExternalAgentQueueNextHandler for triggering queued requests.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use artifacttrace_executor::{CallAgentHandler, ExternalAgentEventHandler, ExternalAgentQueueNextHandler, get_external_agent_queue};
use artifacttrace_core::{RunStartContext, InjectionPlan, TraceEvent, SessionYaml};
use crate::run_registry::get_run_registry;
use crate::ws::message::RunsStartParams;
use crate::config::get_workspace_root;

/// Implementation of CallAgentHandler for the API layer
pub struct ApiCallAgentHandler;

impl CallAgentHandler for ApiCallAgentHandler {
    fn handle_callagent(
        &self,
        task_id: &str,
        target_agent_id: &str,
        prompt: &str,
        context: Option<serde_json::Value>,
        current_depth: u32,
        run_id: &str,
        root_run_id: Option<&str>,
        agent_id: &str,
        // Inheritance parameters
        history_mode: Option<&str>,
        ui_context: Option<&RunStartContext>,
        mode: Option<&str>,
        injection_plan: Option<&InjectionPlan>,
    ) -> Pin<Box<dyn Future<Output = Result<String, String>> + Send + '_>> {
        // Clone all strings to owned values to avoid lifetime issues
        let task_id = task_id.to_string();
        let target_agent_id = target_agent_id.to_string();
        let prompt = prompt.to_string();
        let run_id = run_id.to_string();
        let root_run_id = root_run_id.map(|s| s.to_string());
        let agent_id = agent_id.to_string();
        let history_mode = history_mode.map(|s| s.to_string());
        let ui_context = ui_context.cloned();
        let mode = mode.map(|s| s.to_string());
        let injection_plan = injection_plan.cloned();

        Box::pin(async move {
            // Build the runs.start request with inherited parameters
            let request = RunsStartParams {
                task_id: Some(task_id.clone()),
                agent_id: Some(target_agent_id.clone()),
                mode: mode.or(Some("task".to_string())),
                history_mode,  // Inherit from parent run
                inputs: Some(serde_json::json!({
                    "prompt": prompt,
                    "context": context
                })),
                context: ui_context,  // Inherit from parent run
                depth: current_depth + 1,
                parent_run_id: Some(run_id),
                root_run_id,
                parent_agent_id: Some(agent_id),
                run_mode: Some("delegate".to_string()),
                injection_plan,  // Inherit from parent run
                ..Default::default()
            };

            // Log before enqueue (clone for logging)
            let history_mode_log = request.history_mode.clone();

            // Enqueue the request
            let registry = get_run_registry();
            let queue_id = registry.enqueue_only(&task_id, &target_agent_id, request).await;

            tracing::info!(
                "CallAgentHandler: enqueued request for ({}, {}) with queue_id={}, depth={}, history_mode={:?}",
                task_id, target_agent_id, queue_id, current_depth + 1, history_mode_log
            );

            Ok(queue_id)
        })
    }
}

/// Implementation of ExternalAgentEventHandler for the API layer
pub struct ApiExternalAgentEventHandler;

impl ExternalAgentEventHandler for ApiExternalAgentEventHandler {
    /// Handle external agent created event - 推送完整 agents 列表
    fn handle_created(
        &self,
        task_id: &str,
        agent_id: &str,
        template_id: &str,
        status: &str,
    ) -> Pin<Box<dyn Future<Output = ()> + Send + '_>> {
        let task_id = task_id.to_string();
        let agent_id = agent_id.to_string();
        let template_id = template_id.to_string();
        let status = status.to_string();

        Box::pin(async move {
            let registry = get_run_registry();
            let workspace_root = get_workspace_root();

            // 获取最新的 agents 列表
            let agents = build_external_agents_list(&task_id, &workspace_root).await;

            // 推送 external_agent_created 事件到前端（包含完整列表）
            let event = serde_json::json!({
                "type": "external_agent_created",
                "task_id": task_id,
                "agent_id": agent_id,
                "template_id": template_id,
                "status": status,
                "agents": agents,
                "count": agents.len(),
            });
            registry.publish_raw_to_task(&task_id, event).await;
            tracing::info!("ExternalAgentEventHandler: pushed created event for {} with {} agents", agent_id, agents.len());
        })
    }

    /// Handle external agent initialized event - 推送完整 agents 列表
    fn handle_initialized(
        &self,
        task_id: &str,
        agent_id: &str,
        init_run_id: &str,
        success: bool,
    ) -> Pin<Box<dyn Future<Output = ()> + Send + '_>> {
        let task_id = task_id.to_string();
        let agent_id = agent_id.to_string();
        let init_run_id = init_run_id.to_string();

        Box::pin(async move {
            let registry = get_run_registry();
            let workspace_root = get_workspace_root();

            // 获取最新的 agents 列表
            let agents = build_external_agents_list(&task_id, &workspace_root).await;

            // 推送 external_agent_initialized 事件到前端（包含完整列表）
            let event = serde_json::json!({
                "type": "external_agent_initialized",
                "task_id": task_id,
                "agent_id": agent_id,
                "init_run_id": init_run_id,
                "success": success,
                "agents": agents,
                "count": agents.len(),
            });
            registry.publish_raw_to_task(&task_id, event).await;
            tracing::info!("ExternalAgentEventHandler: pushed initialized event for {} (success={}) with {} agents", agent_id, success, agents.len());
        })
    }
}

/// Helper function to build external agents list
async fn build_external_agents_list(task_id: &str, workspace_root: &std::path::PathBuf) -> Vec<serde_json::Value> {
    let agents_dir = workspace_root
        .join("tasks")
        .join(task_id)
        .join(".at")
        .join("external_agents");

    let mut agents = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&agents_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().map(|e| e == "yaml").unwrap_or(false) {
                if let Some(agent_id) = path.file_stem().and_then(|s| s.to_str()) {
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
    agents
}

/// Initialize the CallAgent handler
pub fn init_call_agent_handler() {
    let handler = Arc::new(ApiCallAgentHandler);
    artifacttrace_executor::set_call_agent_handler(handler);
    tracing::info!("CallAgent handler initialized");
}

/// Initialize the ExternalAgent event handler
pub fn init_external_agent_event_handler() {
    let handler = Arc::new(ApiExternalAgentEventHandler);
    artifacttrace_executor::set_external_agent_event_handler(handler);
    tracing::info!("ExternalAgent event handler initialized");
}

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
                    // 从 params 提取参数，构建 runs.start request
                    let prompt = params.get("prompt")
                        .and_then(|p| p.as_str())
                        .map(|s| s.to_string())
                        .unwrap_or_default();
                    let context = params.get("context")
                        .and_then(|c| serde_json::from_value::<RunStartContext>(c.clone()).ok());
                    let injection_plan = params.get("injection_plan")
                        .and_then(|p| serde_json::from_value::<InjectionPlan>(p.clone()).ok());

                    let request = RunsStartParams {
                        task_id: Some(task_id.clone()),
                        agent_id: Some(agent_id.clone()),
                        mode: Some("task".to_string()),
                        inputs: Some(serde_json::json!({ "prompt": prompt })),
                        context,
                        injection_plan,
                        ..Default::default()
                    };

                    // Enqueue the request
                    let registry = get_run_registry();
                    let queue_id = registry.enqueue_only(&task_id, &agent_id, request).await;

                    tracing::info!(
                        "ExternalAgentQueueNextHandler: enqueued send request for ({}, {}) with queue_id={}",
                        task_id, agent_id, queue_id
                    );

                    // Wakeup scheduler to trigger execution
                    registry.wakeup_scheduler();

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

/// Initialize the ExternalAgent queue next handler
pub fn init_external_agent_queue_next_handler() {
    let handler = Arc::new(ApiExternalAgentQueueNextHandler);
    artifacttrace_executor::set_external_agent_queue_next_handler(handler);
    tracing::info!("ExternalAgent queue next handler initialized");
}