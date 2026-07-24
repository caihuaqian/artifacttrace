//! OpenAI-compatible LLM Provider.
//!
//! Features:
//! - Robust error handling with detailed error types
//! - Token usage tracking
//! - Rate limit detection with retry-after parsing
//! - Request/response logging
//! - Streaming support

use async_trait::async_trait;
use futures::{stream, Stream, StreamExt};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::{
    ChatMessage, LlmError, LlmProvider, LlmResponse, LlmStreamChunk, ToolCallRequest,
    ToolDefinition,
};

/// OpenAI-compatible LLM Provider.
///
/// Works with OpenAI, Azure OpenAI, and compatible APIs (like Ollama, vLLM, etc.)
pub struct OpenAiProvider {
    client: Client,
    base_url: String,
    api_key: String,
    model: String,
    timeout: Duration,
    max_tokens: Option<u64>,
    reasoning_effort: Option<String>,
}

impl OpenAiProvider {
    /// Create a new OpenAI provider.
    /// Note: We don't use a total timeout for streaming - only connect timeout.
    /// The stream can run as long as needed as long as data keeps coming.
    pub fn new(base_url: String, api_key: String, model: String) -> Self {
        Self {
            client: Client::builder()
                // No total timeout - let streaming complete naturally
                // Only timeout on initial connection
                .connect_timeout(Duration::from_secs(30))
                .build()
                .unwrap_or_else(|_| Client::new()),
            base_url,
            api_key,
            model,
            timeout: Duration::from_secs(600), // Used for non-streaming only
            max_tokens: None,
            reasoning_effort: None,
        }
    }

    /// Create with custom timeout (for non-streaming requests).
    pub fn with_timeout(
        base_url: String,
        api_key: String,
        model: String,
        timeout_secs: u64,
    ) -> Self {
        let timeout = Duration::from_secs(timeout_secs);
        Self {
            client: Client::builder()
                .timeout(timeout)
                .connect_timeout(Duration::from_secs(30))
                .build()
                .unwrap_or_else(|_| Client::new()),
            base_url,
            api_key,
            model,
            timeout,
            max_tokens: None,
            reasoning_effort: None,
        }
    }

    /// Create with default OpenAI base URL.
    pub fn with_openai(api_key: String, model: String) -> Self {
        Self::new("https://api.openai.com/v1".to_string(), api_key, model)
    }

    /// Set an optional generation limit for streaming and non-streaming calls.
    /// `None` preserves the previous request shape.
    pub fn with_max_tokens(mut self, max_tokens: Option<u64>) -> Self {
        self.max_tokens = max_tokens;
        self
    }

    /// Set an optional reasoning effort accepted by compatible APIs.
    /// `None` preserves the previous request shape.
    pub fn with_reasoning_effort(mut self, reasoning_effort: Option<String>) -> Self {
        self.reasoning_effort = reasoning_effort;
        self
    }

    /// Build the request body.
    fn build_request(
        &self,
        messages: &[ChatMessage],
        tools: &[ToolDefinition],
        stream: bool,
    ) -> OpenAiRequest {
        let openai_messages: Vec<OpenAiMessage> =
            messages.iter().map(OpenAiMessage::from).collect();

        let tool_definitions = if tools.is_empty() {
            None
        } else {
            Some(
                tools
                    .iter()
                    .map(|t| OpenAiTool {
                        r#type: "function".to_string(),
                        function: OpenAiFunction {
                            name: t.name.clone(),
                            description: t.description.clone(),
                            parameters: t.parameters.clone(),
                        },
                    })
                    .collect(),
            )
        };

        OpenAiRequest {
            model: self.model.clone(),
            messages: openai_messages,
            tools: tool_definitions,
            tool_choice: if tools.is_empty() {
                None
            } else {
                Some("auto".to_string())
            },
            stream: if stream { Some(true) } else { None },
            stream_options: if stream {
                Some(OpenAiStreamOptions {
                    include_usage: true,
                })
            } else {
                None
            },
            max_tokens: self.max_tokens,
            reasoning: self
                .reasoning_effort
                .as_ref()
                .map(|effort| OpenAiReasoning {
                    effort: effort.clone(),
                }),
        }
    }

