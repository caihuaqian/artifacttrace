//! MCP (Model Context Protocol) integration module.
//!
//! This module provides client functionality for connecting to MCP servers
//! and using their tools within ArtifactTrace's agentic loop.
//!
//! # Architecture
//!
//! ```text
//! ┌─────────────────────────────────────────────────────────────┐
//! │                    McpManager (Global)                      │
//! │  - Pre-initialize MCP clients at startup                    │
//! │  - Cache tool lists for quick registration                  │
//! │  - Manage client lifecycle                                   │
//! └─────────────────────────────────────────────────────────────┘
//!                              │
//!                              ▼
//! ┌─────────────────────────────────────────────────────────────┐
//! │                     McpClient                               │
//! │  - initialize() → Handshake with server                     │
//! │  - list_tools() → Get available tools                       │
//! │  - call_tool() → Execute a tool                             │
//! │  - tools_cache → Cached tool list                           │
//! └─────────────────────────────────────────────────────────────┘
//!                              │
//!                              ▼
//! ┌─────────────────────────────────────────────────────────────┐
//! │                   McpTransport                              │
//! │  ┌──────────────────┐  ┌──────────────────┐                │
//! │  │ HttpTransport    │  │ StdioTransport   │                │
//! │  │ - HTTP POST      │  │ - Child process  │                │
//! │  │ - SSE support    │  │ - stdin/stdout   │                │
//! │  └──────────────────┘  └──────────────────┘                │
//! └─────────────────────────────────────────────────────────────┘
//!                              │
//!                              ▼
//! ┌─────────────────────────────────────────────────────────────┐
//! │                    Protocol Layer                           │
//! │  - McpRequest (JSON-RPC 2.0)                                │
//! │  - McpResponse, McpTool, McpError                           │
//! └─────────────────────────────────────────────────────────────┘
//! ```
//!
//! # Quick Start
//!
//! ```ignore
//! // 1. Configure MCP servers in settings.json
//! // 2. Initialize MCP manager at startup
//! // 3. Register MCP tools with ToolRegistry
//! // 4. Tools are automatically included in LLM prompts
//!
//! use artifacttrace_executor::runner::mcp::get_mcp_manager;
//!
//! // Initialize at startup
//! let manager = get_mcp_manager();
//! manager.initialize(&settings).await?;
//!
//! // Register tools
//! manager.register_tools(&tool_registry).await?;
//!
//! // Shutdown on exit
//! manager.shutdown().await;
//! ```

pub mod protocol;
pub mod transport;
pub mod http_transport;
pub mod stdio_transport;
pub mod client;
pub mod tool_wrapper;
pub mod factory;
pub mod manager;

// Re-export protocol types
pub use protocol::{
    PROTOCOL_VERSION,
    McpRequest, McpResponse, McpError,
    McpTool, McpToolAnnotations, ExecutionTimeHint,
    InitializeResult, ServerCapabilities, ServerInfo,
    ListToolsResult, CallToolResult, ContentBlock,
    ToolsCapability, ResourcesCapability, PromptsCapability,
    default_input_schema,
};

// Re-export transport types
pub use transport::McpTransport;
pub use http_transport::HttpTransport;
pub use stdio_transport::StdioTransport;

// Re-export client types
pub use client::McpClient;
pub use tool_wrapper::McpToolWrapper;

// Re-export factory functions
pub use factory::{create_client_from_config, register_mcp_tools, shutdown_mcp_clients};

// Re-export manager
pub use manager::{McpManager, CachedToolInfo, get_mcp_manager, reload_all};