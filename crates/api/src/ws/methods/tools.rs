//! Tools 相关方法实现

use crate::ws::message::*;
use crate::ws::methods::run::handle_tools_cancel_by_tool_call_id;
use artifacttrace_executor::runner::mcp::manager::get_mcp_manager;
use artifacttrace_executor::runner::get_background_tool_registry;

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
        MSG_TOOLS_CANCEL => handle_tools_cancel(msg).await,
        MSG_TOOLS_STATUS => handle_tools_status(msg).await,
        MSG_TOOLS_LIST_RUNNING => handle_tools_list_running(msg).await,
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

/// tools.cancel - 取消正在执行的工具
/// 支持 tool_call_id 或 background_tool_id 参数
/// 如果 tool_call_id 以 "bg_" 开头，自动识别为 background_tool_id
async fn handle_tools_cancel(msg: &ClientMessage) -> ServerMessage {
    // 解析参数
    let tool_call_id = msg.payload.get("tool_call_id").and_then(|v| v.as_str());
    let background_tool_id = msg.payload.get("background_tool_id").and_then(|v| v.as_str());

    // 优先使用显式的 background_tool_id
    // 或者 tool_call_id 以 "bg_" 开头时自动识别为 background_tool_id
    let bg_id = background_tool_id.or_else(|| {
        tool_call_id.and_then(|tc_id| {
            if tc_id.starts_with("bg_") {
                Some(tc_id)
            } else {
                None
            }
        })
    });

    if let Some(bg_id) = bg_id {
        let registry = get_background_tool_registry();
        match registry {
            Some(reg) => {
                if reg.cancel(bg_id).await {
                    ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                        "cancelled": true,
                        "background_tool_id": bg_id
                    }))
                } else {
                    ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError, "Background tool not found or not running")
                }
            }
            None => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError, "BackgroundToolRegistry not initialized")
        }
    } else if let Some(tc_id) = tool_call_id {
        // 使用旧的 tool_call_id 方式（兼容）
        handle_tools_cancel_by_tool_call_id(msg, tc_id).await
    } else {
        ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Missing tool_call_id or background_tool_id")
    }
}

/// tools.status - 获取后台工具状态
async fn handle_tools_status(msg: &ClientMessage) -> ServerMessage {
    let background_tool_id = msg.payload.get("background_tool_id").and_then(|v| v.as_str());

    match background_tool_id {
        Some(bg_id) => {
            let registry = get_background_tool_registry();
            match registry {
                Some(reg) => {
                    match reg.get_status_info(bg_id).await {
                        Some(info) => ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::to_value(&info).unwrap_or(serde_json::Value::Null)),
                        None => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError, "Background tool not found")
                    }
                }
                None => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError, "BackgroundToolRegistry not initialized")
            }
        }
        None => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Missing background_tool_id")
    }
}

/// tools.list_running - 列出所有正在运行的后台工具
async fn handle_tools_list_running(msg: &ClientMessage) -> ServerMessage {
    let registry = get_background_tool_registry();
    match registry {
        Some(reg) => {
            let running = reg.list_running().await;
            ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                "tools": running,
                "total": running.len()
            }))
        }
        None => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError, "BackgroundToolRegistry not initialized")
    }
}