    /// Extract error message from response body.
    async fn extract_error_message(&self, response: reqwest::Response) -> String {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();

        // Try to parse as OpenAI error format
        if let Ok(error_response) = serde_json::from_str::<OpenAiErrorResponse>(&body) {
            return format!("{}: {}", status, error_response.error.message);
        }

        format!("{}: {}", status, body)
    }
}

#[async_trait]
impl LlmProvider for OpenAiProvider {
    async fn respond(
        &self,
        messages: &[ChatMessage],
        tools: &[ToolDefinition],
    ) -> crate::Result<LlmResponse> {
        let request = self.build_request(messages, tools, false);
        let url = format!("{}/chat/completions", self.base_url);

        let request_chars = serde_json::to_string(&request)
            .map(|value| value.chars().count())
            .unwrap_or_default();
        tracing::info!(model = %self.model, message_count = messages.len(), tool_count = tools.len(), request_chars, "LLM request");

        // Send request
        let response = self
            .client
            .post(&url)
            .header("Authorization", format!("Bearer {}", self.api_key))
            .header("Content-Type", "application/json")
            .json(&request)
            .send()
            .await
            .map_err(|e| {
                if e.is_timeout() {
                    LlmError::Timeout(self.timeout)
                } else if e.is_connect() {
                    LlmError::ExecutionFailed(format!("Connection failed: {}", e))
                } else {
                    LlmError::Http(e)
                }
            })?;

        // Handle non-success status
        let status = response.status();
        if !status.is_success() {
            let error_msg = self.extract_error_message(response).await;

            // Check for specific error types
            if status.as_u16() == 429 {
                // Rate limited
                tracing::warn!("Rate limited by provider");
                return Err(LlmError::RateLimited {
                    retry_after: Some(Duration::from_secs(60)), // Default retry after
                });
            }

            if status.as_u16() == 401 {
                return Err(LlmError::AuthFailed {
                    reason: "invalid API key".to_string(),
                });
            }

            if status.as_u16() == 403 {
                return Err(LlmError::AuthFailed {
                    reason: "permission denied".to_string(),
                });
            }

            if status.as_u16() == 404 {
                return Err(LlmError::ModelNotAvailable {
                    model: self.model.clone(),
                });
            }

            if status.as_u16() >= 500 {
                return Err(LlmError::ExecutionFailed(format!(
                    "Server error: {}",
                    error_msg
                )));
            }

            return Err(LlmError::ExecutionFailed(error_msg));
        }

        // Parse response
        let openai_response: OpenAiResponse =
            response
                .json()
                .await
                .map_err(|e| LlmError::InvalidResponse {
                    reason: format!("Failed to parse response: {}", e),
                })?;

        let usage = openai_response.usage;
        if usage.is_none() {
            tracing::warn!(model = %self.model, "OpenAI API response has no usage field");
        }

        // Parse response
        let choice = openai_response
            .choices
            .first()
            .ok_or(LlmError::EmptyResponse)?;

        tracing::info!(
            model = %self.model,
            response_chars = choice.message.content.as_deref().map(str::chars).map(Iterator::count).unwrap_or_default(),
            input_tokens = usage.as_ref().map(|value| value.prompt_tokens),
            output_tokens = usage.as_ref().map(|value| value.completion_tokens),
            finish_reason = choice.finish_reason.as_deref(),
            "LLM response"
        );

        let token_usage = usage.map(|value| crate::TokenUsage {
            input: value.prompt_tokens,
            output: value.completion_tokens,
            reasoning: value
                .completion_tokens_details
                .and_then(|details| details.reasoning_tokens),
        });
        // Check for tool calls
        if let Some(tool_calls) = &choice.message.tool_calls {
            let calls: Vec<ToolCallRequest> = tool_calls
                .iter()
                .map(|tc| {
                    let args: serde_json::Value = serde_json::from_str(&tc.function.arguments)
                        .unwrap_or(serde_json::Value::Null);
                    ToolCallRequest {
                        id: tc.id.clone(),
                        name: tc.function.name.clone(),
                        arguments: args,
                    }
                })
                .collect();

            Ok(LlmResponse {
                content: crate::LlmResponseContent::ToolCalls {
                    calls,
                    content: choice.message.content.clone(),
                },
                token_usage,
                finish_reason: choice.finish_reason.clone(),
            })
        } else {
            Ok(LlmResponse {
                content: crate::LlmResponseContent::Text(
                    choice.message.content.clone().unwrap_or_default(),
                ),
                token_usage,
                finish_reason: choice.finish_reason.clone(),
            })
        }
    }

