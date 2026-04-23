//! Runner module - Core execution engine for ArtifactTrace.
//!
//! This module provides the agentic loop implementation for executing tasks.
//! Based on IronClaw's design with simplified architecture.
//!
//! # Architecture
//!
//! ```text
//! ┌─────────────────────────────────────────────────────────────┐
//! │                      AgenticLoop                            │
//! │  ┌─────────────────────────────────────────────────────┐    │
//! │  │                    Loop                               │   │
//! │  │  1. Call LLM with system prompt + user message       │   │
//! │  │  2. Parse response:                                   │   │
//! │  │     - Text? → Return response                         │   │
//! │  │     - Tool calls? → Execute tools → Continue loop     │   │
//! │  │  3. Repeat until max iterations or completion         │   │
//! │  └─────────────────────────────────────────────────────┘    │
//! └─────────────────────────────────────────────────────────────┘
//!                              │
//!                              ▼
//! ┌─────────────────────────────────────────────────────────────┐
//! │                    ToolRegistry                             │
//! │  - read_file: Read file contents                           │
//! │  - write_file: Write/create files                          │
//! │  - apply_patch: Precise file edits                         │
//! │  - MCP tools: External tool servers                        │
//! └─────────────────────────────────────────────────────────────┘
//! ```
//!
//! # MCP Integration
//!
//! The `mcp` submodule provides client functionality for connecting to
//! MCP (Model Context Protocol) servers and using their tools.
//!
//! ```ignore
//! use artifacttrace_executor::runner::mcp::McpClient;
//!
//! let client = McpClient::from_config(&mcp_config)?;
//! client.initialize().await?;
//! let tools = client.create_tools().await?;  // Returns Vec<dyn Tool>
//! ```
//!
//! # Usage
//!
//! ```ignore
//! use artifacttrace_executor::runner::{AgenticLoop, ToolRegistry, RunnerContext};
//! use artifacttrace_llm::{LlmProvider, OpenAiProvider};
//! use std::sync::Arc;
//!
//! // Create tool registry with built-in tools
//! let tools = Arc::new(ToolRegistry::new());
//! crate::runner::tools::register_builtin_tools(&tools);
//!
//! // Create LLM provider
//! let llm = Arc::new(OpenAiProvider::new(
//!     "https://api.openai.com/v1".to_string(),
//!     "sk-xxx".to_string(),
//!     "gpt-4".to_string(),
//! ));
//!
//! // Create runner context
//! let ctx = RunnerContext::new("run-1", "step-1", "agent-1", workspace_root);
//!
//! // Run the loop
//! let runner = AgenticLoop::new(llm, tools);
//! let outcome = runner.run("You are a helpful assistant.", "Read the README.md file.", &ctx).await?;
//! ```

pub mod tool;
pub mod registry;
pub mod context;
pub mod r#loop;
pub mod tools;
pub mod executor;
pub mod prompt;
pub mod mcp;
pub mod blob_store;
pub mod background_tool;

pub use tool::{Tool, ToolError, ToolOutput};
pub use registry::ToolRegistry;
pub use context::RunnerContext;
pub use r#loop::{
    AgenticLoop, LoopConfig, LoopOutcome, LoopExecutionSummary, ToolCallResult, ToolStep,
    EventCallback,
};

// Re-export LLM types from artifacttrace_llm (including ToolDefinition for tools)
pub use artifacttrace_llm::{
    LlmProvider, LlmResponse, ChatMessage, ToolCallRequest, ToolDefinition,
    OpenAiProvider,
};

// Re-export built-in tools
pub use tools::{ReadFileTool, WriteFileTool, ApplyPatchTool};

// Re-export executor
pub use executor::{RunExecutor, RunResult, RunExecutorConfig, register_builtin_tools};

// Re-export prompt builder
pub use prompt::{PromptBuilder, UiContext, TextSelection, RelatedFile, TabAttentionSummary, LastFocusedFile, extract_related_files_with_attention, infer_file_type};

// Re-export blob_store runtime types
pub use blob_store::{BlobStore, BlobStoreError};

// Re-export version types from core (for convenience)
pub use artifacttrace_core::{CommitType, IndexRecord, BlobInfo, FileVersion, FileVersionContent};

// Re-export callagent handler
pub use tools::{CallAgentHandler, set_call_agent_handler, get_call_agent_handler, register_callagent_tool};

// Re-export background tool runtime types
pub use background_tool::{
    BackgroundTool, BackgroundToolRegistry, BackgroundToolStatusInfo,
    BackgroundToolEventCallback, BackgroundToolEventType,
    init_background_tool_registry, get_background_tool_registry, is_background_tool_registry_initialized,
};

// Re-export unified tool call info from core
pub use artifacttrace_core::{ToolCallInfo, ToolCallStatus, ExecutionMode};