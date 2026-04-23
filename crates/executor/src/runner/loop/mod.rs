//! Agentic loop - Core execution engine.
//!
//! Implements the core LLM call → Parse response → Tool calls? Execute and loop : Return text
//! Based on IronClaw's agentic_loop.rs design.

mod tool_execution;
mod types;

pub use types::*;

use std::time::Duration;
use std::sync::Arc;

use artifacttrace_core::DpmlDataRef;
use artifacttrace_llm::{ChatMessage, LlmResponse, LlmResponseContent, LlmStreamChunk, ToolCallRequest, ToolDefinition};
use futures::StreamExt;
use tokio::time::timeout;

use super::context::RunnerContext;
use crate::error::ExecutorError;

impl AgenticLoop {
    /// Run the agentic loop with pre-built messages (5-layer architecture).
    ///
    /// This is the primary entry point for the new 5-layer prompt architecture.
    /// Messages should be built using `PromptBuilder.build_all_layers()`.
    ///
    /// The messages should include all 5 layers:
    /// - Layer 1: Identity (AGENTS.md + TOOLS.md) - system message
    /// - Layer 2: History Summary - system message (optional)
    /// - Layer 3: Recent History - assistant/user messages
    /// - Layer 4: Current Environment - system message
    /// - Layer 5: User's Question - user message
    ///
    /// # Arguments
    /// * `messages` - Pre-built messages array (Layer 1-5 from PromptBuilder)
    /// * `ctx` - Runner context with task/agent info
    pub async fn run_with_messages(
        &self,
        messages: Vec<ChatMessage>,
        ctx: &RunnerContext,
    ) -> Result<LoopExecutionSummary, ExecutorError> {
        let mut messages = messages;
        let mut tool_steps: Vec<ToolStep> = Vec::new();
        let mut total_input_tokens: u64 = 0;
        let mut total_output_tokens: u64 = 0;
        let mut available_inputs: Vec<DpmlDataRef> = Vec::new();

        // Extract user message for input reference
        let user_message: String = messages.last()
            .and_then(|m| m.content.as_ref())
            .map(|c| c.chars().take(self.config.max_content_trunc).collect())
            .unwrap_or_default();

        for iteration in 1..=self.config.max_iterations {
            let step_id = format!("step_{}", iteration);
            tracing::info!("=== Loop Iteration {} ===", iteration);

            tracing::info!("[ITERATION-START] Checking cancelled flag before iteration {}", iteration);
            if self.is_cancelled() {
                tracing::info!("[ITERATION-START] Run cancelled at start of iteration {}, emitting run_cancelled event", iteration);
                self.emit_event("run_cancelled", &serde_json::json!({
                    "run_id": ctx.run_id,
                    "agent_id": ctx.agent_id,
                    "step_id": step_id,
                    "iteration": iteration
                }).to_string());

                return Ok(LoopExecutionSummary::stopped(tool_steps, iteration)
                    .with_tokens(total_input_tokens, total_output_tokens));
            }

            let tool_defs = self.tools.filtered_definitions(&ctx.tool_permissions).await;
            tracing::info!("ModelCall: {} tools available", tool_defs.len());

            let model_call_id = format!("model_{}", iteration);
            let mut model_inputs: Vec<DpmlDataRef> = available_inputs.clone();

            // Add input reference based on run_mode (caller info)
            let input_ref = match ctx.run_mode.as_deref() {
                Some("delegate") | Some("return") => {
                    // Agent call from another agent via callagent
                    DpmlDataRef::agent_request(&ctx.run_id, ctx.caller_agent_id.as_deref())
                        .with_content(&user_message, self.config.max_content_trunc)
                }
                _ => {
                    // Direct user input
                    DpmlDataRef::user_input(&ctx.run_id)
                        .with_content(&user_message, self.config.max_content_trunc)
                }
            };
            model_inputs.push(input_ref);

            self.emit_event("model_call_started", &serde_json::json!({
                "run_id": ctx.run_id,
                "agent_id": ctx.agent_id,
                "step_id": step_id,
                "model_call_id": model_call_id,
                "model_name": self.llm.model_name(),
                "inputs": model_inputs.iter().map(|i| {
                    let mut json = serde_json::json!({
                        "data_type": i.data_type,
                        "data_id": i.data_id,
                        "ref_type": i.ref_type
                    });
                    if let Some(ref content) = i.content {
                        json["content"] = serde_json::Value::String(content.clone());
                    }
                    if let Some(ref snapshot) = i.snapshot {
                        json["snapshot"] = serde_json::Value::String(snapshot.clone());
                    }
                    if let Some(size) = i.size {
                        json["size"] = serde_json::Value::Number(size.into());
                    }
                    // Add caller_agent_id for agent_request type inputs
                    if i.data_type == artifacttrace_core::DataType::AgentRequest {
                        if let Some(ref caller_id) = ctx.caller_agent_id {
                            json["caller_agent_id"] = serde_json::Value::String(caller_id.clone());
                        }
                    }
                    json
                }).collect::<Vec<_>>()
            }).to_string());

            tracing::info!("Calling LLM...");
            let llm_start = std::time::Instant::now();

            let response = self.call_llm_streaming(&messages, &tool_defs, &step_id, &model_call_id, ctx).await?;

            let llm_duration_ms = llm_start.elapsed().as_millis() as u64;
            let token_usage_json = response.token_usage.as_ref().map(|u| serde_json::json!({"input": u.input, "output": u.output}));

            if let Some(ref usage) = response.token_usage {
                total_input_tokens += usage.input as u64;
                total_output_tokens += usage.output as u64;
            }

            match response.content {
                LlmResponseContent::Text(text) => {
                    tracing::info!("=== LLM Response (Text) ===");
                    tracing::info!("Content length: {} chars", text.chars().count());

                    self.emit_event("model_call_completed", &serde_json::json!({
                        "run_id": ctx.run_id,
                        "agent_id": ctx.agent_id,
                        "step_id": step_id,
                        "model_call_id": model_call_id,
                        "model_name": self.llm.model_name(),
                        "content": text,
                        "response_type": "text",
                        "duration_ms": llm_duration_ms,
                        "token_usage": token_usage_json
                    }).to_string());

                    return Ok(LoopExecutionSummary::response(text, tool_steps, iteration)
                        .with_tokens(total_input_tokens, total_output_tokens));
                }
                LlmResponseContent::ToolCalls { calls, content } => {
                    tracing::info!("=== LLM Response (Tool Calls) ===");
                    tracing::info!("Tool calls count: {}", calls.len());

                    self.emit_event("model_call_completed", &serde_json::json!({
                        "run_id": ctx.run_id,
                        "agent_id": ctx.agent_id,
                        "step_id": step_id,
                        "model_call_id": model_call_id,
                        "model_name": self.llm.model_name(),
                        "content": content,
                        "response_type": "tool_calls",
                        "tool_calls": calls.iter().map(|c| serde_json::json!({"id": c.id, "name": c.name, "arguments": c.arguments})).collect::<Vec<_>>(),
                        "duration_ms": llm_duration_ms,
                        "token_usage": token_usage_json
                    }).to_string());

                    messages.push(ChatMessage::assistant_with_tool_calls(content.as_deref().unwrap_or(""), calls.clone()));

                    tracing::info!("Executing tool calls...");
                    let results = self.execute_tool_calls_with_trace(&calls, ctx, &step_id).await;

                    available_inputs.clear();

                    for result in &results {
                        let content = match &result.result {
                            Ok(output) => serde_json::to_string(&output.result).unwrap_or_else(|_| output.result.to_string()),
                            Err(e) => format!("Error: {}", e),
                        };

                        // Persist-to-disk for large tool results (Claude Code pattern)
                        let content_for_messages = persist_or_inline_tool_result(
                            &content,
                            &result.id,
                            ctx.run_dir.as_ref(),
                            self.config.tool_result_warn_threshold,
                            self.config.tool_result_persist_threshold,
                        );
                        messages.push(ChatMessage::tool_result(&result.id, &result.name, content_for_messages));

                        tool_steps.push(ToolStep::new(
                            result.id.clone(),
                            result.name.clone(),
                            result.arguments.clone(),
                            content.clone(),
                        ));

                        available_inputs.push(DpmlDataRef::tool_output(&result.id).with_content(&content, self.config.max_content_trunc));

                        for file in &result.input_files {
                            available_inputs.push(DpmlDataRef::file_read(file));
                        }
                    }
                }
            }

            tracing::info!("=== Iteration {} Complete ===", iteration);
        }

        Ok(LoopExecutionSummary::max_iterations(tool_steps, self.config.max_iterations)
            .with_tokens(total_input_tokens, total_output_tokens))
    }