    async fn respond_stream(
        &self,
        messages: &[ChatMessage],
        tools: &[ToolDefinition],
    ) -> crate::Result<Pin<Box<dyn Stream<Item = LlmStreamChunk> + Send>>> {
        let request = self.build_request(messages, tools, true);
        let url = format!("{}/chat/completions", self.base_url);

        tracing::info!("=== LLM Streaming Request ===");
        tracing::info!("URL: {}", url);
        tracing::info!("Model: {}", self.model);
        tracing::info!("Messages count: {}", messages.len());
        tracing::info!("Tools count: {}", tools.len());

        let request_chars = serde_json::to_string(&request)
            .map(|value| value.chars().count())
            .unwrap_or_default();
        tracing::info!(model = %self.model, request_chars, "LLM streaming request");

        // Send request
        let response = self
            .client
            .post(&url)
            .header("Authorization", format!("Bearer {}", self.api_key))
            .header("Content-Type", "application/json")
            .json(&request)
            .send()
            .await
            .map_err(|e| {
                if e.is_timeout() {
                    LlmError::Timeout(self.timeout)
                } else if e.is_connect() {
                    LlmError::ExecutionFailed(format!("Connection failed: {}", e))
                } else {
                    LlmError::Http(e)
                }
            })?;

        // Handle non-success status
        let status = response.status();
        if !status.is_success() {
            let error_msg = self.extract_error_message(response).await;

            if status.as_u16() == 429 {
                return Err(LlmError::RateLimited {
                    retry_after: Some(Duration::from_secs(60)),
                });
            }

            if status.as_u16() == 401 {
                return Err(LlmError::AuthFailed {
                    reason: "invalid API key".to_string(),
                });
            }

            return Err(LlmError::ExecutionFailed(error_msg));
        }

        // Create a stream from the response body
        // SSE events may be split across multiple bytes chunks, so we need to buffer incomplete lines
        let sse_buffer = Arc::new(Mutex::new(String::new()));
        let usage_tracker = Arc::new(Mutex::new(None::<OpenAiUsage>));
        let finish_reason_tracker = Arc::new(Mutex::new(None::<String>));
        let completion_seen = Arc::new(Mutex::new(false));
        let completion_seen_in_stream = completion_seen.clone();
        let usage_tracker_in_stream = usage_tracker.clone();
        let finish_reason_tracker_in_stream = finish_reason_tracker.clone();
        let stream = response
            .bytes_stream()
            .map(move |chunk_result| {
                let sse_buffer = sse_buffer.clone();
                let usage_tracker = usage_tracker_in_stream.clone();
                let finish_reason_tracker = finish_reason_tracker_in_stream.clone();
                let completion_seen = completion_seen_in_stream.clone();
                let mut chunks: Vec<LlmStreamChunk> = Vec::new();

                match chunk_result {
                    Ok(bytes) => {
                        let text = String::from_utf8_lossy(&bytes);

                        tracing::trace!(bytes = bytes.len(), "received streaming response chunk");

                        // Add to buffer
                        {
                            let mut buffer = sse_buffer.lock().unwrap();
                            buffer.push_str(&text);
                        }

                        // Process complete lines from buffer
                        loop {
                            let line = {
                                let mut buffer = sse_buffer.lock().unwrap();
                                if let Some(newline_pos) = buffer.find('\n') {
                                    let line = buffer[..newline_pos].trim().to_string();
                                    buffer.drain(..=newline_pos);
                                    line
                                } else {
                                    break;
                                }
                            };

                            if line.is_empty() {
                                continue;
                            }

                            if let Some(json_str) = line.strip_prefix("data: ") {
                                if json_str == "[DONE]" {
                                    tracing::info!("SSE stream [DONE]");
                                    *completion_seen.lock().unwrap() = true;
                                    let usage = usage_tracker.lock().unwrap().clone();
                                    let finish_reason =
                                        finish_reason_tracker.lock().unwrap().clone();
                                    let response = LlmResponse {
                                        content: crate::LlmResponseContent::Text(String::new()),
                                        token_usage: usage.map(|value| crate::TokenUsage {
                                            input: value.prompt_tokens,
                                            output: value.completion_tokens,
                                            reasoning: value
                                                .completion_tokens_details
                                                .and_then(|details| details.reasoning_tokens),
                                        }),
                                        finish_reason,
                                    };
                                    chunks.push(LlmStreamChunk::Done { response });
                                    continue;
                                }

                                match serde_json::from_str::<OpenAiStreamResponse>(json_str) {
                                    Ok(chunk) => {
                                        // Track usage if present (comes in a separate chunk after finish_reason)
                                        if let Some(usage) = &chunk.usage {
                                            tracing::info!(
                                                "Stream usage received: prompt={}, completion={}",
                                                usage.prompt_tokens,
                                                usage.completion_tokens
                                            );
                                            let mut tracker = usage_tracker.lock().unwrap();
                                            *tracker = Some(usage.clone());
                                        }

                                        if let Some(choice) = chunk.choices.first() {
                                            // Handle content delta
                                            if let Some(delta) = &choice.delta {
                                                if let Some(content) = &delta.content {
                                                    if !content.is_empty() {
                                                        chunks.push(LlmStreamChunk::TextDelta(
                                                            content.clone(),
                                                        ));
                                                    }
                                                }

                                                // Handle tool call delta - emit ALL tool calls in this delta
                                                if let Some(tool_calls) = &delta.tool_calls {
                                                    for tc in tool_calls {
                                                        let id = tc.id.clone().unwrap_or_default();
                                                        let name = tc
                                                            .function
                                                            .name
                                                            .clone()
                                                            .unwrap_or_default();
                                                        let args_delta = tc
                                                            .function
                                                            .arguments
                                                            .clone()
                                                            .unwrap_or_default();
                                                        chunks.push(
                                                            LlmStreamChunk::ToolCallDelta {
                                                                id,
                                                                name,
                                                                arguments_delta: args_delta,
                                                            },
                                                        );
                                                    }
                                                }
                                            }

                                            // Preserve the provider finish reason; completion is
                                            // emitted only after the terminal marker so usage can
                                            // still arrive in a later SSE event.
                                            if let Some(finish_reason) = &choice.finish_reason {
                                                tracing::info!(
                                                    "Stream finish_reason: {}",
                                                    finish_reason
                                                );
                                                *finish_reason_tracker.lock().unwrap() =
                                                    Some(finish_reason.clone());
                                            }
                                        }
                                    }
                                    Err(e) => {
                                        tracing::warn!(length = json_str.len(), error = %e, "failed to parse SSE JSON");
                                    }
                                }
                            }
                        }
                    }
                    Err(e) => {
                        // Log more detailed error context
                        tracing::error!("Stream error: {}", e);
                        tracing::error!(
                            "Stream error is_timeout: {}, is_connect: {}, is_body: {}",
                            e.is_timeout(),
                            e.is_connect(),
                            e.is_body()
                        );
                        if e.is_body() {
                            tracing::error!("Stream body error: {:?}", e.to_string());
                        }
                        // Try to get more context from the error
                        if let Some(source) = std::error::Error::source(&e) {
                            tracing::error!("Stream error source: {}", source);
                            // Try to get the underlying source
                            if let Some(source2) = std::error::Error::source(source) {
                                tracing::error!("Stream error source2: {}", source2);
                            }
                        }
                        {
                            let buffer = sse_buffer.lock().unwrap();
                            tracing::error!(buffer_length = buffer.len(), "SSE buffer retained at error");
                        }
                        chunks.push(LlmStreamChunk::Error(e.to_string()));
                    }
                }

                stream::iter(chunks)
            })
            .flatten();
        let completion_seen_after_stream = completion_seen.clone();
        let usage_after_stream = usage_tracker.clone();
        let finish_reason_after_stream = finish_reason_tracker.clone();
        let terminal_check = stream::once(async move {
            if *completion_seen_after_stream.lock().unwrap() {
                return None;
            }
            let finish_reason = finish_reason_after_stream.lock().unwrap().clone();
            if finish_reason.is_none() {
                return Some(LlmStreamChunk::Error(
                    "OpenAI-compatible SSE stream ended before a completion marker".into(),
                ));
            }
            let token_usage =
                usage_after_stream
                    .lock()
                    .unwrap()
                    .clone()
                    .map(|value| crate::TokenUsage {
                        input: value.prompt_tokens,
                        output: value.completion_tokens,
                        reasoning: value
                            .completion_tokens_details
                            .and_then(|details| details.reasoning_tokens),
                    });
            Some(LlmStreamChunk::Done {
                response: LlmResponse {
                    content: crate::LlmResponseContent::Text(String::new()),
                    token_usage,
                    finish_reason,
                },
            })
        })
        .filter_map(|chunk| async move { chunk });
        let stream = stream.chain(terminal_check);

        Ok(Box::pin(stream))
    }

