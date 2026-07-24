//! Built-in tools for file operations.

mod apply_patch;
mod call_agent;
mod copy_file;
mod delete_file;
mod echo;
mod external_agent;
mod file_path;
mod glob;
mod http;
mod list_dir;
mod move_file;
mod read_file;
mod read_summary;
mod search_file;
mod shell;
mod write_file;

pub use apply_patch::ApplyPatchTool;
pub use call_agent::{
    get_call_agent_handler, get_external_agent_event_handler, get_external_agent_history_provider,
    get_external_agent_queue_next_handler, set_call_agent_handler,
    set_external_agent_event_handler, set_external_agent_history_provider,
    set_external_agent_queue_next_handler, CallAgentHandler, CallAgentTool,
    ExternalAgentEventHandler, ExternalAgentHistoryProvider, ExternalAgentQueueNextHandler,
};
pub use copy_file::CopyFileTool;
pub use delete_file::DeleteFileTool;
pub use echo::EchoTool;
pub use external_agent::{ExternalAgentTool, RegistryYaml, TemplateInfo};
pub use glob::GlobTool;
pub use http::HttpTool;
pub use list_dir::ListDirTool;
pub use move_file::MoveFileTool;
pub use read_file::ReadFileTool;
pub use read_summary::ReadSummaryTool;
pub use search_file::SearchFileTool;
pub use shell::ShellTool;
pub use write_file::WriteFileTool;

use std::sync::Arc;

use artifacttrace_file_memory::FileMemoryService;

use super::registry::ToolRegistry;

/// Register all built-in tools to the registry.
/// All tools are registered here; permission filtering happens in filtered_definitions.
pub fn register_builtin_tools(
    registry: &Arc<ToolRegistry>,
    file_memory: Option<Arc<FileMemoryService>>,
) {
    // File operations
    registry.register_sync(Arc::new(ReadFileTool::new(file_memory.clone())));
    if let Some(service) = file_memory {
        registry.register_sync(Arc::new(ReadSummaryTool::new(service)));
    }
    registry.register_sync(Arc::new(WriteFileTool::new()));
    registry.register_sync(Arc::new(ApplyPatchTool::new()));
    registry.register_sync(Arc::new(ListDirTool::new()));
    registry.register_sync(Arc::new(DeleteFileTool::new()));
    registry.register_sync(Arc::new(MoveFileTool::new()));
    registry.register_sync(Arc::new(CopyFileTool::new()));

    // Search and find
    registry.register_sync(Arc::new(SearchFileTool::new()));
    registry.register_sync(Arc::new(GlobTool::new()));

    // Shell
    registry.register_sync(Arc::new(ShellTool::new()));

    // Network
    registry.register_sync(Arc::new(HttpTool::new()));

    // Utilities
    registry.register_sync(Arc::new(EchoTool::new()));

    // Agent delegation (permission controlled by ToolPermissions.can_call_agent)
    registry.register_sync(Arc::new(CallAgentTool::new()));

    // External agent management
    registry.register_sync(Arc::new(ExternalAgentTool::new()));

    tracing::info!(
        count = registry.count(),
        "Registered built-in tools (call_agent permission controlled by agent.tool_permissions.can_call_agent)");
}