    /// Run the agentic loop with history messages (legacy API).
    ///
    /// This method builds messages internally using the old single-system-prompt approach.
    /// For new code, prefer `run_with_messages()` with `PromptBuilder.build_all_layers()`.
    pub async fn run_with_history(
        &self,
        system_prompt: &str,
        user_message: &str,
        history_messages: Vec<ChatMessage>,
        ctx: &RunnerContext,
    ) -> Result<LoopExecutionSummary, ExecutorError> {
        let mut messages = vec![ChatMessage::system(system_prompt)];

        for msg in history_messages {
            messages.push(msg);
        }

        let call_source = ctx.infer_call_source();
        let last_message = match call_source {
            "agent_call" => {
                let caller = ctx.caller_agent_id.as_deref().unwrap_or("unknown");
                ChatMessage::user(&format!("来自 [{}] 智能体的请求：\n{}", caller, user_message))
            },
            "return_run" => {
                let caller = ctx.caller_agent_id.as_deref().unwrap_or("unknown");
                ChatMessage::user(&format!("来自 [{}] 智能体的执行结果：\n{}", caller, user_message))
            },
            _ => ChatMessage::user(user_message),
        };
        messages.push(last_message);

        let mut tool_steps: Vec<ToolStep> = Vec::new();
        let mut total_input_tokens: u64 = 0;
        let mut total_output_tokens: u64 = 0;
        let mut available_inputs: Vec<DpmlDataRef> = Vec::new();

        for iteration in 1..=self.config.max_iterations {
            let step_id = format!("step_{}", iteration);
            tracing::info!("=== Loop Iteration {} ===", iteration);

            if self.is_cancelled() {
                tracing::info!("Run cancelled at start of iteration {}", iteration);
                self.emit_event("run_cancelled", &serde_json::json!({
                    "run_id": ctx.run_id,
                    "agent_id": ctx.agent_id,
                    "step_id": step_id,
                    "iteration": iteration
                }).to_string());

                return Ok(LoopExecutionSummary::stopped(tool_steps, iteration)
                    .with_tokens(total_input_tokens, total_output_tokens));
            }

            let tool_defs = self.tools.filtered_definitions(&ctx.tool_permissions).await;
            tracing::info!("ModelCall: {} tools available", tool_defs.len());

            let model_call_id = format!("model_{}", iteration);
            let mut model_inputs: Vec<DpmlDataRef> = available_inputs.clone();

            let input_ref = match call_source {
                "agent_request" => {
                    // Agent call from another agent via callagent
                    DpmlDataRef::agent_request(&ctx.run_id, ctx.caller_agent_id.as_deref())
                        .with_content(user_message, self.config.max_content_trunc)
                },
                "agent_result" => {
                    // Return from delegated agent
                    DpmlDataRef {
                        data_type: artifacttrace_core::DataType::AgentResult,
                        data_id: ctx.run_id.clone(),
                        ref_type: artifacttrace_core::RefType::PromptInjection,
                        snapshot: None,
                        size: None,
                        content: Some(user_message.chars().take(self.config.max_content_trunc).collect()),
                        caller_agent_id: None,
                    }
                },
                _ => DpmlDataRef::user_input("user_message").with_content(user_message, self.config.max_content_trunc),
            };
            model_inputs.push(input_ref);

            self.emit_event("model_call_started", &serde_json::json!({
                "run_id": ctx.run_id,
                "agent_id": ctx.agent_id,
                "step_id": step_id,
                "model_call_id": model_call_id,
                "model_name": self.llm.model_name(),
                "inputs": model_inputs.iter().map(|i| {
                    let mut json = serde_json::json!({
                        "data_type": i.data_type,
                        "data_id": i.data_id,
                        "ref_type": i.ref_type
                    });
                    if let Some(ref content) = i.content {
                        json["content"] = serde_json::Value::String(content.clone());
                    }
                    if let Some(ref snapshot) = i.snapshot {
                        json["snapshot"] = serde_json::Value::String(snapshot.clone());
                    }
                    if let Some(size) = i.size {
                        json["size"] = serde_json::Value::Number(size.into());
                    }
                    // Add caller_agent_id for agent_request type inputs
                    if i.data_type == artifacttrace_core::DataType::AgentRequest {
                        if let Some(ref caller_id) = ctx.caller_agent_id {
                            json["caller_agent_id"] = serde_json::Value::String(caller_id.clone());
                        }
                    }
                    json
                }).collect::<Vec<_>>()
            }).to_string());

            tracing::info!("Calling LLM...");
            let llm_start = std::time::Instant::now();

            let response = self.call_llm_streaming(&messages, &tool_defs, &step_id, &model_call_id, ctx).await?;

            let llm_duration_ms = llm_start.elapsed().as_millis() as u64;
            let token_usage_json = response.token_usage.as_ref().map(|u| serde_json::json!({"input": u.input, "output": u.output}));

            if let Some(ref usage) = response.token_usage {
                total_input_tokens += usage.input as u64;
                total_output_tokens += usage.output as u64;
            }

            match response.content {
                LlmResponseContent::Text(text) => {
                    tracing::info!("=== LLM Response (Text) ===");
                    tracing::info!("Content length: {} chars", text.chars().count());

                    self.emit_event("model_call_completed", &serde_json::json!({
                        "run_id": ctx.run_id,
                        "agent_id": ctx.agent_id,
                        "step_id": step_id,
                        "model_call_id": model_call_id,
                        "model_name": self.llm.model_name(),
                        "content": text,
                        "response_type": "text",
                        "duration_ms": llm_duration_ms,
                        "token_usage": token_usage_json
                    }).to_string());

                    return Ok(LoopExecutionSummary::response(text, tool_steps, iteration)
                        .with_tokens(total_input_tokens, total_output_tokens));
                }
                LlmResponseContent::ToolCalls { calls, content } => {
                    tracing::info!("=== LLM Response (Tool Calls) ===");
                    tracing::info!("Tool calls count: {}", calls.len());

                    self.emit_event("model_call_completed", &serde_json::json!({
                        "run_id": ctx.run_id,
                        "agent_id": ctx.agent_id,
                        "step_id": step_id,
                        "model_call_id": model_call_id,
                        "model_name": self.llm.model_name(),
                        "content": content,
                        "response_type": "tool_calls",
                        "tool_calls": calls.iter().map(|c| serde_json::json!({"id": c.id, "name": c.name, "arguments": c.arguments})).collect::<Vec<_>>(),
                        "duration_ms": llm_duration_ms,
                        "token_usage": token_usage_json
                    }).to_string());

                    messages.push(ChatMessage::assistant_with_tool_calls(content.as_deref().unwrap_or(""), calls.clone()));

                    tracing::info!("Executing tool calls...");
                    let results = self.execute_tool_calls_with_trace(&calls, ctx, &step_id).await;

                    available_inputs.clear();

                    for result in &results {
                        let content = match &result.result {
                            Ok(output) => serde_json::to_string(&output.result).unwrap_or_else(|_| output.result.to_string()),
                            Err(e) => format!("Error: {}", e),
                        };

                        // Persist-to-disk for large tool results (Claude Code pattern)
                        let content_for_messages = persist_or_inline_tool_result(
                            &content,
                            &result.id,
                            ctx.run_dir.as_ref(),
                            self.config.tool_result_warn_threshold,
                            self.config.tool_result_persist_threshold,
                        );
                        messages.push(ChatMessage::tool_result(&result.id, &result.name, content_for_messages));

                        tool_steps.push(ToolStep::new(
                            result.id.clone(),
                            result.name.clone(),
                            result.arguments.clone(),
                            content.clone(),
                        ));

                        available_inputs.push(DpmlDataRef::tool_output(&result.id).with_content(&content, self.config.max_content_trunc));

                        for file in &result.input_files {
                            available_inputs.push(DpmlDataRef::file_read(file));
                        }
                    }
                }
            }

            tracing::info!("=== Iteration {} Complete ===", iteration);
        }

        Ok(LoopExecutionSummary::max_iterations(tool_steps, self.config.max_iterations)
            .with_tokens(total_input_tokens, total_output_tokens))
    }