    fn model_name(&self) -> &str {
        &self.model
    }
}

// --- OpenAI API Types ---

#[derive(Debug, Serialize)]
struct OpenAiRequest {
    model: String,
    messages: Vec<OpenAiMessage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tools: Option<Vec<OpenAiTool>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tool_choice: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    stream: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    stream_options: Option<OpenAiStreamOptions>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_tokens: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reasoning: Option<OpenAiReasoning>,
}

#[derive(Debug, Serialize)]
struct OpenAiReasoning {
    effort: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn max_tokens_is_omitted_by_default() {
        let provider = OpenAiProvider::new("http://localhost".into(), "key".into(), "model".into());
        let request = provider.build_request(&[ChatMessage::user("hello")], &[], false);
        let json = serde_json::to_value(request).expect("serialize request");
        assert!(json.get("max_tokens").is_none());
        assert!(json.get("reasoning").is_none());
        assert!(json.get("enable_thinking").is_none());
    }

    #[test]
    fn max_tokens_is_included_without_overriding_thinking_defaults() {
        let provider = OpenAiProvider::new("http://localhost".into(), "key".into(), "model".into())
            .with_max_tokens(Some(32_768));
        let request = provider.build_request(&[ChatMessage::user("hello")], &[], true);
        let json = serde_json::to_value(request).expect("serialize request");
        assert_eq!(
            json.get("max_tokens").and_then(serde_json::Value::as_u64),
            Some(32_768)
        );
        assert!(json.get("reasoning").is_none());
        assert!(json.get("enable_thinking").is_none());
    }

