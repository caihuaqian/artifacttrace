//! LLM streaming implementation for agentic loop.
//!
//! Handles streaming LLM responses with cancellation support.

use std::sync::Arc;
use std::time::Duration;

use artifacttrace_llm::{
    LlmResponse, LlmResponseContent, LlmStreamChunk, ToolCallRequest, ToolDefinition,
};
use futures::StreamExt;
use tokio::time::timeout;

use super::types::AgenticLoop;
use crate::context::RunnerContext;
use crate::error::ExecutorError;

fn finish_stream(
    text: String,
    mut calls: Vec<ToolCallRequest>,
    current: Option<ToolCallRequest>,
    done: Option<LlmResponse>,
) -> Result<LlmResponse, ExecutorError> {
    let Some(done) = done else {
        return Err(ExecutorError::ExecutionFailed(
            "LLM stream ended before the provider completion marker".into(),
        ));
    };
    if matches!(
        done.finish_reason.as_deref(),
        Some("length" | "content_filter")
    ) {
        return Err(ExecutorError::ExecutionFailed(format!(
            "LLM stream rejected incomplete response: finish_reason={}",
            done.finish_reason.as_deref().unwrap_or_default()
        )));
    }
    if let Some(call) = current {
        if !calls.iter().any(|value| value.id == call.id) {
            calls.push(call);
        }
    }
    let usage = done.token_usage.clone();
    if !calls.is_empty() {
        return Ok(match usage {
            Some(usage) => LlmResponse::tool_calls_with_token_usage(
                calls,
                (!text.is_empty()).then_some(text),
                usage,
            ),
            None => LlmResponse::tool_calls(calls, (!text.is_empty()).then_some(text)),
        });
    }
    if !text.is_empty() {
        return Ok(match usage {
            Some(usage) => LlmResponse::text_with_token_usage(text, usage),
            None => LlmResponse::text(text),
        });
    }
    if !matches!(&done.content, LlmResponseContent::Text(value) if value.is_empty()) {
        Ok(done)
    } else {
        Err(ExecutorError::EmptyResponse)
    }
}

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
        let _check_count_clone = Arc::clone(&check_count);

        match self.llm.respond_stream(messages, tool_defs).await {
            Ok(mut stream) => {
                let mut accumulated_text = String::new();
                let mut accumulated_tool_calls: Vec<ToolCallRequest> = Vec::new();
                let mut current_tool_id = String::new();
                let mut current_tool_name = String::new();
                let mut current_tool_args = String::new();

                loop {
                    if self.is_cancelled() {
                        tracing::info!("[STREAM-LOOP] Run cancelled during streaming! Emitting run_cancelled event");
                        self.emit_event(
                            "model_call_failed",
                            &serde_json::json!({
                                "run_id": ctx.run_id,
                                "agent_id": ctx.agent_id,
                                "step_id": step_id,
                                "model_call_id": model_call_id,
                                "model_name": self.llm.model_name(),
                                "error": "Cancelled by user"
                            })
                            .to_string(),
                        );

                        return Err(ExecutorError::ExecutionFailed("Cancelled".to_string()));
                    }

                    match timeout(cancellation_check_interval, stream.next()).await {
                        Ok(Some(chunk)) => {
                            match chunk {
                                LlmStreamChunk::TextDelta(delta) => {
                                    accumulated_text.push_str(&delta);
                                    self.emit_event(
                                        "model_call_chunk",
                                        &serde_json::json!({
                                            "run_id": ctx.run_id,
                                            "content": delta
                                        })
                                        .to_string(),
                                    );
                                }
                                LlmStreamChunk::ToolCallDelta {
                                    id,
                                    name,
                                    arguments_delta,
                                } => {
                                    // Tool call id management:
                                    // - LLM returns an id (like "functions.write_file:2") for the first delta of each tool
                                    // - Subsequent deltas have empty id (continuation)
                                    // - We generate a UUID for each new tool call to ensure uniqueness
                                    // - Map LLM's id to our UUID for tracking continuation deltas

                                    if !id.is_empty() {
                                        // LLM sent a new id - this is either a new tool call or the first delta
                                        // Generate a new UUID for this tool call
                                        let new_uuid = uuid::Uuid::new_v4().to_string();

                                        // Save the previous tool call if exists
                                        if !current_tool_id.is_empty()
                                            && !current_tool_name.is_empty()
                                        {
                                            let args: serde_json::Value =
                                                serde_json::from_str(&current_tool_args)
                                                    .unwrap_or(serde_json::Value::Null);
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

                                    if !name.is_empty() {
                                        current_tool_name = name.clone();
                                    }
                                    current_tool_args.push_str(&arguments_delta);

                                    // Emit tool_call_chunk event for frontend progress display
                                    // Use UUID as tool_call_id for uniqueness
                                    let effective_tool_id = if current_tool_id.is_empty() {
                                        // Fallback: generate a UUID based on tool name (shouldn't happen normally)
                                        format!("tool-{}", current_tool_name)
                                    } else {
                                        current_tool_id.clone()
                                    };
                                    self.emit_event(
                                        "tool_call_chunk",
                                        &serde_json::json!({
                                            "run_id": ctx.run_id,
                                            "tool_call_id": effective_tool_id,
                                            "tool_name": current_tool_name,
                                            "arguments_delta": arguments_delta,
                                            "arguments_length": current_tool_args.len()
                                        })
                                        .to_string(),
                                    );
                                }
                                LlmStreamChunk::Done { response } => {
                                    let current =
                                        (!current_tool_id.is_empty()).then(|| ToolCallRequest {
                                            id: current_tool_id.clone(),
                                            name: current_tool_name.clone(),
                                            arguments: serde_json::from_str(&current_tool_args)
                                                .unwrap_or(serde_json::Value::Null),
                                        });
                                    return finish_stream(
                                        accumulated_text,
                                        accumulated_tool_calls,
                                        current,
                                        Some(response),
                                    );
                                }
                                LlmStreamChunk::Error(e) => {
                                    return Err(ExecutorError::ExecutionFailed(format!(
                                        "LLM stream error: {}",
                                        e
                                    )));
                                }
                            }
                        }
                        Ok(None) => {
                            let current = (!current_tool_id.is_empty()).then(|| ToolCallRequest {
                                id: current_tool_id,
                                name: current_tool_name,
                                arguments: serde_json::from_str(&current_tool_args)
                                    .unwrap_or(serde_json::Value::Null),
                            });
                            return finish_stream(
                                accumulated_text,
                                accumulated_tool_calls,
                                current,
                                None,
                            );
                        }
                        Err(_) => {
                            continue;
                        }
                    }
                }
            }
            Err(e) => {
                tracing::error!("[STREAM-LOOP] LLM respond_stream failed: {}", e);
                self.emit_event(
                    "model_call_failed",
                    &serde_json::json!({
                        "run_id": ctx.run_id,
                        "agent_id": ctx.agent_id,
                        "step_id": step_id,
                        "model_call_id": model_call_id,
                        "model_name": self.llm.model_name(),
                        "error": e.to_string()
                    })
                    .to_string(),
                );
                Err(ExecutorError::ExecutionFailed(e.to_string()))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call() -> ToolCallRequest {
        ToolCallRequest {
            id: "call-1".into(),
            name: "read_file".into(),
            arguments: serde_json::json!({"path":"papers/P01.txt"}),
        }
    }

    #[test]
    fn empty_stream_is_rejected_as_incomplete() {
        assert!(matches!(
            finish_stream(String::new(), vec![], None, None),
            Err(ExecutorError::ExecutionFailed(message))
                if message.contains("completion marker")
        ));
    }

    #[test]
    fn text_eof_is_rejected_as_incomplete() {
        assert!(matches!(
            finish_stream("partial".into(), vec![], None, None),
            Err(ExecutorError::ExecutionFailed(message))
                if message.contains("completion marker")
        ));
    }

    #[test]
    fn rejected_finish_reason_does_not_return_partial_text() {
        let mut response = LlmResponse::text(String::new());
        response.finish_reason = Some("length".into());
        assert!(matches!(
            finish_stream("partial".into(), vec![], None, Some(response)),
            Err(ExecutorError::ExecutionFailed(message))
                if message.contains("finish_reason=length")
        ));
    }

    #[test]
    fn tool_done_flushes_current_call() {
        assert!(finish_stream(
            String::new(),
            vec![],
            Some(call()),
            Some(LlmResponse::text(String::new()))
        )
        .unwrap()
        .as_tool_calls()
        .is_some());
    }

    #[test]
    fn tool_eof_is_rejected_as_incomplete() {
        assert!(matches!(
            finish_stream(String::new(), vec![], Some(call()), None),
            Err(ExecutorError::ExecutionFailed(message))
                if message.contains("completion marker")
        ));
    }
}
