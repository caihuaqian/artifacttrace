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
pub mod external_loop;
pub mod bundled_node;
pub mod interactive_pty;
pub mod memory_gateway;

pub use error::ExecutorError;
pub use tool::{Tool, ToolError, ToolOutput};
pub use registry::ToolRegistry;
pub use context::{RunnerContext, StepContext, StepEventCallback};
pub use tool_context::{ToolContext, ToolContextEventType, ToolContextEventCallback, ProcessSourceType, stream_output};
pub use tool_context_registry::{ToolContextRegistry, init_tool_context_registry, get_tool_context_registry};
pub use interactive_pty::{spawn_interactive_pty, build_external_terminal_context};
pub use agentic_loop::{AgenticLoop, LoopConfig, LoopOutcome, LoopExecutionSummary, ToolCallResult, ToolStep, EventCallback};
pub use external_loop::{
    ExternalAgentRegistry, RunDir, read_trace_result, build_runner_command,
    // 五个公开函数
    execute_init, execute_send, execute_update_context, execute_takeover, execute_status,
    // 兼容旧 API
    external_agent_loop,
    // 类型定义
    OutputCallback, TraceEventCallback, RunnerResult, InputFiles,
    // 队列管理
    ExternalAgentQueue, RunningSession, QueuedRequest, QueuedRequestInfo,
    get_external_agent_queue,
    QueueNextCallback,
};

pub use artifacttrace_llm::{LlmProvider, LlmResponse, ChatMessage, ToolCallRequest, ToolDefinition, OpenAiProvider};
pub use tools::{ReadFileTool, WriteFileTool, ApplyPatchTool};
pub use executor::{RunExecutor, RunResult, RunExecutorConfig, register_builtin_tools};
pub use prompt::{PromptBuilder, UiContext, TextSelection, RelatedFile, TabAttentionSummary, LastFocusedFile,
    extract_related_files_with_attention, infer_file_type,
    TeamContextData, BuiltinAgentInfo, ExternalAgentInfo};
pub use artifacttrace_workspace::{BlobStore, BlobStoreError, BlobStoreResult};
pub use artifacttrace_core::{CommitType, IndexRecord, BlobInfo, FileVersion, FileVersionContent};
pub use tools::{CallAgentHandler, set_call_agent_handler, get_call_agent_handler,
    ExternalAgentEventHandler, set_external_agent_event_handler, get_external_agent_event_handler,
    ExternalAgentQueueNextHandler, set_external_agent_queue_next_handler, get_external_agent_queue_next_handler,
    ExternalAgentHistoryProvider, set_external_agent_history_provider, get_external_agent_history_provider};
pub use artifacttrace_core::{ToolCallInfo, ToolCallStatus, ExecutionMode, SessionYaml, RegistryYaml, RunnerEnv, ExternalCallResult};
pub use memory_gateway::{MemoryGateway, MemoryGatewayConfig, get_memory_gateway, init_memory_gateway};