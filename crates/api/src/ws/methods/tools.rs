//! Tools 相关方法实现

use crate::ws::message::*;
use crate::run_registry::TaskMessage;
use artifacttrace_executor::mcp::manager::get_mcp_manager;
use artifacttrace_executor::get_tool_context_registry;
use artifacttrace_core::TraceEvent;
use tokio::sync::mpsc;

/// 内置工具列表
const BUILTIN_TOOLS: &[(&str, &str)] = &[
    ("read_file", "Read file contents"),
    ("write_file", "Write/create files"),
    ("apply_patch", "Apply precise edits"),
    ("shell", "Execute shell commands"),
    ("call_agent", "Delegate to sub-agent"),
    ("external_agent", "Manage external agent instances"),
    ("glob", "Find files by pattern"),
    ("list_dir", "List directory contents"),
    ("search_file", "Search in files"),
    ("copy_file", "Copy files"),
    ("move_file", "Move/rename files"),
    ("delete_file", "Delete files"),
    ("echo", "Echo text"),
    ("http", "HTTP requests"),
];

/// 处理 tools.xxx 方法
pub async fn handle_tools(msg: &ClientMessage, event_tx: &mpsc::Sender<TaskMessage>) -> ServerMessage {
    match msg.msg_type.as_str() {
        MSG_TOOLS_LIST => handle_tools_list(msg).await,
        MSG_TOOLS_CANCEL => handle_tools_cancel(msg, event_tx).await,
        MSG_TOOLS_SWITCH_ASYNC => handle_tools_switch_async(msg, event_tx).await,
        MSG_TOOLS_STATUS => handle_tools_status(msg).await,
        MSG_TOOLS_LIST_RUNNING => handle_tools_list_running(msg).await,
        _ => ServerMessage::error_str(&msg.msg_type, msg.id.clone(), ErrorCode::MethodNotFound.as_str(), "Unknown tools method"),
    }
}

/// tools.list - 获取可用工具列表
async fn handle_tools_list(msg: &ClientMessage) -> ServerMessage {
    let mut tools: Vec<serde_json::Value> = Vec::new();

    for (name, description) in BUILTIN_TOOLS {
        tools.push(serde_json::json!({
            "name": name,
            "description": description,
            "source": "builtin"
        }));
    }

    // 添加 MCP 工具
    let manager = get_mcp_manager();
    let mcp_tools = manager.get_all_cached_tools().await;
    for (_server_name, cached_tools) in mcp_tools {
        for tool in cached_tools {
            tools.push(serde_json::json!({
                "name": tool.prefixed_name,
                "description": tool.description,
                "source": "mcp"
            }));
        }
    }

    ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
        "tools": tools,
        "total": tools.len()
    }))
}

/// tools.cancel - 取消工具执行
/// 自动判断工具状态：
///   - 后台工具（is_async=true）：立即取消并发送 tool_context_cancelled 事件
///   - 前台工具（is_async=false）：立即取消，由 agentic_loop 发送事件
async fn handle_tools_cancel(msg: &ClientMessage, _event_tx: &mpsc::Sender<TaskMessage>) -> ServerMessage {
    let tool_call_id = msg.payload.get("tool_call_id").and_then(|v| v.as_str());
    let tool_context_id = msg.payload.get("tool_context_id").and_then(|v| v.as_str());

    let registry = get_tool_context_registry();
    match registry {
        Some(reg) => {
            // 先用 tool_context_id 查找，再用 tool_call_id 查找
            let tc_id = if let Some(tc_id) = tool_context_id {
                // 先验证是合法 tool_context_id；前端可能误传 tool_call_id 值，fallback 按 tool_call_id 查
                if reg.get(&tc_id).is_some() {
                    Some(tc_id.to_string())
                } else {
                    reg.get_status_info_by_tool_call_id(&tc_id)
                        .map(|info| info.tool_context_id)
                }
            } else if let Some(tc_id) = tool_call_id {
                reg.get_status_info_by_tool_call_id(tc_id)
                    .map(|info| info.tool_context_id)
            } else {
                return ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Missing tool_call_id or tool_context_id");
            };

            match tc_id {
                Some(tc_id) => {
                    // 获取 info 用于发送事件和判断状态
                    let _info = reg.get_status_info(&tc_id);

                    // 检查 is_async 状态，自动选择取消方式
                    let is_async = reg.is_async(&tc_id);

                    match is_async {
                        Some(true) => {
                            // 后台工具：使用 cancel_async，事件由 registry 内部发送
                            match reg.cancel_async(&tc_id) {
                                Ok(true) => ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                                    "cancelled": true,
                                    "tool_context_id": tc_id,
                                    "tool_call_id": tool_call_id,
                                    "is_async": true,
                                    "message": "Background tool cancelled. Event emitted."
                                })),
                                Err(e) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, &e),
                                Ok(false) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError, "Failed to cancel"),
                            }
                        }
                        Some(false) => {
                            // 前台工具：使用 cancel_foreground，不发送事件（agentic_loop 发送）
                            match reg.cancel_foreground(&tc_id) {
                                Ok(true) => ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                                    "cancelled": true,
                                    "tool_context_id": tc_id,
                                    "tool_call_id": tool_call_id,
                                    "is_async": false,
                                    "message": "Foreground tool cancelled. agentic_loop will emit event."
                                })),
                                Err(e) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, &e),
                                Ok(false) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError, "Failed to cancel"),
                            }
                        }
                        None => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError, "Tool not found")
                    }
                }
                None => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError, "Tool not found")
            }
        }
        None => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError, "ToolContextRegistry not initialized")
    }
}

