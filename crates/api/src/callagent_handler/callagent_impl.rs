//! ApiCallAgentHandler Implementation
//!
//! Implementation of CallAgentHandler for the API layer,
//! handling the actual enqueueing of delegated runs.
//!
//! 改进：与内置智能体行为一致
//! - 直接调用 enqueue_only() 入队
//! - scheduler worker 后台执行
//! - 完成后创建 return_run

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use artifacttrace_executor::{CallAgentHandler, get_external_agent_queue, ExternalAgentRegistry};
use artifacttrace_core::{RunStartContext, InjectionPlan, TraceEvent, SessionYaml};
use crate::run_registry::get_run_registry;
use crate::ws::message::RunsStartParams;
use crate::config::get_workspace_root;

use super::event_handler_impl::push_external_agents_list;

/// Implementation of CallAgentHandler for the API layer
pub struct ApiCallAgentHandler;

impl CallAgentHandler for ApiCallAgentHandler {
    fn handle_callagent(
        &self,
        task_id: &str,
        target_agent_id: &str,
        prompt: &str,
        context: Option<serde_json::Value>,
        injected_files: Option<Vec<String>>,  // 新增：注入文件列表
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
        let context_clone = context.clone();
        let injected_files_clone = injected_files.clone();  // 新增

        Box::pin(async move {
            let workspace_root = get_workspace_root();

            // Check if target_agent_id is an external agent
            if let Ok(registry) = ExternalAgentRegistry::load(&task_id, &workspace_root) {
                if let Some(Some(session)) = registry.get(&target_agent_id).ok() {
                    // External agent - use ExternalAgentQueue.enqueue_only()
                    tracing::info!("CallAgentHandler: detected external agent {}", target_agent_id);

                    // Get SESSION_ID from session.custom_env_vars
                    let session_id = session.custom_env_vars.as_ref()
                        .and_then(|v| v.get("SESSION_ID").cloned())
                        .unwrap_or_else(|| {
                            tracing::warn!("External agent {} has no SESSION_ID, using agent_id as queue key", target_agent_id);
                            target_agent_id.clone()
                        });

                    // Build queue params (include caller info for return run)
                    let queue_params = serde_json::json!({
                        "prompt": prompt.clone(),
                        "context": context_clone,
                        "injection_plan": injection_plan.clone(),
                        "injected_files": injected_files_clone,
                        "parent_agent_id": agent_id.clone(),
                        "parent_run_id": run_id.clone(),
                        "depth": current_depth + 1,
                        "root_run_id": root_run_id.clone(),
                    });

                    // 直接入队，scheduler worker 后台执行
                    let external_queue = get_external_agent_queue();
                    let queue_id = external_queue.enqueue_only(
                        &session_id,
                        &target_agent_id,
                        &task_id,
                        "send",
                        queue_params,
                        Some(&agent_id),
                        Some(&run_id),
                        current_depth + 1,
                        root_run_id.as_deref(),
                    ).await;

                    tracing::info!(
                        "CallAgentHandler: external agent {} (session {}) queued, request_id={}",
                        target_agent_id, session_id, queue_id
                    );

                    // Push run_queued event
                    let run_registry = get_run_registry();
                    // 使用字符安全的截取方法
                    let prompt_summary = if prompt.chars().count() > 50 {
                        let truncated: String = prompt.chars().take(50).collect();
                        format!("{}...", truncated)
                    } else {
                        prompt.clone()
                    };
                    let queued_event = TraceEvent::run_queued(&queue_id, &task_id, &target_agent_id, &prompt_summary);
                    run_registry.publish_to_task(&task_id, &queued_event).await;

                    // Push updated external agents list (spawn to background - non-blocking)
                    let task_id_bg = task_id.clone();
                    let ws_bg = workspace_root.clone();
                    let reg_bg = run_registry.clone();
                    tokio::spawn(async move {
                        push_external_agents_list(&task_id_bg, &ws_bg, &reg_bg).await;
                    });

                    return Ok(queue_id);
                }
            }

            // Not an external agent - use regular RunRegistry queue
            tracing::info!("CallAgentHandler: target {} is not external agent, using RunRegistry", target_agent_id);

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
                injected_files: injected_files_clone,  // Injected files for Working Set
                ..Default::default()
            };

            // Log before enqueue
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