//! LLM Provider trait and types.
//!
//! Based on IronClaw's LLM provider design with OpenAI protocol support.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

/// Token usage information.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TokenUsage {
    /// Input tokens used.
    pub input: u32,
    /// Output tokens used, including reasoning tokens when the provider does so.
    pub output: u32,
    /// Reasoning tokens reported by OpenAI-compatible providers, when available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning: Option<u32>,
}

/// LLM response content.
#[derive(Debug, Clone)]
pub enum LlmResponseContent {
    /// Text-only response.
    Text(String),
    /// Tool calls requested.
    ToolCalls {
        calls: Vec<ToolCallRequest>,
        content: Option<String>,
    },
}

/// LLM response with metadata.
#[derive(Debug, Clone)]
pub struct LlmResponse {
    /// Response content.
    pub content: LlmResponseContent,
    /// Token usage (if available).
    pub token_usage: Option<TokenUsage>,
    /// Provider finish reason (if available).
    pub finish_reason: Option<String>,
}

impl LlmResponse {
    /// Create a text response.
    pub fn text(content: impl Into<String>) -> Self {
        Self {
            content: LlmResponseContent::Text(content.into()),
            token_usage: None,
            finish_reason: None,
        }
    }

    /// Create a text response with token usage.
    pub fn text_with_usage(content: impl Into<String>, input: u32, output: u32) -> Self {
        Self::text_with_token_usage(
            content,
            TokenUsage {
                input,
                output,
                reasoning: None,
            },
        )
    }

    /// Create a text response with complete token usage metadata.
    pub fn text_with_token_usage(content: impl Into<String>, token_usage: TokenUsage) -> Self {
        Self {
            content: LlmResponseContent::Text(content.into()),
            token_usage: Some(token_usage),
            finish_reason: None,
        }
    }

    /// Create a tool calls response.
    pub fn tool_calls(calls: Vec<ToolCallRequest>, content: Option<String>) -> Self {
        Self {
            content: LlmResponseContent::ToolCalls { calls, content },
            token_usage: None,
            finish_reason: None,
        }
    }

    /// Create a tool calls response with token usage.
    pub fn tool_calls_with_usage(
        calls: Vec<ToolCallRequest>,
        content: Option<String>,
        input: u32,
        output: u32,
    ) -> Self {
        Self::tool_calls_with_token_usage(
            calls,
            content,
            TokenUsage {
                input,
                output,
                reasoning: None,
            },
        )
    }

    /// Create a tool calls response with complete token usage metadata.
    pub fn tool_calls_with_token_usage(
        calls: Vec<ToolCallRequest>,
        content: Option<String>,
        token_usage: TokenUsage,
    ) -> Self {
        Self {
            content: LlmResponseContent::ToolCalls { calls, content },
            token_usage: Some(token_usage),
            finish_reason: None,
        }
    }

    /// Check if this is a text response.
    pub fn is_text(&self) -> bool {
        matches!(self.content, LlmResponseContent::Text(_))
    }

    /// Check if this is a tool calls response.
    pub fn is_tool_calls(&self) -> bool {
        matches!(self.content, LlmResponseContent::ToolCalls { .. })
    }

    /// Get text content if this is a text response.
    pub fn as_text(&self) -> Option<&str> {
        match &self.content {
            LlmResponseContent::Text(text) => Some(text),
            _ => None,
        }
    }

    /// Get tool calls if this is a tool calls response.
    pub fn as_tool_calls(&self) -> Option<(&[ToolCallRequest], Option<&String>)> {
        match &self.content {
            LlmResponseContent::ToolCalls { calls, content } => Some((calls, content.as_ref())),
            _ => None,
        }
    }
}

/// Streaming chunk from LLM.
#[derive(Debug, Clone)]
pub enum LlmStreamChunk {
    /// Text content delta.
    TextDelta(String),
    /// Tool call chunk.
    ToolCallDelta {
        id: String,
        name: String,
        arguments_delta: String,
    },
    /// Streaming finished.
    Done { response: LlmResponse },
    /// Error occurred.
    Error(String),
}

/// A tool call request from the LLM.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCallRequest {
    /// Unique ID for this tool call.
    pub id: String,
    /// Tool name.
    pub name: String,
    /// Tool arguments.
    pub arguments: serde_json::Value,
}

