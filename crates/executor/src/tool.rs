//! Tool trait and types.

use std::time::Duration;
use std::sync::Arc;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use artifacttrace_llm::ToolDefinition;
use crate::tool_context::ToolContext;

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

    #[error("Switched to background: {0}")]
    SwitchedToBackground(String),
}

impl ToolError {
    pub fn is_retryable(&self) -> bool {
        match self {
            ToolError::Timeout(_) => true,
            ToolError::ExecutionFailed(msg) => {
                let msg_lower = msg.to_lowercase();
                msg_lower.contains("timeout")
                    || msg_lower.contains("connection")
                    || msg_lower.contains("temporarily")
                    || msg_lower.contains("retry")
                    || msg_lower.contains("network")
            }
            ToolError::Panicked(_) => false,
            ToolError::InvalidParameters(_) => false,
            ToolError::FileNotFound(_) => false,
            ToolError::PermissionDenied(_) => false,
            ToolError::Cancelled => false,
            ToolError::SwitchedToBackground(_) => false,
        }
    }
}

/// Output from a tool execution.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolOutput {
    pub result: serde_json::Value,
    pub duration: Duration,
}

impl ToolOutput {
    pub fn success(result: serde_json::Value, duration: Duration) -> Self {
        Self { result, duration }
    }

    pub fn text(text: impl Into<String>, duration: Duration) -> Self {
        Self {
            result: serde_json::Value::String(text.into()),
            duration,
        }
    }

    pub fn error(message: impl Into<String>, duration: Duration) -> Self {
        Self {
            result: serde_json::json!({ "error": message.into() }),
            duration,
        }
    }
}

/// Trait for tools.
#[async_trait]
pub trait Tool: Send + Sync {
    fn name(&self) -> &str;

    fn source(&self) -> &str {
        "builtin"
    }

    fn description(&self) -> &str;

    fn parameters_schema(&self) -> serde_json::Value;

    /// Cancel callback (receives pid, returns kill logic).
    fn cancel_callback(&self) -> Option<Arc<dyn Fn(u32) + Send + Sync>> {
        None
    }

    /// Execute the tool.
    /// Tool calls ctx.complete() or ctx.fail() on finish.
    async fn execute(&self, params: serde_json::Value, ctx: Arc<ToolContext>);

    fn execution_timeout(&self) -> Duration {
        Duration::from_secs(60)
    }

    fn definition(&self) -> ToolDefinition {
        ToolDefinition {
            name: self.name().to_string(),
            description: self.description().to_string(),
            parameters: self.parameters_schema(),
        }
    }
}

// Helper functions for parameter extraction

pub fn require_str<'a>(params: &'a serde_json::Value, name: &str) -> Result<&'a str, ToolError> {
    params
        .get(name)
        .and_then(|v| v.as_str())
        .ok_or_else(|| ToolError::InvalidParameters(format!(
            "Missing required parameter '{}'. Please provide the '{}' parameter.",
            name, name
        )))
}

pub fn optional_str<'a>(params: &'a serde_json::Value, name: &str) -> Option<&'a str> {
    params.get(name).and_then(|v| v.as_str())
}

pub fn require_param<'a>(
    params: &'a serde_json::Value,
    name: &str,
) -> Result<&'a serde_json::Value, ToolError> {
    params
        .get(name)
        .ok_or_else(|| ToolError::InvalidParameters(format!(
            "Missing required parameter '{}'.",
            name
        )))
}

pub fn soft_error_param(message: impl Into<String>) -> ToolOutput {
    ToolOutput::error(message.into(), Duration::ZERO)
}