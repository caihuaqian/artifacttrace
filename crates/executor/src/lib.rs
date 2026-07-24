//! ArtifactTrace Executor - 执行引擎

pub mod agentic_loop;
pub mod bundled_node;
pub mod context;
pub mod error;
pub mod executor;
pub mod external_loop;
pub mod interactive_pty;
pub mod mcp;
pub mod memory_gateway;
pub mod prompt;
pub mod registry;
pub mod tool;
pub mod tool_context;
pub mod tool_context_registry;
pub mod tools;

pub use agentic_loop::{
    AgenticLoop, EventCallback, LoopConfig, LoopExecutionSummary, LoopOutcome, ToolCallResult,
    ToolStep,
};
pub use context::{RunnerContext, StepContext, StepEventCallback};
pub use error::ExecutorError;
pub use external_loop::{
    build_runner_command,
    // 五个公开函数
    execute_init,
    execute_send,
    execute_status,
    execute_takeover,
    execute_update_context,
    // 兼容旧 API
    external_agent_loop,
    get_external_agent_queue,
    read_trace_result,
    // 队列管理
    ExternalAgentQueue,
    ExternalAgentRegistry,
    InputFiles,
    // 类型定义
    OutputCallback,
    QueueNextCallback,
    QueuedRequest,
    QueuedRequestInfo,
    RunDir,
    RunnerResult,
    RunningSession,
    TraceEventCallback,
};
pub use interactive_pty::{build_external_terminal_context, spawn_interactive_pty};
pub use registry::ToolRegistry;
pub use tool::{Tool, ToolError, ToolOutput};
pub use tool_context::{
    stream_output, ProcessSourceType, ToolContext, ToolContextEventCallback, ToolContextEventType,
};
pub use tool_context_registry::{
    get_tool_context_registry, init_tool_context_registry, ToolContextRegistry,
};

pub use artifacttrace_core::{BlobInfo, CommitType, FileVersion, FileVersionContent, IndexRecord};
pub use artifacttrace_core::{
    ExecutionMode, ExternalCallResult, RegistryYaml, RunnerEnv, SessionYaml, ToolCallInfo,
    ToolCallStatus,
};
pub use artifacttrace_llm::{
    ChatMessage, LlmProvider, LlmResponse, OpenAiProvider, ToolCallRequest, ToolDefinition,
};
pub use artifacttrace_workspace::{BlobStore, BlobStoreError, BlobStoreResult};
pub use executor::{RunExecutor, RunExecutorConfig, RunResult};
pub use memory_gateway::{
    get_memory_gateway, init_memory_gateway, MemoryGateway, MemoryGatewayConfig,
};
pub use prompt::{
    extract_related_files_with_attention, infer_file_type, BuiltinAgentInfo, ExternalAgentInfo,
    LastFocusedFile, PromptBuilder, RelatedFile, TabAttentionSummary, TeamContextData,
    TextSelection, UiContext,
};
pub use tools::register_builtin_tools;
pub use tools::{
    get_call_agent_handler, get_external_agent_event_handler, get_external_agent_history_provider,
    get_external_agent_queue_next_handler, set_call_agent_handler,
    set_external_agent_event_handler, set_external_agent_history_provider,
    set_external_agent_queue_next_handler, CallAgentHandler, ExternalAgentEventHandler,
    ExternalAgentHistoryProvider, ExternalAgentQueueNextHandler,
};
pub use tools::{ApplyPatchTool, ReadFileTool, WriteFileTool};
