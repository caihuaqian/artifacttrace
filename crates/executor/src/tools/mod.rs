//! Built-in tools for file operations.

mod read_file;
mod write_file;
mod apply_patch;
mod list_dir;
mod shell;
mod echo;
mod search_file;
mod glob;
mod delete_file;
mod move_file;
mod copy_file;
mod http;
mod call_agent;
mod external_agent;

pub use read_file::ReadFileTool;
pub use write_file::WriteFileTool;
pub use apply_patch::ApplyPatchTool;
pub use list_dir::ListDirTool;
pub use shell::ShellTool;
pub use echo::EchoTool;
pub use search_file::SearchFileTool;
pub use glob::GlobTool;
pub use delete_file::DeleteFileTool;
pub use move_file::MoveFileTool;
pub use copy_file::CopyFileTool;
pub use http::HttpTool;
pub use call_agent::{CallAgentTool, CallAgentHandler, set_call_agent_handler, get_call_agent_handler,
    ExternalAgentEventHandler, set_external_agent_event_handler, get_external_agent_event_handler,
    ExternalAgentQueueNextHandler, set_external_agent_queue_next_handler, get_external_agent_queue_next_handler,
    ExternalAgentHistoryProvider, set_external_agent_history_provider, get_external_agent_history_provider};
pub use external_agent::{ExternalAgentTool, TemplateInfo, RegistryYaml};

use std::sync::Arc;

use super::registry::ToolRegistry;

/// Register all built-in tools to the registry.
/// All tools are registered here; permission filtering happens in filtered_definitions.
pub fn register_builtin_tools(registry: &Arc<ToolRegistry>) {
    // File operations
    registry.register_sync(Arc::new(ReadFileTool::new()));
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

    tracing::info!("Registered 14 built-in tools (call_agent permission controlled by agent.tool_permissions.can_call_agent)");
}