    /// Call LLM with streaming and handle cancellation
    async fn call_llm_streaming(
        &self,
        messages: &[ChatMessage],
        tool_defs: &[ToolDefinition],
        step_id: &str,
        model_call_id: &str,
        ctx: &RunnerContext,
    ) -> Result<LlmResponse, ExecutorError> {
        let cancellation_check_interval = Duration::from_millis(100);
        let check_count = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let check_count_clone = Arc::clone(&check_count);

        match self.llm.respond_stream(messages, tool_defs).await {
            Ok(mut stream) => {
                let mut accumulated_text = String::new();
                let mut accumulated_tool_calls: Vec<ToolCallRequest> = Vec::new();
                let mut current_tool_id = String::new();
                let mut current_tool_name = String::new();
                let mut current_tool_args = String::new();

                loop {
                    let count = check_count_clone.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    if count % 10 == 0 {  // 每 1 秒打印一次
                        tracing::info!("[STREAM-LOOP] Iteration {}, checking cancelled flag...", count);
                    }
                    if self.is_cancelled() {
                        tracing::info!("[STREAM-LOOP] Run cancelled during streaming! Emitting run_cancelled event");
                        self.emit_event("model_call_failed", &serde_json::json!({
                            "run_id": ctx.run_id,
                            "agent_id": ctx.agent_id,
                            "step_id": step_id,
                            "model_call_id": model_call_id,
                            "model_name": self.llm.model_name(),
                            "error": "Cancelled by user"
                        }).to_string());

                        return Err(ExecutorError::ExecutionFailed("Cancelled".to_string()));
                    }

                    match timeout(cancellation_check_interval, stream.next()).await {
                        Ok(Some(chunk)) => {
                            tracing::debug!("[STREAM-LOOP] Got chunk within timeout");
                            match chunk {
                                LlmStreamChunk::TextDelta(delta) => {
                                    accumulated_text.push_str(&delta);
                                    self.emit_event("model_call_chunk", &serde_json::json!({
                                        "run_id": ctx.run_id,
                                        "content": delta
                                    }).to_string());
                                }
                                LlmStreamChunk::ToolCallDelta { id, name, arguments_delta } => {
                                    // Tool call id management:
                                    // - LLM returns an id (like "functions.write_file:2") for the first delta of each tool
                                    // - Subsequent deltas have empty id (continuation)
                                    // - We generate a UUID for each new tool call to ensure uniqueness
                                    // - Map LLM's id to our UUID for tracking continuation deltas

                                    if !id.is_empty() {
                                        // LLM sent a new id - this is either a new tool call or the first delta
                                        // Generate a new UUID for this tool call
                                        let new_uuid = uuid::Uuid::new_v4().to_string();
                                        tracing::debug!("New tool call started: llm_id={}, uuid={}", id, new_uuid);

                                        // Save the previous tool call if exists
                                        if !current_tool_id.is_empty() && !current_tool_name.is_empty() {
                                            let args: serde_json::Value =
                                                serde_json::from_str(&current_tool_args).unwrap_or(serde_json::Value::Null);
                                            accumulated_tool_calls.push(ToolCallRequest {
                                                id: current_tool_id.clone(),
                                                name: current_tool_name.clone(),
                                                arguments: args,
                                            });
                                        }

                                        // Start new tool call with UUID
                                        current_tool_id = new_uuid;
                                        current_tool_name = String::new();
                                        current_tool_args = String::new();
                                    }
                                    // If id is empty, this is a continuation of current_tool_id

                                    if !name.is_empty() { current_tool_name = name.clone(); }
                                    current_tool_args.push_str(&arguments_delta);

                                    // Emit tool_call_chunk event for frontend progress display
                                    // Use UUID as tool_call_id for uniqueness
                                    let effective_tool_id = if current_tool_id.is_empty() {
                                        // Fallback: generate a UUID based on tool name (shouldn't happen normally)
                                        format!("tool-{}", current_tool_name)
                                    } else {
                                        current_tool_id.clone()
                                    };
                                    self.emit_event("tool_call_chunk", &serde_json::json!({
                                        "run_id": ctx.run_id,
                                        "tool_call_id": effective_tool_id,
                                        "tool_name": current_tool_name,
                                        "arguments_delta": arguments_delta,
                                        "arguments_length": current_tool_args.len()
                                    }).to_string());
                                }
                                LlmStreamChunk::Done { response } => {
                                    if !current_tool_id.is_empty() && !accumulated_tool_calls.iter().any(|t| t.id == current_tool_id) {
                                        let args: serde_json::Value =
                                            serde_json::from_str(&current_tool_args).unwrap_or(serde_json::Value::Null);
                                        accumulated_tool_calls.push(ToolCallRequest {
                                            id: current_tool_id.clone(),
                                            name: current_tool_name.clone(),
                                            arguments: args,
                                        });
                                    }

                                    let token_usage = response.token_usage.clone();

                                    if !accumulated_tool_calls.is_empty() {
                                        let mut resp = LlmResponse::tool_calls(accumulated_tool_calls.clone(),
                                            if accumulated_text.is_empty() { None } else { Some(accumulated_text.clone()) });
                                        if let Some(usage) = token_usage {
                                            resp = LlmResponse::tool_calls_with_usage(accumulated_tool_calls,
                                                if accumulated_text.is_empty() { None } else { Some(accumulated_text.clone()) },
                                                usage.input, usage.output);
                                        }
                                        return Ok(resp);
                                    } else if !accumulated_text.is_empty() {
                                        let mut resp = LlmResponse::text(accumulated_text.clone());
                                        if let Some(usage) = token_usage {
                                            resp = LlmResponse::text_with_usage(accumulated_text.clone(), usage.input, usage.output);
                                        }
                                        return Ok(resp);
                                    } else {
                                        return Ok(response);
                                    }
                                }
                                LlmStreamChunk::Error(e) => {
                                    return Err(ExecutorError::ExecutionFailed(format!("LLM stream error: {}", e)));
                                }
                            }
                        }
                        Ok(None) => {
                            tracing::info!("[STREAM-LOOP] Stream ended (None), returning accumulated response");
                            if !accumulated_tool_calls.is_empty() {
                                return Ok(LlmResponse::tool_calls(accumulated_tool_calls, if accumulated_text.is_empty() { None } else { Some(accumulated_text.clone()) }));
                            } else {
                                return Ok(LlmResponse::text(accumulated_text.clone()));
                            }
                        }
                        Err(_) => {
                            tracing::debug!("[STREAM-LOOP] stream.next() timed out after 100ms, continuing loop to check cancelled");
                            continue;
                        }
                    }
                }
            }
            Err(e) => {
                tracing::error!("[STREAM-LOOP] LLM respond_stream failed: {}", e);
                self.emit_event("model_call_failed", &serde_json::json!({
                    "run_id": ctx.run_id,
                    "agent_id": ctx.agent_id,
                    "step_id": step_id,
                    "model_call_id": model_call_id,
                    "model_name": self.llm.model_name(),
                    "error": e.to_string()
                }).to_string());
                Err(ExecutorError::ExecutionFailed(e.to_string()))
            }
        }
    }

