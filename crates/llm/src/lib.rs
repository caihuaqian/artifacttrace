//! LLM providers and abstractions for ArtifactTrace.
//!
//! This crate provides:
//! - `LlmProvider` trait for LLM backends
//! - `OpenAiProvider` for OpenAI-compatible APIs
//! - Error handling with detailed error types
//!
//! # Usage
//!
//! ```ignore
//! use artifacttrace_llm::{LlmProvider, OpenAiProvider, LlmResponse};
//!
//! let provider = OpenAiProvider::new(
//!     "https://api.openai.com/v1".to_string(),
//!     "sk-xxx".to_string(),
//!     "gpt-4".to_string(),
//! );
//!
//! let response = provider.respond(&messages, &tools).await?;
//! ```

pub mod error;
pub mod provider;
pub mod providers;

pub use error::{LlmError, Result};
pub use provider::{
    LlmProvider, LlmResponse, LlmResponseContent, LlmStreamChunk, ChatMessage, ToolCallRequest,
    ToolDefinition, FinishReason, TokenUsage,
};
pub use providers::OpenAiProvider;