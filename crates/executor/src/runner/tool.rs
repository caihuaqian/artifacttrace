//! Tool trait and types.
//!
//! Based on OpenAI Function Calling API design.

use std::time::Duration;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use artifacttrace_llm::ToolDefinition;

use super::RunnerContext;

/// Error type for tool execution.
#[derive(Debug, Clone, thiserror::Error)]
pub enum ToolError {
    #[error("Invalid parameters: {0}")]
    InvalidParameters(String),

    #[error("Execution failed: {0}")]
    ExecutionFailed(String),

    #[error("Timeout after {0:?}")]
    Timeout(Duration),

    #[error("File not found: {0}")]
    FileNotFound(String),

    #[error("Permission denied: {0}")]
    PermissionDenied(String),

    #[error("Cancelled by user")]
    Cancelled,

    #[error("Tool panicked: {0}")]
    Panicked(String),
}

impl ToolError {
    /// Check if this error is retryable.
    ///
    /// Retryable errors are typically transient issues like:
    /// - Timeouts (network or execution)
    /// - Temporary failures that might succeed on retry
    ///
    /// Non-retryable errors include:
    /// - Invalid parameters (won't fix itself)
    /// - Permission denied
    /// - File not found
    /// - User cancellation
    pub fn is_retryable(&self) -> bool {
        match self {
            ToolError::Timeout(_) => true,
            ToolError::ExecutionFailed(msg) => {
                // Check for transient error patterns
                let msg_lower = msg.to_lowercase();
                msg_lower.contains("timeout")
                    || msg_lower.contains("connection")
                    || msg_lower.contains("temporarily")
                    || msg_lower.contains("retry")
                    || msg_lower.contains("network")
            }
            ToolError::Panicked(_) => false,  // Panics indicate bugs, don't retry
            ToolError::InvalidParameters(_) => false,
            ToolError::FileNotFound(_) => false,
            ToolError::PermissionDenied(_) => false,
            ToolError::Cancelled => false,
        }
    }
}

/// Output from a tool execution.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolOutput {
    /// The result data.
    pub result: serde_json::Value,
    /// Time taken.
    pub duration: Duration,
}

impl ToolOutput {
    /// Create a successful output with a JSON result.
    pub fn success(result: serde_json::Value, duration: Duration) -> Self {
        Self { result, duration }
    }

    /// Create a text output.
    pub fn text(text: impl Into<String>, duration: Duration) -> Self {
        Self {
            result: serde_json::Value::String(text.into()),
            duration,
        }
    }

    /// Create an error output.
    pub fn error(message: impl Into<String>, duration: Duration) -> Self {
        Self {
            result: serde_json::json!({
                "error": message.into()
            }),
            duration,
        }
    }
}

/// Trait for tools that the agent can use.
///
/// This trait is designed to be compatible with OpenAI Function Calling API.
#[async_trait]
pub trait Tool: Send + Sync {
    /// Get the tool name.
    fn name(&self) -> &str;

    /// Get the tool source: "builtin" or "mcp".
    fn source(&self) -> &str {
        "builtin"  // default for builtin tools
    }

    /// Get a description of what the tool does.
    fn description(&self) -> &str;

    /// Get the JSON Schema for the tool's parameters.
    fn parameters_schema(&self) -> serde_json::Value;

    /// Execute the tool with the given parameters.
    async fn execute(
        &self,
        params: serde_json::Value,
        ctx: &RunnerContext,
    ) -> Result<ToolOutput, ToolError>;

    /// Maximum time this tool is allowed to run.
    /// Default: 60 seconds.
    fn execution_timeout(&self) -> Duration {
        Duration::from_secs(60)
    }

    /// Get the tool definition for LLM function calling.
    /// Returns the ToolDefinition from artifacttrace_llm crate.
    fn definition(&self) -> ToolDefinition {
        ToolDefinition {
            name: self.name().to_string(),
            description: self.description().to_string(),
            parameters: self.parameters_schema(),
        }
    }

    /// Set the cancellation flag for this tool.
    /// Tools that support cancellation should store this flag and check it during execution.
    /// Default: no-op (tool does not support cancellation).
    fn set_cancel_flag(&self, _flag: Arc<AtomicBool>) {
        // Default: no-op, tool doesn't support cancellation
    }

    /// Cancel the current execution.
    /// Tools that have long-running operations (shell, http, mcp) should implement this
    /// to abort the current operation immediately.
    /// Default: no-op (tool does not support active cancellation).
    fn cancel(&self) {
        // Default: no-op, tool doesn't support active cancellation
    }
}

/// Extract a required string parameter from a JSON object.
///
/// Returns a friendly error message for LLM to understand and fix.
pub fn require_str<'a>(params: &'a serde_json::Value, name: &str) -> Result<&'a str, ToolError> {
    params
        .get(name)
        .and_then(|v| v.as_str())
        .ok_or_else(|| ToolError::InvalidParameters(format!(
            "Missing required parameter '{}'. Please provide the '{}' parameter in your tool call.",
            name, name
        )))
}

/// Extract an optional string parameter from a JSON object.
pub fn optional_str<'a>(params: &'a serde_json::Value, name: &str) -> Option<&'a str> {
    params.get(name).and_then(|v| v.as_str())
}

/// Extract a required parameter of any type from a JSON object.
///
/// Returns a friendly error message for LLM to understand and fix.
pub fn require_param<'a>(
    params: &'a serde_json::Value,
    name: &str,
) -> Result<&'a serde_json::Value, ToolError> {
    params
        .get(name)
        .ok_or_else(|| ToolError::InvalidParameters(format!(
            "Missing required parameter '{}'. Please provide the '{}' parameter in your tool call.",
            name, name
        )))
}

/// Create a soft error output for parameter errors.
///
/// This returns a success response containing an error message,
/// allowing LLM to see the error and retry with corrected parameters.
pub fn soft_error_param(message: impl Into<String>) -> ToolOutput {
    ToolOutput::error(message.into(), std::time::Duration::ZERO)
}