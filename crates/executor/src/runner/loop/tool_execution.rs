//! Tool execution for agentic loop

use std::sync::Arc;
use std::time::Duration;

use artifacttrace_core::{DpmlDataRef, DpmlHead, DpmlTail, SideEffect};
use artifacttrace_llm::ToolCallRequest;
use futures::StreamExt;
use tokio::time::timeout;

use super::types::{AgenticLoop, ToolCallResult};
use crate::error::ExecutorError;
use crate::runner::context::RunnerContext;
use crate::runner::tool::{ToolError, ToolOutput};

impl AgenticLoop {
    /// Execute tool calls with trace recording.
    pub(super) async fn execute_tool_calls_with_trace(
        &self,
        calls: &[ToolCallRequest],
        ctx: &RunnerContext,
        step_id: &str,
    ) -> Vec<ToolCallResult> {
        let mut results = Vec::new();

        for call in calls {
            if self.is_cancelled() {
                tracing::info!("Run cancelled, skipping remaining tool calls");
                results.push(ToolCallResult {
                    id: call.id.clone(),
                    name: call.name.clone(),
                    arguments: call.arguments.clone(),
                    result: Err(ToolError::Cancelled),
                    input_files: vec![],
                    output_files: vec![],
                    modified_files: vec![],
                    duration_ms: 0,
                });
                continue;
            }

            let result = self.execute_single_tool_with_trace(call, ctx, step_id).await;

            if matches!(&result.result, Err(ToolError::Cancelled)) {
                results.push(result);
                continue;
            }

            results.push(result);
        }

        results
    }

    /// Execute a single tool call with trace recording.
    async fn execute_single_tool_with_trace(
        &self,
        call: &ToolCallRequest,
        ctx: &RunnerContext,
        step_id: &str,
    ) -> ToolCallResult {
        let tool = self.tools.get(&call.name).await;

        // Check if tool exists and is allowed by permissions
        if let Some(t) = &tool {
            if !ctx.tool_permissions.is_tool_allowed(&call.name, t.source()) {
                tracing::warn!("Tool {} is not allowed by agent permissions", call.name);

                self.emit_event("tool_call_failed", &serde_json::json!({
                    "run_id": ctx.run_id,
                    "agent_id": ctx.agent_id,
                    "step_id": step_id,
                    "tool_call_id": call.id,
                    "tool_name": call.name,
                    "error": "Tool not allowed by agent permissions"
                }).to_string());

                return ToolCallResult {
                    id: call.id.clone(),
                    name: call.name.clone(),
                    arguments: call.arguments.clone(),
                    result: Err(ToolError::InvalidParameters(format!("Tool '{}' is not allowed by agent permissions", call.name))),
                    input_files: vec![],
                    output_files: vec![],
                    modified_files: vec![],
                    duration_ms: 0,
                };
            }
        }

        let (input_files, output_files, modified_files) = self.extract_file_refs(&call.name, &call.arguments);

        self.emit_event("tool_call_started", &serde_json::json!({
            "run_id": ctx.run_id,
            "agent_id": ctx.agent_id,
            "step_id": step_id,
            "tool_call_id": call.id,
            "tool_name": call.name,
            "arguments": call.arguments,
            "input_files": input_files
        }).to_string());

        let start = std::time::Instant::now();
        let execution_result = match tool {
            Some(ref tool) => {
                let timeout_duration = tool.execution_timeout();
                let tool_clone = Arc::clone(tool);
                let args = call.arguments.clone();
                let ctx_clone = ctx.clone();

                let result = tokio::select! {
                    // Execute with panic protection and timeout
                    output = Self::execute_tool_safe(tool_clone, args, ctx_clone, timeout_duration) => {
                        output
                    }
                    _ = self.wait_for_cancel() => {
                        tool.cancel();

                        self.emit_event("tool_call_failed", &serde_json::json!({
                            "run_id": ctx.run_id,
                            "agent_id": ctx.agent_id,
                            "step_id": step_id,
                            "tool_call_id": call.id,
                            "tool_name": call.name,
                            "error": "Cancelled by user"
                        }).to_string());

                        return ToolCallResult {
                            id: call.id.clone(),
                            name: call.name.clone(),
                            arguments: call.arguments.clone(),
                            result: Err(ToolError::Cancelled),
                            input_files,
                            output_files,
                            modified_files,
                            duration_ms: start.elapsed().as_millis() as u64,
                        };
                    }
                };
                result
            }
            None => Err(ToolError::InvalidParameters(format!("Unknown tool: {}", call.name))),
        };

        let duration_ms = start.elapsed().as_millis() as u64;

        match &execution_result {
            Ok(output) => {
                self.emit_event("tool_call_completed", &serde_json::json!({
                    "run_id": ctx.run_id,
                    "agent_id": ctx.agent_id,
                    "step_id": step_id,
                    "tool_call_id": call.id,
                    "tool_name": call.name,
                    "result": output.result,
                    "input_files": input_files,   // 读取的文件
                    "output_files": output_files, // 写入的文件
                    "modified_files": modified_files,
                    "duration_ms": duration_ms
                }).to_string());
            }
            Err(e) => {
                self.emit_event("tool_call_failed", &serde_json::json!({
                    "run_id": ctx.run_id,
                    "agent_id": ctx.agent_id,
                    "step_id": step_id,
                    "tool_call_id": call.id,
                    "tool_name": call.name,
                    "error": e.to_string()
                }).to_string());
            }
        }

        ToolCallResult {
            id: call.id.clone(),
            name: call.name.clone(),
            arguments: call.arguments.clone(),
            result: execution_result,
            input_files,
            output_files,
            modified_files,
            duration_ms,
        }
    }

    /// Execute a tool with panic protection and timeout.
    ///
    /// This wraps the tool execution in a tokio task to isolate panics,
    /// and applies a timeout to prevent hanging.
    async fn execute_tool_safe(
        tool: Arc<dyn crate::runner::Tool>,
        args: serde_json::Value,
        ctx: RunnerContext,
        timeout_duration: Duration,
    ) -> Result<ToolOutput, ToolError> {
        // Spawn a task to isolate the tool execution
        let handle = tokio::spawn(async move {
            tool.execute(args, &ctx).await
        });

        // Wait with timeout
        match tokio::time::timeout(timeout_duration, handle).await {
            Ok(Ok(result)) => result,  // Tool completed successfully
            Ok(Err(join_error)) => {
                // Task panicked or was cancelled
                if join_error.is_panic() {
                    let panic_msg = join_error.into_panic();
                    let panic_str = if let Some(s) = panic_msg.downcast_ref::<&str>() {
                        s.to_string()
                    } else if let Some(s) = panic_msg.downcast_ref::<String>() {
                        s.clone()
                    } else {
                        "Unknown panic".to_string()
                    };
                    tracing::error!("Tool execution panicked: {}", panic_str);
                    Err(ToolError::Panicked(panic_str))
                } else {
                    // Task was cancelled (shouldn't happen in normal operation)
                    Err(ToolError::Cancelled)
                }
            }
            Err(_) => {
                // Timeout
                tracing::warn!("Tool execution timed out after {:?}", timeout_duration);
                Err(ToolError::Timeout(timeout_duration))
            }
        }
    }
}