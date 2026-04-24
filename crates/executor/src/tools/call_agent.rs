//! Call agent tool - delegate tasks to other agents
//!
//! This tool enables multi-agent scheduling by allowing an agent to delegate
//! tasks to other specialized agents.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Instant;

use async_trait::async_trait;
use artifacttrace_core::RunStartContext;

use crate::tool::{Tool, require_str};
use crate::tool_context::ToolContext;

/// Handler trait for callagent delegation.
/// The API layer implements this to handle the actual enqueueing.
pub trait CallAgentHandler: Send + Sync {
    /// Handle a callagent request.
    /// Returns the queue_id if successful, or an error message.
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
    ) -> Pin<Box<dyn Future<Output = Result<String, String>> + Send + '_>>;
}

/// Global handler for callagent - set by the API layer during initialization.
static CALL_AGENT_HANDLER: std::sync::OnceLock<Arc<dyn CallAgentHandler>> = std::sync::OnceLock::new();

/// Set the global callagent handler.
pub fn set_call_agent_handler(handler: Arc<dyn CallAgentHandler>) {
    let _ = CALL_AGENT_HANDLER.set(handler);
}

/// Get the global callagent handler.
pub fn get_call_agent_handler() -> Option<Arc<dyn CallAgentHandler>> {
    CALL_AGENT_HANDLER.get().cloned()
}

/// Tool for delegating tasks to other agents.
///
/// This tool enables the multi-agent scheduling feature:
/// - A coordinator agent can delegate tasks to specialized agents
/// - Uses queue-based execution with depth limits
/// - Creates return runs to bring results back to the caller
pub struct CallAgentTool;

impl CallAgentTool {
    pub fn new() -> Self {
        Self
    }
}

impl Default for CallAgentTool {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Tool for CallAgentTool {
    fn name(&self) -> &str {
        "callagent"
    }

    fn description(&self) -> &str {
        "Delegate a task to another agent. Use this to invoke specialized agents for specific work. \
         The delegated agent will execute the task and return results to you."
    }

    fn parameters_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "agent_id": {
                    "type": "string",
                    "description": "Target agent ID to delegate the task to (e.g., '阿工', '阿器')"
                },
                "prompt": {
                    "type": "string",
                    "description": "The task description to delegate. Be specific about what you want the agent to do."
                },
                "context": {
                    "type": "object",
                    "description": "Optional context data to pass to the agent (key-value pairs)"
                }
            },
            "required": ["agent_id", "prompt"]
        })
    }

    async fn execute(
        &self,
        params: serde_json::Value,
        ctx: Arc<ToolContext>,
    ) {
        let start = Instant::now();
        tracing::info!("=== CallAgentTool::execute START ===");
        tracing::info!("  run_id: {}, agent_id: {}, depth: {}", ctx.run_id, ctx.agent_id, ctx.depth);

        // 1. Get parameters
        let target_agent_id = match require_str(&params, "agent_id") {
            Ok(id) => id,
            Err(e) => {
                ctx.fail(e.to_string());
                return;
            }
        };
        let prompt = match require_str(&params, "prompt") {
            Ok(p) => p,
            Err(e) => {
                ctx.fail(e.to_string());
                return;
            }
        };
        let context = params.get("context").cloned();
        tracing::info!("  target_agent_id: {}, prompt length: {}", target_agent_id, prompt.len());

        // 2. Check depth limit (use context values, not global settings)
        let max_depth = ctx.max_agent_depth;
        let current_depth = ctx.depth;
        tracing::info!("  max_depth: {}, current_depth: {}", max_depth, current_depth);

        if current_depth + 1 > max_depth {
            tracing::warn!("  DEPTH EXCEEDED: {} + 1 > {}", current_depth, max_depth);
            ctx.fail(format!(
                "Max agent depth exceeded: current depth {} + 1 > max {}",
                current_depth, max_depth
            ));
            return;
        }

        // 3. Get handler
        tracing::info!("  Getting CallAgentHandler...");
        let handler = get_call_agent_handler();
        tracing::info!("  Handler result: {}", if handler.is_some() { "Some" } else { "None" });

        let handler = match handler {
            Some(h) => h,
            None => {
                tracing::error!("  ERROR: CallAgent handler not initialized!");
                ctx.fail("CallAgent handler not initialized".to_string());
                return;
            }
        };

        // 4. Call the handler with inheritance parameters
        let task_id = ctx.task_id.clone().unwrap_or_default();
        tracing::info!("  Calling handler.handle_callagent...");
        let queue_id = match handler.handle_callagent(
            &task_id,
            target_agent_id,
            prompt,
            context,
            current_depth,
            &ctx.run_id,
            ctx.root_run_id.as_deref(),
            &ctx.agent_id,
            // Inheritance parameters
            ctx.history_mode.as_deref(),
            ctx.ui_context.as_ref().map(|arc| arc.as_ref()),
            ctx.mode.as_deref(),
        ).await {
            Ok(id) => id,
            Err(e) => {
                tracing::error!("  Handler error: {}", e);
                ctx.fail(e);
                return;
            }
        };

        // 5. Return result
        let duration = start.elapsed();
        tracing::info!(
            "=== CallAgentTool::execute SUCCESS === queue_id={}, duration={:?}",
            queue_id, duration
        );

        ctx.complete(serde_json::json!({
            "message": format!(
                "Task delegated to agent '{}'. Queue ID: {}. The agent will process this and results will be available in a follow-up message.",
                target_agent_id, queue_id
            ),
            "queue_id": queue_id,
            "target_agent_id": target_agent_id
        }));
    }
}