//! LLM streaming implementation for agentic loop.
//!
//! Handles streaming LLM responses with cancellation support.

use std::sync::Arc;
use std::time::Duration;

use artifacttrace_llm::{LlmResponse, LlmStreamChunk, ToolCallRequest, ToolDefinition};
use futures::StreamExt;
use tokio::time::timeout;

use super::types::AgenticLoop;
use crate::context::RunnerContext;
use crate::error::ExecutorError;

impl AgenticLoop {
    /// Call LLM with streaming and handle cancellation
    pub(super) async fn call_llm_streaming(
        &self,
        messages: &[artifacttrace_llm::ChatMessage],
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
}