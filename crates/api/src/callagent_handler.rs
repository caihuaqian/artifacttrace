//! CallAgent handler implementation
//!
//! Implements the CallAgentHandler trait for the API layer,
//! handling the actual enqueueing of delegated runs.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use artifacttrace_executor::runner::CallAgentHandler;
use artifacttrace_core::RunStartContext;
use crate::run_registry::get_run_registry;
use crate::ws::message::RunsStartParams;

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

/// Initialize the CallAgent handler
pub fn init_call_agent_handler() {
    let handler = Arc::new(ApiCallAgentHandler);
    artifacttrace_executor::runner::set_call_agent_handler(handler);
    tracing::info!("CallAgent handler initialized");
}