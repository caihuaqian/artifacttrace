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
pub use call_agent::{CallAgentTool, CallAgentHandler, set_call_agent_handler, get_call_agent_handler};

use std::sync::Arc;

use super::registry::ToolRegistry;

/// Register all built-in tools to the registry.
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

    tracing::info!("Registered 12 built-in tools (callagent registered separately based on agent permissions)");
}

/// Register callagent tool for agents that can delegate to other agents.
/// This should be called separately after checking tool_permissions.can_call_agent.
pub fn register_callagent_tool(registry: &Arc<ToolRegistry>) {
    registry.register_sync(Arc::new(CallAgentTool::new()));
    tracing::info!("Registered callagent tool");
}