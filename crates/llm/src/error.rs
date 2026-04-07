//! LLM error types.
//!
//! Based on IronClaw's LlmError design.

use std::time::Duration;
use thiserror::Error;

/// LLM error type.
#[derive(Debug, Error)]
pub enum LlmError {
    // === IO/Network Errors ===
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    // === LLM Errors ===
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

    #[error("Timeout after {0:?}")]
    Timeout(Duration),
}

impl LlmError {
    /// Check if this error is retryable.
    ///
    /// Retryable errors are transient failures that might succeed on retry.
    pub fn is_retryable(&self) -> bool {
        matches!(
            self,
            LlmError::RateLimited { .. }
                | LlmError::InvalidResponse { .. }
                | LlmError::EmptyResponse
                | LlmError::Http(_)
                | LlmError::Io(_)
                | LlmError::Timeout(_)
        )
    }

    /// Check if this error indicates the backend is degraded.
    pub fn is_transient(&self) -> bool {
        matches!(
            self,
            LlmError::RateLimited { .. }
                | LlmError::Http(_)
                | LlmError::Io(_)
                | LlmError::Timeout(_)
        )
    }
}

pub type Result<T> = std::result::Result<T, LlmError>;