/// tools.status - 获取工具状态
async fn handle_tools_status(msg: &ClientMessage) -> ServerMessage {
    let tool_context_id = msg.payload.get("tool_context_id").and_then(|v| v.as_str());

    match tool_context_id {
        Some(bg_id) => {
            let registry = get_tool_context_registry();
            match registry {
                Some(reg) => {
                    match reg.get_status_info(bg_id) {
                        Some(info) => ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::to_value(&info).unwrap_or(serde_json::Value::Null)),
                        None => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError, "Tool not found")
                    }
                }
                None => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError, "ToolContextRegistry not initialized")
            }
        }
        None => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Missing tool_context_id")
    }
}

/// tools.list_running - 列出运行中的工具
/// 支持可选筛选参数：task_id, persistent_only
async fn handle_tools_list_running(msg: &ClientMessage) -> ServerMessage {
    let registry = get_tool_context_registry();
    match registry {
        Some(reg) => {
            // 解析可选筛选参数
            let task_id = msg.payload.get("task_id").and_then(|v| v.as_str());
            let persistent_only = msg.payload.get("persistent_only").and_then(|v| v.as_bool()).unwrap_or(false);

            let running = reg.list_running_filtered(task_id, persistent_only);
            ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                "tools": running,
                "total": running.len()
            }))
        }
        None => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError, "ToolContextRegistry not initialized")
    }
}

/// tools.switch_async - 切换到异步执行模式（后台运行）
async fn handle_tools_switch_async(msg: &ClientMessage, event_tx: &mpsc::Sender<TaskMessage>) -> ServerMessage {
    let tool_call_id = msg.payload.get("tool_call_id").and_then(|v| v.as_str());
    let tool_context_id = msg.payload.get("tool_context_id").and_then(|v| v.as_str());

    let registry = get_tool_context_registry();
    match registry {
        Some(reg) => {
            // 先用 tool_context_id 查找，再用 tool_call_id 查找
            let tool_context_id_resolved = if let Some(tc_id) = tool_context_id {
                Some(tc_id.to_string())
            } else if let Some(tc_id) = tool_call_id {
                // 通过 tool_call_id 找到 tool_context_id
                reg.get_status_info_by_tool_call_id(tc_id)
                    .map(|info| info.tool_context_id)
            } else {
                return ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Missing tool_call_id or tool_context_id");
            };

            match tool_context_id_resolved {
                Some(tc_id) => {
                    // Call registry.switch_async_mode() to:
                    // 1. Set switch_to_background_flag = true
                    // 2. Emit tool_context_started event to trace.background.jsonl
                    let switched = reg.switch_async_mode(&tc_id);
                    if !switched {
                        return ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError, "Tool not found");
                    }

                    // Get status info for response
                    let info = reg.get_status_info(&tc_id);
                    match info {
                        Some(info) => send_tool_call_completed_and_response(msg, event_tx, &info).await,
                        None => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError, "Tool not found")
                    }
                }
                None => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError, "Tool not found")
            }
        }
        None => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError, "ToolContextRegistry not initialized")
    }
}

/// Send tool_call_completed to trace.jsonl and return response.
/// Note: tool_context_started is already emitted by registry.start_background_mode()
async fn send_tool_call_completed_and_response(
    msg: &ClientMessage,
    event_tx: &mpsc::Sender<TaskMessage>,
    info: &artifacttrace_executor::tool_context_registry::ToolContextStatusInfo,
) -> ServerMessage {
    let duration_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64 - info.start_time_ms;

    // Send tool_call_completed to trace.jsonl (tells agentic_loop tool is now in background)
    let completed_event = TraceEvent::tool_call_completed(
        &info.run_id,
        &info.agent_id,
        &info.tool_call_id,
        &info.tool_name,
        vec![],  // inputs
        vec![artifacttrace_core::DpmlDataRef::tool_output(
            &format!("Tool switched to background. tool_context_id: {}", info.tool_context_id)
        )],
        vec![],  // side_effects
        duration_ms,
    );
    let _ = event_tx.try_send(TaskMessage::TraceEvent(completed_event));

    ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
        "status": "switched_to_background",
        "tool_call_id": info.tool_call_id.clone(),
        "tool_context_id": info.tool_context_id.clone(),
        "message": "Tool is now running in background."
    }))
}