//! Tools 相关方法实现

use crate::ws::message::*;
use artifacttrace_executor::runner::mcp::manager::get_mcp_manager;

/// 内置工具列表
const BUILTIN_TOOLS: &[(&str, &str)] = &[
    ("read_file", "Read the contents of a file"),
    ("write_file", "Write content to a file"),
    ("apply_patch", "Make precise edits to a file by replacing exact string matches"),
    ("list_dir", "List the contents of a directory"),
    ("delete_file", "Delete a file or directory"),
    ("move_file", "Move or rename a file or directory"),
    ("copy_file", "Copy a file to a new location"),
    ("search_file", "Search for a pattern in files (grep)"),
    ("glob", "Find files matching a glob pattern"),
    ("shell", "Execute a shell command"),
    ("http", "Make an HTTP request"),
    ("echo", "Echo back the input message (for testing)"),
    ("callagent", "Delegate a task to another agent. Use this to invoke specialized agents for specific work."),
];

// ============================================================================
// 方法处理
// ============================================================================

/// 处理 tools.xxx 方法
pub async fn handle_tools(msg: &ClientMessage) -> ServerMessage {
    match msg.msg_type.as_str() {
        MSG_TOOLS_LIST => handle_tools_list(msg).await,
        _ => ServerMessage::error_str(&msg.msg_type, msg.id.clone(), ErrorCode::MethodNotFound.as_str(), "Unknown tools method"),
    }
}

/// tools.list - 获取可用工具列表
async fn handle_tools_list(msg: &ClientMessage) -> ServerMessage {
    let mut tools: Vec<serde_json::Value> = Vec::new();

    // 添加内置工具
    for (name, description) in BUILTIN_TOOLS {
        tools.push(serde_json::json!({
            "name": name,
            "description": description,
            "source": "builtin"
        }));
    }
    tracing::info!("tools.list: added {} builtin tools", BUILTIN_TOOLS.len());

    // 添加 MCP 工具
    let manager = get_mcp_manager();
    let mcp_tools = manager.get_all_cached_tools().await;
    let mut mcp_count = 0;

    for (server_name, cached_tools) in mcp_tools {
        for tool in cached_tools {
            tools.push(serde_json::json!({
                "name": tool.prefixed_name,
                "description": tool.description,
                "source": "mcp",
                "server": server_name,
                "original_name": tool.tool_name
            }));
            mcp_count += 1;
        }
    }
    tracing::info!("tools.list: added {} MCP tools", mcp_count);

    // 按来源和名称排序
    tools.sort_by(|a, b| {
        let source_a = a["source"].as_str().unwrap_or("");
        let source_b = b["source"].as_str().unwrap_or("");
        if source_a != source_b {
            source_a.cmp(source_b)
        } else {
            a["name"].as_str().unwrap_or("").cmp(b["name"].as_str().unwrap_or(""))
        }
    });

    tracing::info!("tools.list: returning {} total tools", tools.len());

    ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
        "tools": tools,
        "total": tools.len()
    }))
}