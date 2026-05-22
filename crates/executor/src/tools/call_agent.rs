//! Call agent tool - delegate tasks to other agents
//!
//! This tool enables multi-agent scheduling by allowing an agent to delegate
//! tasks to other specialized agents.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Instant;

use async_trait::async_trait;
use artifacttrace_core::{RunStartContext, InjectionPlan};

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
    ) -> Pin<Box<dyn Future<Output = Result<String, String>> + Send + '_>>;
}

/// Handler trait for external agent events.
/// The API layer implements this to push events to frontend.
pub trait ExternalAgentEventHandler: Send + Sync {
    /// Handle external agent created event (after session.yaml written)
    fn handle_created(
        &self,
        task_id: &str,
        agent_id: &str,
        template_id: &str,
        status: &str,
    ) -> Pin<Box<dyn Future<Output = ()> + Send + '_>>;

    /// Handle external agent initialized event (after init completed)
    fn handle_initialized(
        &self,
        task_id: &str,
        agent_id: &str,
        init_run_id: &str,
        success: bool,
    ) -> Pin<Box<dyn Future<Output = ()> + Send + '_>>;
}

/// Handler trait for triggering queued external agent requests.
/// The API layer implements this to execute the next queued request.
pub trait ExternalAgentQueueNextHandler: Send + Sync {
    /// Handle a queued request that should be executed.
    /// Returns the run_id if started, or queue_id if re-queued.
    fn handle_queued_request(
        &self,
        task_id: &str,
        agent_id: &str,
        command: &str,
        params: serde_json::Value,
    ) -> Pin<Box<dyn Future<Output = Result<String, String>> + Send + '_>>;
}

/// Handler trait for providing history data for external agent init.
/// The API layer implements this to provide Layer 2/3 data.
pub trait ExternalAgentHistoryProvider: Send + Sync {
    /// Get history summary for a task (Layer 2)
    fn get_history_summary(
        &self,
        task_id: &str,
    ) -> Pin<Box<dyn Future<Output = Option<String>> + Send + '_>>;

    /// Get recent conversation for a task/agent (Layer 3)
    fn get_recent_conversation(
        &self,
        task_id: &str,
        agent_id: &str,
        max_runs: usize,
    ) -> Pin<Box<dyn Future<Output = Option<String>> + Send + '_>>;
}

/// Global handler for callagent - set by the API layer during initialization.
static CALL_AGENT_HANDLER: std::sync::OnceLock<Arc<dyn CallAgentHandler>> = std::sync::OnceLock::new();

/// Global handler for external agent events - set by the API layer.
static EXTERNAL_AGENT_EVENT_HANDLER: std::sync::OnceLock<Arc<dyn ExternalAgentEventHandler>> = std::sync::OnceLock::new();

/// Global handler for queued request triggering - set by the API layer.
static EXTERNAL_AGENT_QUEUE_NEXT_HANDLER: std::sync::OnceLock<Arc<dyn ExternalAgentQueueNextHandler>> = std::sync::OnceLock::new();

/// Global handler for history data - set by the API layer.
static EXTERNAL_AGENT_HISTORY_PROVIDER: std::sync::OnceLock<Arc<dyn ExternalAgentHistoryProvider>> = std::sync::OnceLock::new();

/// Set the global callagent handler.
pub fn set_call_agent_handler(handler: Arc<dyn CallAgentHandler>) {
    let _ = CALL_AGENT_HANDLER.set(handler);
}

/// Get the global callagent handler.
pub fn get_call_agent_handler() -> Option<Arc<dyn CallAgentHandler>> {
    CALL_AGENT_HANDLER.get().cloned()
}

/// Set the global external agent event handler.
pub fn set_external_agent_event_handler(handler: Arc<dyn ExternalAgentEventHandler>) {
    let _ = EXTERNAL_AGENT_EVENT_HANDLER.set(handler);
}

/// Get the global external agent event handler.
pub fn get_external_agent_event_handler() -> Option<Arc<dyn ExternalAgentEventHandler>> {
    EXTERNAL_AGENT_EVENT_HANDLER.get().cloned()
}

/// Set the global queue next handler.
pub fn set_external_agent_queue_next_handler(handler: Arc<dyn ExternalAgentQueueNextHandler>) {
    let _ = EXTERNAL_AGENT_QUEUE_NEXT_HANDLER.set(handler);
}

/// Get the global queue next handler.
pub fn get_external_agent_queue_next_handler() -> Option<Arc<dyn ExternalAgentQueueNextHandler>> {
    EXTERNAL_AGENT_QUEUE_NEXT_HANDLER.get().cloned()
}

/// Set the global history provider.
pub fn set_external_agent_history_provider(handler: Arc<dyn ExternalAgentHistoryProvider>) {
    let _ = EXTERNAL_AGENT_HISTORY_PROVIDER.set(handler);
}

/// Get the global history provider.
pub fn get_external_agent_history_provider() -> Option<Arc<dyn ExternalAgentHistoryProvider>> {
    EXTERNAL_AGENT_HISTORY_PROVIDER.get().cloned()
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
        "call_agent"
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
                },
                "injected_files": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "Optional list of file paths to inject into the agent's working set. These files will be included in the agent's context. Paths relative to task directory."
                },
                "injection_plan_mode": {
                    "type": "string",
                    "enum": ["inherit", "regenerate", "merge"],
                    "description": "How to handle injection plan inheritance. 'inherit' = use parent's plan, 'regenerate' = generate new plan for child, 'merge' = combine parent and child plans. Default: 'inherit'"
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
        let injected_files = params.get("injected_files")
            .and_then(|v| v.as_array())
            .map(|arr| arr.iter()
                .filter_map(|item| item.as_str().map(|s| s.to_string()))
                .collect::<Vec<String>>()
            );
        let injection_plan_mode = params.get("injection_plan_mode")
            .and_then(|v| v.as_str())
            .unwrap_or("inherit");
        tracing::info!("  target_agent_id: {}, prompt length: {}", target_agent_id, prompt.len());
        tracing::info!("  injection_plan_mode: {}", injection_plan_mode);

        // Determine injection_plan based on mode
        let injection_plan_to_pass: Option<&InjectionPlan> = match injection_plan_mode {
            "inherit" => ctx.injection_plan.as_ref().map(|arc| arc.as_ref()),
            "regenerate" => None, // Child will generate its own
            "merge" => ctx.injection_plan.as_ref().map(|arc| arc.as_ref()), // Pass for merging
            _ => ctx.injection_plan.as_ref().map(|arc| arc.as_ref()),
        };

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
            injected_files,  // 新增：注入文件列表
            current_depth,
            &ctx.run_id,
            ctx.root_run_id.as_deref(),
            &ctx.agent_id,
            // Inheritance parameters
            ctx.history_mode.as_deref(),
            ctx.ui_context.as_ref().map(|arc| arc.as_ref()),
            ctx.mode.as_deref(),
            injection_plan_to_pass,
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