//! Trace parser - 从 trace.jsonl 解析 ChatMessage
//!
//! 解析 trace.jsonl 和 trace.background.jsonl 生成 LLM 可用的 ChatMessage

use std::path::PathBuf;

use artifacttrace_llm::{ChatMessage, ToolCallRequest};

// ============================================================================
// 常量配置
// ============================================================================

/// 工具参数最大长度
pub const MAX_TOOL_CALL_ARGS: usize = 2000;
/// 工具结果最大长度
pub const MAX_TOOL_RESULT: usize = 2000;
/// 消息内容最大长度
pub const MAX_MESSAGE_CONTENT: usize = 5000;

// ============================================================================
// Trace 解析
// ============================================================================

/// 从单个 run 的 trace.jsonl 解析出 ChatMessage 列表
///
/// # Arguments
/// * `run_dir` - run 目录路径
/// * `message_agent_id` - 该消息来源的 agent ID
/// * `current_agent_id` - 当前 agent ID（workgroup 模式）
pub fn parse_run_messages(
    run_dir: &PathBuf,
    message_agent_id: &str,
    current_agent_id: Option<&str>,
) -> Vec<ChatMessage> {
    let trace_path = run_dir.join("trace.jsonl");
    let background_trace_path = run_dir.join("trace.background.jsonl");
    let mut messages = Vec::new();

    if !trace_path.exists() {
        return messages;
    }

    // 判断是否是 workgroup 模式
    let is_workgroup = current_agent_id.is_some();

    // 判断这条消息是否来自当前 agent
    let is_own_message = current_agent_id
        .map(|current| current == message_agent_id)
        .unwrap_or(true);

    // 获取消息来源 agent 名称（用于 workgroup 模式显示）
    let message_agent_name = if is_workgroup && !message_agent_id.is_empty() {
        get_agent_name_by_id(message_agent_id)
    } else {
        String::new()
    };

    // 用于过滤重复的 user message
    let mut last_user_content: Option<String> = None;

    // 收集所有事件（包括 background），按 timestamp 排序
    let mut all_events: Vec<(i64, serde_json::Value)> = Vec::new();

    // 读取主 trace.jsonl
    if let Ok(content) = std::fs::read_to_string(&trace_path) {
        for line in content.lines() {
            if line.is_empty() { continue; }
            if let Ok(json) = serde_json::from_str::<serde_json::Value>(line) {
                let timestamp = json.get("timestamp").and_then(|t| t.as_i64()).unwrap_or(0);
                all_events.push((timestamp, json));
            }
        }
    }

    // 读取 background trace.jsonl 并合并
    if background_trace_path.exists() {
        if let Ok(content) = std::fs::read_to_string(&background_trace_path) {
            for line in content.lines() {
                if line.is_empty() { continue; }
                if let Ok(json) = serde_json::from_str::<serde_json::Value>(line) {
                    let timestamp = json.get("timestamp").and_then(|t| t.as_i64()).unwrap_or(0);
                    all_events.push((timestamp, json));
                }
            }
        }
    }

    // 按时间排序
    all_events.sort_by_key(|(ts, _)| *ts);

    // 处理事件
    let mut pending_tool_calls: Vec<ToolCallRequest> = Vec::new();
    let mut assistant_content: Option<String> = None;

    for (_timestamp, json) in all_events {
        let event_type = json.get("event_type").and_then(|v| v.as_str()).unwrap_or("");

        match event_type {
            "model_call_started" => {
                if let Some(inputs) = json.get("tail")
                    .and_then(|t| t.get("inputs"))
                    .and_then(|i| i.as_array())
                {
                    for input in inputs {
                        let data_type = input.get("data_type")
                            .and_then(|v| v.as_str())
                            .unwrap_or("");
                        let content = input.get("content")
                            .and_then(|c| c.as_str())
                            .unwrap_or("");

                        if data_type == "user_input" && !content.is_empty() {
                            let truncated = truncate_text(content, MAX_MESSAGE_CONTENT);

                            // workgroup 模式下过滤重复的 user message
                            if is_workgroup {
                                if last_user_content.as_deref() == Some(truncated.as_str()) {
                                    continue;
                                }
                                last_user_content = Some(truncated.clone());
                            }

                            // workgroup 模式下，用户消息也用 system role 包裹
                            if is_workgroup && !is_own_message {
                                messages.push(ChatMessage::system(
                                    &format!("群聊历史 - 用户消息：{}", truncated)
                                ));
                            } else {
                                messages.push(ChatMessage::user(truncated));
                            }
                        }
                    }
                }

                pending_tool_calls.clear();
                assistant_content = None;
            }
            "model_call_completed" => {
                if let Some(outputs) = json.get("head")
                    .and_then(|h| h.get("outputs"))
                    .and_then(|o| o.as_array())
                {
                    for output in outputs {
                        let data_type = output.get("data_type")
                            .and_then(|v| v.as_str())
                            .unwrap_or("");
                        let content = output.get("content")
                            .and_then(|c| c.as_str())
                            .unwrap_or("");

                        match data_type {
                            "text" if !content.is_empty() => {
                                let truncated = truncate_text(content, MAX_MESSAGE_CONTENT);

                                if is_workgroup && !is_own_message {
                                    assistant_content = Some(format!(
                                        "群聊历史 - [{}]：{}",
                                        message_agent_name, truncated
                                    ));
                                } else {
                                    assistant_content = Some(truncated);
                                }
                            }
                            "tool_call_request" => {
                                // workgroup 模式下，其他 agent 的 tool_call 不加载
                                if is_workgroup && !is_own_message {
                                    continue;
                                }

                                if let Some(paren_pos) = content.find('(') {
                                    let name = &content[..paren_pos];
                                    let args_str = &content[paren_pos+1..content.len().saturating_sub(1)];
                                    let args: serde_json::Value = serde_json::from_str(args_str)
                                        .unwrap_or_else(|_| {
                                            serde_json::Value::String(
                                                truncate_text(args_str, MAX_TOOL_CALL_ARGS)
                                            )
                                        });
                                    let tool_call_id = output.get("data_id")
                                        .and_then(|v| v.as_str())
                                        .unwrap_or("")
                                        .to_string();
                                    pending_tool_calls.push(ToolCallRequest {
                                        id: tool_call_id,
                                        name: name.to_string(),
                                        arguments: args,
                                    });
                                }
                            }
                            _ => {}
                        }
                    }
                }

                if !pending_tool_calls.is_empty() {
                    let tool_calls: Vec<ToolCallRequest> = pending_tool_calls.drain(..).collect();
                    let content = assistant_content.take().unwrap_or_default();
                    messages.push(ChatMessage::assistant_with_tool_calls(&content, tool_calls));
                } else if let Some(text) = assistant_content.take() {
                    if is_workgroup && !is_own_message {
                        messages.push(ChatMessage::system(&text));
                    } else {
                        messages.push(ChatMessage::assistant(text));
                    }
                }
            }
            "tool_call_completed" => {
                if is_workgroup && !is_own_message {
                    continue;
                }

                let tool_call_id = json.get("tool_call_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let tool_name = json.get("tail")
                    .and_then(|t| t.get("algorithm"))
                    .and_then(|a| a.get("algo_id"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let result = json.get("head")
                    .and_then(|h| h.get("outputs"))
                    .and_then(|o| o.as_array())
                    .and_then(|arr| arr.iter()
                        .find(|o| o.get("data_type")
                            .and_then(|dt| dt.as_str()) == Some("tool_output")))
                    .and_then(|output| output.get("content")
                        .and_then(|c| c.as_str()))
                    .unwrap_or("")
                    .to_string();

                if !tool_call_id.is_empty() {
                    messages.push(ChatMessage::tool_result(
                        &tool_call_id,
                        &tool_name,
                        truncate_text(&result, MAX_TOOL_RESULT)
                    ));
                }
            }
            "tool_call_failed" => {
                if is_workgroup && !is_own_message {
                    continue;
                }

                let tool_call_id = json.get("tool_call_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let tool_name = json.get("tail")
                    .and_then(|t| t.get("algorithm"))
                    .and_then(|a| a.get("algo_id"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let error = json.get("head")
                    .and_then(|h| h.get("error"))
                    .and_then(|e| e.as_str())
                    .unwrap_or("Unknown error")
                    .to_string();

                if !tool_call_id.is_empty() {
                    messages.push(ChatMessage::tool_result(
                        &tool_call_id,
                        &tool_name,
                        format!("Error: {}", error)
                    ));
                }
            }
            "tool_context_completed" | "tool_context_failed" | "tool_context_cancelled" => {
                if is_workgroup && !is_own_message {
                    continue;
                }

                let tool_context_id = json.get("tool_context_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();

                let tool_name = json.get("tail")
                    .and_then(|t| t.get("configuration"))
                    .and_then(|c| c.get("arguments"))
                    .and_then(|a| a.get("command"))
                    .and_then(|cmd| cmd.as_str())
                    .map(|cmd| truncate_text(cmd, 50))
                    .unwrap_or_else(|| {
                        json.get("tail")
                            .and_then(|t| t.get("algorithm"))
                            .and_then(|a| a.get("algo_id"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("tool_context")
                            .to_string()
                    });

                let status = match event_type {
                    "tool_context_completed" => "完成",
                    "tool_context_failed" => "失败",
                    "tool_context_cancelled" => "已取消",
                    _ => "结束",
                };

                let duration_ms = json.get("head")
                    .and_then(|h| h.get("duration_ms"))
                    .and_then(|d| d.as_i64())
                    .unwrap_or(0);
                let duration_str = if duration_ms < 1000 {
                    format!("{}ms", duration_ms)
                } else if duration_ms < 60000 {
                    format!("{}秒", duration_ms / 1000)
                } else {
                    format!("{}分{}秒", duration_ms / 60000, (duration_ms % 60000) / 1000)
                };

                let output_content = json.get("head")
                    .and_then(|h| h.get("outputs"))
                    .and_then(|o| o.as_array())
                    .and_then(|arr| arr.iter()
                        .find(|o| o.get("data_type")
                            .and_then(|dt| dt.as_str()) == Some("tool_output")))
                    .and_then(|output| output.get("content")
                        .and_then(|c| c.as_str()))
                    .unwrap_or("");

                let system_msg = if output_content.is_empty() {
                    format!(
                        "后台任务 [{}] {} ({}) ID: {}",
                        tool_name, status, duration_str, tool_context_id
                    )
                } else {
                    let truncated_output = truncate_text(output_content, MAX_TOOL_RESULT);
                    format!(
                        "后台任务 [{}] {} ({}) ID: {}\n输出:\n{}",
                        tool_name, status, duration_str, tool_context_id, truncated_output
                    )
                };

                messages.push(ChatMessage::system(&system_msg));
            }
            _ => {}
        }
    }

    messages
}

// ============================================================================
// 辅助函数
// ============================================================================

/// 截断文本
pub fn truncate_text(text: &str, max_len: usize) -> String {
    if text.chars().count() <= max_len {
        text.to_string()
    } else {
        format!(
            "{}... (truncated)",
            text.chars().take(max_len).collect::<String>()
        )
    }
}

/// 根据 agent_id 获取 agent 名称
pub fn get_agent_name_by_id(agent_id: &str) -> String {
    let workspace_root = crate::config::get_workspace_root();
    if let Ok(agent) = load_agent(&workspace_root, agent_id) {
        if agent.name.is_empty() {
            agent_id.to_string()
        } else {
            agent.name
        }
    } else {
        agent_id.to_string()
    }
}

/// 加载 agent 配置
pub fn load_agent(workspace_root: &PathBuf, agent_id: &str) -> Result<artifacttrace_core::Agent, String> {
    let agent_json = workspace_root.join("agents").join(agent_id).join("agent.json");

    if !agent_json.exists() {
        return Err(format!("Agent {} not found", agent_id));
    }

    let content = std::fs::read_to_string(&agent_json)
        .map_err(|e| format!("Failed to read agent.json: {}", e))?;

    let agent: artifacttrace_core::Agent = serde_json::from_str(&content)
        .map_err(|e| format!("Failed to parse agent.json: {}", e))?;

    Ok(agent)
}