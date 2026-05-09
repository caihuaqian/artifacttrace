//! Executor crate error definitions.
//!
//! Based on IronClaw's LlmError design.

use std::time::Duration;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ExecutorError {
    // === IO/Network Errors ===
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("IO error: {0}")]
    IoError(String),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("JSON parse error: {0}")]
    ParseError(String),

    #[error("YAML error: {0}")]
    Yaml(#[from] serde_yaml::Error),

    #[error("Config error: {0}")]
    ConfigError(String),

    #[error("Trace error: {0}")]
    Trace(#[from] artifacttrace_trace::TraceError),

    #[error("LLM error: {0}")]
    Llm(#[from] artifacttrace_llm::LlmError),

    #[error("Execution error: {0}")]
    ExecutionError(String),

    // === LLM Errors (from LlmError) ===
    #[error("Rate limited, retry after {retry_after:?}")]
    RateLimited {
        retry_after: Option<Duration>,
    },

    #[error("Invalid response from LLM: {reason}")]
    InvalidResponse { reason: String },

    #[error("Empty response from LLM: no content returned")]
    EmptyResponse,

    #[error("Context length exceeded: used {used} tokens, limit is {limit}")]
    ContextLengthExceeded { used: usize, limit: usize },

    #[error("Model '{model}' not available")]
    ModelNotAvailable { model: String },

    #[error("Authentication failed: {reason}")]
    AuthFailed { reason: String },

    // === General Errors ===
    #[error("Unsupported model provider: {0}")]
    UnsupportedProvider(String),

    #[error("Execution failed: {0}")]
    ExecutionFailed(String),

    #[error("Tool execution failed: {0}")]
    ToolFailed(String),

    #[error("Timeout after {0:?}")]
    Timeout(Duration),

    #[error("Workspace error: {0}")]
    Workspace(#[from] artifacttrace_workspace::WorkspaceError),

    #[error("Core error: {0}")]
    Core(#[from] artifacttrace_core::CoreError),
}

impl ExecutorError {
    /// Check if this error is retryable.
    ///
    /// Retryable errors are transient failures that might succeed on retry.
    pub fn is_retryable(&self) -> bool {
        matches!(
            self,
            ExecutorError::RateLimited { .. }
                | ExecutorError::InvalidResponse { .. }
                | ExecutorError::EmptyResponse
                | ExecutorError::Llm(_)
                | ExecutorError::Io(_)
                | ExecutorError::Timeout(_)
        )
    }

    /// Check if this error indicates the backend is degraded.
    pub fn is_transient(&self) -> bool {
        matches!(
            self,
            ExecutorError::RateLimited { .. }
                | ExecutorError::Llm(_)
                | ExecutorError::Io(_)
                | ExecutorError::Timeout(_)
        )
    }
}

pub type Result<T> = std::result::Result<T, ExecutorError>;