    /// Run the agentic loop with pre-built messages (5-layer architecture).
    ///
    /// This method accepts messages that have already been constructed with proper
    /// layer separation using `PromptBuilder.build_all_layers()`.
    ///
    /// The messages should include all 5 layers:
    /// - Layer 1: Identity (AGENTS.md + TOOLS.md) - system message
    /// Run the agentic loop (without history).
    pub async fn run(
        &self,
        system_prompt: &str,
        user_message: &str,
        ctx: &RunnerContext,
    ) -> Result<LoopOutcome, ExecutorError> {
        let summary = self.run_with_history(system_prompt, user_message, Vec::new(), ctx).await?;
        Ok(summary.outcome)
    }
}

/// Handle large tool results by persisting to disk when they exceed the threshold.
///
/// Following the Claude Code pattern:
/// - Below warn_threshold: inline as-is
/// - Between warn_threshold and persist_threshold: inline but log a warning
/// - Above persist_threshold: save full content to disk, return preview + file reference
///
/// Full content is always preserved in trace records regardless.
fn persist_or_inline_tool_result(
    content: &str,
    tool_call_id: &str,
    run_dir: Option<&std::path::PathBuf>,
    warn_threshold: usize,
    persist_threshold: usize,
) -> String {
    let content_len = content.len();

    // Small result: inline as-is
    if content_len <= warn_threshold {
        return content.to_string();
    }

    // Medium result: inline but warn
    if content_len <= persist_threshold {
        tracing::warn!(
            "Large tool result ({} chars) for tool_call {}. Consider using offset/limit for large files.",
            content_len, tool_call_id
        );
        return content.to_string();
    }

    // Large result: persist to disk + return preview with file reference
    tracing::info!(
        "Tool result ({} chars) exceeds persist threshold ({}). Saving to disk.",
        content_len, persist_threshold
    );

    // Try to persist to disk
    if let Some(run_dir) = run_dir {
        let output_dir = run_dir.join("tool_outputs");
        if let Err(e) = std::fs::create_dir_all(&output_dir) {
            tracing::warn!("Failed to create tool_outputs dir: {}. Falling back to truncation.", e);
            return truncate_fallback(content, persist_threshold);
        }

        let output_path = output_dir.join(format!("{}.txt", tool_call_id));
        if let Err(e) = std::fs::write(&output_path, content) {
            tracing::warn!("Failed to write tool output to disk: {}. Falling back to truncation.", e);
            return truncate_fallback(content, persist_threshold);
        }

        // Build preview (first ~50 lines)
        let preview_lines: Vec<&str> = content.lines().take(50).collect();
        let preview = preview_lines.join("\n");

        format!(
            "{}\n\n[Output too large ({} chars). Full content saved to: {}. Use read_file to access specific sections if needed.]",
            preview,
            content_len,
            output_path.display()
        )
    } else {
        // No run_dir available, fall back to truncation
        tracing::warn!("No run_dir available for persisting tool output. Falling back to truncation.");
        truncate_fallback(content, persist_threshold)
    }
}

/// Fallback truncation when persist-to-disk fails.
fn truncate_fallback(content: &str, max_len: usize) -> String {
    let truncated: String = content.chars().take(max_len).collect();
    format!(
        "{}...\n\n[Content truncated: {} chars total, showing first {}. Use offset/limit parameters to read specific sections.]",
        truncated,
        content.len(),
        truncated.len()
    )
}