    #[test]
    fn parses_optional_reasoning_token_usage() {
        let usage: OpenAiUsage = serde_json::from_value(serde_json::json!({
            "prompt_tokens": 10,
            "completion_tokens": 20,
            "total_tokens": 30,
            "completion_tokens_details": {"reasoning_tokens": 7}
        }))
        .expect("parse usage");
        assert_eq!(
            usage
                .completion_tokens_details
                .and_then(|details| details.reasoning_tokens),
            Some(7)
        );
        let old_usage: OpenAiUsage = serde_json::from_value(serde_json::json!({
            "prompt_tokens": 10,
            "completion_tokens": 20,
            "total_tokens": 30
        }))
        .expect("parse old usage");
        assert!(old_usage.completion_tokens_details.is_none());
    }

    #[test]
    fn reasoning_effort_is_nested_when_configured() {
        let provider = OpenAiProvider::new("http://localhost".into(), "key".into(), "model".into())
            .with_reasoning_effort(Some("low".into()));
        let request = provider.build_request(&[ChatMessage::user("hello")], &[], false);
        let json = serde_json::to_value(request).expect("serialize request");
        assert_eq!(json["reasoning"]["effort"], "low");
    }
}

#[derive(Debug, Serialize)]
struct OpenAiStreamOptions {
    include_usage: bool,
}

#[derive(Debug, Serialize)]
struct OpenAiMessage {
    role: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tool_calls: Option<Vec<OpenAiToolCallForMessage>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tool_call_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
}

/// Tool call in an assistant message (for serialization)
#[derive(Debug, Serialize)]
struct OpenAiToolCallForMessage {
    id: String,
    r#type: String,
    function: OpenAiToolCallFunctionForMessage,
}

#[derive(Debug, Serialize)]
struct OpenAiToolCallFunctionForMessage {
    name: String,
    arguments: String, // JSON string
}

