//! Tool execution for agentic loop (V5 - ToolContext version)
//!
//! V5: Uses ToolContext for execution, ToolContextRegistry for background management.

use std::collections::VecDeque;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

use artifacttrace_core::ToolCallStatus;
use artifacttrace_llm::ToolCallRequest;

use super::types::{AgenticLoop, ToolCallResult};
use crate::context::RunnerContext;
use crate::tool::{ToolError, ToolOutput};
use crate::tool_context::ToolContext;
use crate::tool_context_registry::get_tool_context_registry;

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

            let result = self
                .execute_single_tool_with_trace(call, ctx, step_id)
                .await;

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
        let start = Instant::now();
        let tool_call_id = call.id.clone();
        let tool_name = call.name.clone();
        let args = call.arguments.clone();

        tracing::info!(
            tool_call_id = %tool_call_id,
            tool_name = %tool_name,
            "Executing tool"
        );

        // Find tool
        let tool = self.tools.get(&tool_name).await;
        if tool.is_none() {
            return ToolCallResult {
                id: tool_call_id.clone(),
                name: tool_name.clone(),
                arguments: args.clone(),
                result: Err(ToolError::InvalidParameters(format!(
                    "Unknown tool: {}",
                    tool_name
                ))),
                input_files: vec![],
                output_files: vec![],
                modified_files: vec![],
                duration_ms: start.elapsed().as_millis() as u64,
            };
        }
        let tool = tool.unwrap();

        if !ctx
            .tool_permissions
            .is_tool_allowed(tool.name(), tool.source())
        {
            return ToolCallResult {
                id: tool_call_id,
                name: tool_name.clone(),
                arguments: args,
                result: Err(ToolError::PermissionDenied(format!(
                    "tool '{}' from '{}' is not allowed",
                    tool.name(),
                    tool.source()
                ))),
                input_files: vec![],
                output_files: vec![],
                modified_files: vec![],
                duration_ms: start.elapsed().as_millis() as u64,
            };
        }

        // Create ToolContext from RunnerContext
        let tool_ctx = self.create_tool_context(call, ctx, step_id, &tool);

        // Register to ToolContextRegistry for cancel/background switch
        let tool_ctx = if let Some(registry) = get_tool_context_registry() {
            registry.register_sync((*tool_ctx).clone())
        } else {
            tool_ctx
        };

        // Emit tool_call_started event (include tool_context_id)
        self.emit_tool_call_started(&tool_call_id, &tool_name, &args, ctx, &tool_ctx.id);

        // Execute
        let result = self
            .execute_tool_with_context(call, tool, &tool_ctx, start)
            .await;

        // Build result
        let duration_ms = start.elapsed().as_millis() as u64;

        // Emit completion event - handle SwitchedToBackground specially
        match &result {
            Ok(output) => {
                self.emit_tool_call_completed(
                    &tool_call_id,
                    &tool_name,
                    &output.result,
                    duration_ms,
                    ctx,
                    Some(&tool_ctx.id),
                    "success",
                );
            }
            Err(ToolError::SwitchedToBackground(tc_id)) => {
                // Switched to background - emit completed with status=switched_to_background
                self.emit_tool_call_completed(
                    &tool_call_id,
                    &tool_name,
                    &serde_json::json!({
                        "status": "switched_to_background",
                        "tool_context_id": tc_id,
                        "message": "Tool is now running in background.",
                    }),
                    duration_ms,
                    ctx,
                    Some(tc_id),
                    "switched_to_background",
                );
            }
            Err(e) => {
                self.emit_tool_call_failed(
                    &tool_call_id,
                    &tool_name,
                    e.to_string(),
                    ctx,
                    Some(&tool_ctx.id),
                );
            }
        }

        ToolCallResult {
            id: tool_call_id,
            name: tool_name,
            arguments: args,
            result,
            input_files: tool_ctx.input_file_refs(),
            output_files: tool_ctx.output_file_refs(),
            modified_files: tool_ctx.modified_file_refs(),
            duration_ms,
        }
    }

    /// Create ToolContext for execution.
    fn create_tool_context(
        &self,
        call: &ToolCallRequest,
        ctx: &RunnerContext,
        _step_id: &str,
        tool: &Arc<dyn crate::tool::Tool>,
    ) -> Arc<ToolContext> {
        use std::sync::Mutex;

        let tool_ctx = ToolContext {
            id: format!("tc_{}", uuid::Uuid::new_v4()),
            tool_call_id: call.id.clone(),
            tool_name: call.name.clone(),
            status: Mutex::new(ToolCallStatus::Running),
            start_time: Instant::now(),
            start_timestamp_ms: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_millis() as u64,
            cancel_flag: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            switch_to_background_flag: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            cancel_callback: tool.cancel_callback(),
            pid: Mutex::new(None),
            output_head: Mutex::new(String::new()),
            output_tail: Mutex::new(VecDeque::new()),
            total_output_bytes: Mutex::new(0),
            error: Mutex::new(None),
            result: Mutex::new(None),
            input_file_refs: Mutex::new(Vec::new()),
            output_file_refs: Mutex::new(Vec::new()),
            modified_file_refs: Mutex::new(Vec::new()),
            command: Some(call.name.clone()),
            arguments: Some(call.arguments.clone()),
            permit: None,
            run_id: ctx.run_id.clone(),
            agent_id: ctx.agent_id.clone(),
            task_id: ctx.task_id.clone(),
            workspace_root: ctx.workspace_root.clone(),
            task_dir: ctx.task_dir.clone(),
            depth: ctx.depth,
            max_agent_depth: ctx.max_agent_depth,
            root_run_id: ctx.root_run_id.clone(),
            history_mode: ctx.history_mode.clone(),
            ui_context: ctx.ui_context.clone().map(Arc::new),
            mode: ctx.mode.clone(),
            injection_plan: ctx.injection_plan.clone(),
            event_callback: self.streaming_callback.clone(),
            persistent: false,
            persistent_name: None,
            source_type: crate::tool_context::ProcessSourceType::Shell,
        };

        Arc::new(tool_ctx)
    }

    /// Execute tool with ToolContext.
    async fn execute_tool_with_context(
        &self,
        call: &ToolCallRequest,
        tool: Arc<dyn crate::tool::Tool>,
        ctx: &Arc<ToolContext>,
        start: Instant,
    ) -> Result<ToolOutput, ToolError> {
        let timeout = tool.execution_timeout();
        let cancel_flag = ctx.cancel_flag.clone();
        let switch_to_background_flag = ctx.switch_to_background_flag.clone();
        let tool_context_id = ctx.id.clone();

        // Spawn execution task
        let tool_clone = Arc::clone(&tool);
        let args_clone = call.arguments.clone();
        let ctx_clone = Arc::clone(ctx);
        let tool_name_for_log = call.name.clone();

        tracing::info!("Spawning tool execution for {}", tool_name_for_log);

        let execute_task = tokio::spawn(async move {
            tracing::info!("Tool execution task started for {}", tool_name_for_log);
            tool_clone.execute(args_clone, ctx_clone).await
        });

        tracing::info!("Tool execution task spawned for {}", call.name);

        // Poll for completion/timeout/cancel/switch_to_background
        let check_interval = Duration::from_millis(100);
        let mut elapsed = Duration::ZERO;

        loop {
            // Check cancel
            if self.is_cancelled() || cancel_flag.load(Ordering::SeqCst) {
                tracing::info!("Tool {} cancelled", call.name);
                cancel_flag.store(true, Ordering::SeqCst);
                execute_task.abort();

                // Call cancel callback if set
                if let Some(cb) = &ctx.cancel_callback {
                    let pid = *ctx.pid.lock().unwrap();
                    if let Some(p) = pid {
                        cb(p);
                    }
                }

                return Err(ToolError::Cancelled);
            }

            // Check switch_to_background (async mode)
            if switch_to_background_flag.load(Ordering::SeqCst) {
                tracing::info!("Tool {} switched to background (async mode)", call.name);
                // Don't abort the task - let it continue in background
                // Return special error to signal agentic_loop to continue
                return Err(ToolError::SwitchedToBackground(tool_context_id));
            }

            // Check completion
            if execute_task.is_finished() {
                tracing::info!("Tool {} is_finished=true", call.name);
                match execute_task.await {
                    Ok(()) => {
                        // Check result/error from context
                        let result = ctx.result.lock().unwrap().clone();
                        let error = ctx.error.lock().unwrap().clone();

                        tracing::info!(
                            "Tool {} completed: result={:?}, error={:?}",
                            call.name,
                            result,
                            error
                        );

                        if let Some(e) = error {
                            return Err(ToolError::ExecutionFailed(e));
                        }

                        if let Some(r) = result {
                            return Ok(ToolOutput::success(r, start.elapsed()));
                        }

                        return Err(ToolError::ExecutionFailed(
                            "Tool completed without result".to_string(),
                        ));
                    }
                    Err(e) => {
                        if e.is_cancelled() {
                            return Err(ToolError::Cancelled);
                        }
                        return Err(ToolError::Panicked(e.to_string()));
                    }
                }
            }

            // Check timeout
            elapsed += check_interval;
            if elapsed >= timeout {
                tracing::warn!("Tool {} timed out", call.name);
                cancel_flag.store(true, Ordering::SeqCst);
                execute_task.abort();

                if let Some(cb) = &ctx.cancel_callback {
                    let pid = *ctx.pid.lock().unwrap();
                    if let Some(p) = pid {
                        cb(p);
                    }
                }

                return Err(ToolError::Timeout(timeout));
            }

            tokio::time::sleep(check_interval).await;
        }
    }

    // Event emission helpers
    fn emit_tool_call_started(
        &self,
        id: &str,
        name: &str,
        args: &serde_json::Value,
        ctx: &RunnerContext,
        tool_context_id: &str,
    ) {
        if let Some(callback) = &self.event_callback {
            callback(
                "tool_call_started",
                &serde_json::json!({
                    "tool_call_id": id,
                    "tool_name": name,
                    "arguments": args,
                    "run_id": ctx.run_id,
                    "agent_id": ctx.agent_id,
                    "task_id": ctx.task_id,
                    "tool_context_id": tool_context_id,
                })
                .to_string(),
            );
        }
    }

    fn emit_tool_call_completed(
        &self,
        id: &str,
        name: &str,
        result: &serde_json::Value,
        duration_ms: u64,
        ctx: &RunnerContext,
        tool_context_id: Option<&str>,
        status: &str,
    ) {
        if let Some(callback) = &self.event_callback {
            callback(
                "tool_call_completed",
                &serde_json::json!({
                    "tool_call_id": id,
                    "tool_name": name,
                    "result": result,
                    "duration_ms": duration_ms,
                    "run_id": ctx.run_id,
                    "agent_id": ctx.agent_id,
                    "task_id": ctx.task_id,
                    "status": status,
                    "tool_context_id": tool_context_id,
                })
                .to_string(),
            );
        }
    }

    fn emit_tool_call_failed(
        &self,
        id: &str,
        name: &str,
        error: String,
        ctx: &RunnerContext,
        tool_context_id: Option<&str>,
    ) {
        if let Some(callback) = &self.event_callback {
            callback(
                "tool_call_failed",
                &serde_json::json!({
                    "tool_call_id": id,
                    "tool_name": name,
                    "error": error,
                    "run_id": ctx.run_id,
                    "agent_id": ctx.agent_id,
                    "task_id": ctx.task_id,
                    "tool_context_id": tool_context_id,
                })
                .to_string(),
            );
        }
    }
}
