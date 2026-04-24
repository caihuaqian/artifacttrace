//! ArtifactTrace Executor - 执行引擎

pub mod error;
pub mod tool;
pub mod registry;
pub mod context;
pub mod agentic_loop;
pub mod tools;
pub mod executor;
pub mod prompt;
pub mod mcp;
pub mod tool_context;
pub mod tool_context_registry;

pub use error::ExecutorError;
pub use tool::{Tool, ToolError, ToolOutput};
pub use registry::ToolRegistry;
pub use context::{RunnerContext, StepContext, StepEventCallback};
pub use tool_context::{ToolContext, ToolContextEventType, ToolContextEventCallback, stream_output};
pub use tool_context_registry::{ToolContextRegistry, init_tool_context_registry, get_tool_context_registry};
pub use agentic_loop::{AgenticLoop, LoopConfig, LoopOutcome, LoopExecutionSummary, ToolCallResult, ToolStep, EventCallback};

pub use artifacttrace_llm::{LlmProvider, LlmResponse, ChatMessage, ToolCallRequest, ToolDefinition, OpenAiProvider};
pub use tools::{ReadFileTool, WriteFileTool, ApplyPatchTool};
pub use executor::{RunExecutor, RunResult, RunExecutorConfig, register_builtin_tools};
pub use prompt::{PromptBuilder, UiContext, TextSelection, RelatedFile, TabAttentionSummary, LastFocusedFile, extract_related_files_with_attention, infer_file_type};
pub use artifacttrace_workspace::{BlobStore, BlobStoreError, BlobStoreResult};
pub use artifacttrace_core::{CommitType, IndexRecord, BlobInfo, FileVersion, FileVersionContent};
pub use tools::{CallAgentHandler, set_call_agent_handler, get_call_agent_handler, register_callagent_tool};
pub use artifacttrace_core::{ToolCallInfo, ToolCallStatus, ExecutionMode};