impl From<&crate::ToolCallRequest> for OpenAiToolCallForMessage {
    fn from(tc: &crate::ToolCallRequest) -> Self {
        Self {
            id: tc.id.clone(),
            r#type: "function".to_string(),
            function: OpenAiToolCallFunctionForMessage {
                name: tc.name.clone(),
                arguments: serde_json::to_string(&tc.arguments)
                    .unwrap_or_else(|_| "{}".to_string()),
            },
        }
    }
}

impl From<&crate::ChatMessage> for OpenAiMessage {
    fn from(msg: &crate::ChatMessage) -> Self {
        Self {
            role: msg.role.clone(),
            content: msg.content.clone(),
            tool_calls: msg
                .tool_calls
                .as_ref()
                .map(|tcs| tcs.iter().map(OpenAiToolCallForMessage::from).collect()),
            tool_call_id: msg.tool_call_id.clone(),
            name: msg.name.clone(),
        }
    }
}

#[derive(Debug, Serialize)]
struct OpenAiTool {
    r#type: String,
    function: OpenAiFunction,
}

#[derive(Debug, Serialize)]
struct OpenAiFunction {
    name: String,
    description: String,
    parameters: serde_json::Value,
}

#[derive(Debug, Deserialize)]
struct OpenAiResponse {
    choices: Vec<OpenAiChoice>,
    #[serde(default)]
    usage: Option<OpenAiUsage>,
}

#[derive(Debug, Clone, Deserialize)]
struct OpenAiUsage {
    prompt_tokens: u32,
    completion_tokens: u32,
    total_tokens: u32,
    #[serde(default)]
    completion_tokens_details: Option<OpenAiCompletionTokensDetails>,
}

#[derive(Debug, Clone, Deserialize)]
struct OpenAiCompletionTokensDetails {
    #[serde(default)]
    reasoning_tokens: Option<u32>,
}

#[derive(Debug, Deserialize)]
struct OpenAiChoice {
    message: OpenAiResponseMessage,
    #[serde(default)]
    finish_reason: Option<String>,
}

#[derive(Debug, Deserialize)]
struct OpenAiResponseMessage {
    #[serde(default)]
    content: Option<String>,
    #[serde(default)]
    tool_calls: Option<Vec<OpenAiToolCall>>,
}

#[derive(Debug, Deserialize)]
struct OpenAiToolCall {
    id: String,
    #[allow(dead_code)]
    r#type: String,
    function: OpenAiToolCallFunction,
}

#[derive(Debug, Deserialize)]
struct OpenAiToolCallFunction {
    name: String,
    arguments: String,
}

/// OpenAI error response format
#[derive(Debug, Deserialize)]
struct OpenAiErrorResponse {
    error: OpenAiError,
}

#[derive(Debug, Deserialize)]
struct OpenAiError {
    message: String,
    #[serde(default)]
    #[allow(dead_code)]
    r#type: Option<String>,
    #[serde(default)]
    #[allow(dead_code)]
    code: Option<String>,
}

// --- Streaming API Types ---

#[derive(Debug, Deserialize)]
struct OpenAiStreamResponse {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    object: Option<String>,
    #[serde(default)]
    created: Option<u64>,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    choices: Vec<OpenAiStreamChoice>,
    #[serde(default)]
    usage: Option<OpenAiUsage>,
}

#[derive(Debug, Deserialize)]
struct OpenAiStreamChoice {
    #[serde(default)]
    delta: Option<OpenAiStreamDelta>,
    #[serde(default)]
    finish_reason: Option<String>,
}

#[derive(Debug, Deserialize)]
struct OpenAiStreamDelta {
    #[serde(default)]
    content: Option<String>,
    #[serde(default)]
    tool_calls: Option<Vec<OpenAiStreamToolCall>>,
}

#[derive(Debug, Deserialize)]
struct OpenAiStreamToolCall {
    /// Index of this tool call in the array (used for streaming accumulation)
    #[serde(default)]
    index: Option<u32>,
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    r#type: Option<String>,
    #[serde(default)]
    function: OpenAiStreamToolCallFunction,
}

#[derive(Debug, Deserialize, Default)]
struct OpenAiStreamToolCallFunction {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    arguments: Option<String>,
}