/// Tool definition for LLM function calling.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolDefinition {
    /// Tool name.
    pub name: String,
    /// Tool description.
    pub description: String,
    /// Tool parameters (JSON Schema).
    pub parameters: serde_json::Value,
}

/// Finish reason for LLM response.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FinishReason {
    /// Normal completion.
    Stop,
    /// Tool calls requested.
    ToolUse,
    /// Response was truncated due to length.
    Length,
    /// Content filtered.
    ContentFilter,
}

impl Default for FinishReason {
    fn default() -> Self {
        Self::Stop
    }
}

/// Chat message for LLM conversation.
///
/// Supports OpenAI Chat Completions protocol.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    /// Role: system, user, assistant, tool.
    pub role: String,
    /// Message content.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    /// Tool calls (for assistant messages).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_calls: Option<Vec<ToolCallRequest>>,
    /// Tool call ID (for tool result messages).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
    /// Tool name (for tool result messages).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

impl ChatMessage {
    /// Create a system message.
    pub fn system(content: impl Into<String>) -> Self {
        Self {
            role: "system".to_string(),
            content: Some(content.into()),
            tool_calls: None,
            tool_call_id: None,
            name: None,
        }
    }

    /// Create a user message.
    pub fn user(content: impl Into<String>) -> Self {
        Self {
            role: "user".to_string(),
            content: Some(content.into()),
            tool_calls: None,
            tool_call_id: None,
            name: None,
        }
    }

    /// Create an assistant message.
    pub fn assistant(content: impl Into<String>) -> Self {
        Self {
            role: "assistant".to_string(),
            content: Some(content.into()),
            tool_calls: None,
            tool_call_id: None,
            name: None,
        }
    }

    /// Create an assistant message with tool calls.
    pub fn assistant_with_tool_calls(content: &str, tool_calls: Vec<ToolCallRequest>) -> Self {
        Self {
            role: "assistant".to_string(),
            content: if content.is_empty() {
                None
            } else {
                Some(content.to_string())
            },
            tool_calls: if tool_calls.is_empty() {
                None
            } else {
                Some(tool_calls)
            },
            tool_call_id: None,
            name: None,
        }
    }

    /// Create an assistant message with a name (for multi-agent conversations).
    /// The name field identifies which agent produced this message.
    pub fn assistant_with_name(name: &str, content: impl Into<String>) -> Self {
        Self {
            role: "assistant".to_string(),
            content: Some(content.into()),
            tool_calls: None,
            tool_call_id: None,
            name: Some(name.to_string()),
        }
    }

    /// Create an assistant message with name and tool calls.
    pub fn assistant_with_name_and_tool_calls(
        name: &str,
        content: &str,
        tool_calls: Vec<ToolCallRequest>,
    ) -> Self {
        Self {
            role: "assistant".to_string(),
            content: if content.is_empty() {
                None
            } else {
                Some(content.to_string())
            },
            tool_calls: if tool_calls.is_empty() {
                None
            } else {
                Some(tool_calls)
            },
            tool_call_id: None,
            name: Some(name.to_string()),
        }
    }

    /// Create a tool result message.
    pub fn tool_result(
        id: impl Into<String>,
        name: impl Into<String>,
        content: impl Into<String>,
    ) -> Self {
        Self {
            role: "tool".to_string(),
            content: Some(content.into()),
            tool_calls: None,
            tool_call_id: Some(id.into()),
            name: Some(name.into()),
        }
    }
}

/// Trait for LLM providers.
///
/// Implement this trait to integrate with different LLM backends.
#[async_trait]
pub trait LlmProvider: Send + Sync {
    /// Call the LLM with the given messages and tools.
    ///
    /// Returns either text or tool calls.
    async fn respond(
        &self,
        messages: &[ChatMessage],
        tools: &[ToolDefinition],
    ) -> crate::Result<LlmResponse>;

    /// Call the LLM with streaming response.
    ///
    /// Returns a stream of chunks that can be text deltas or tool call deltas.
    /// The stream ends with a `Done` chunk containing the full response.
    async fn respond_stream(
        &self,
        messages: &[ChatMessage],
        tools: &[ToolDefinition],
    ) -> crate::Result<std::pin::Pin<Box<dyn futures::Stream<Item = LlmStreamChunk> + Send>>>;

    /// Get the model name.
    fn model_name(&self) -> &str;
}
