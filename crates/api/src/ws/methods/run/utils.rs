//! Run 模块工具函数

use std::path::PathBuf;

use artifacttrace_core::Agent;
use artifacttrace_llm::{ChatMessage, LlmProvider, OpenAiProvider, ToolCallRequest};
use std::sync::Arc;

use crate::config::get_workspace_root;

// ============================================================================
// 路径相关函数
// ============================================================================

/// 获取 task 下的 .at/run 目录路径
pub fn get_task_at_run_dir(workspace_root: &PathBuf, task_id: &str) -> PathBuf {
    workspace_root.join("tasks").join(task_id).join(".at").join("run")
}

/// 获取指定 run 的目录路径（task 模式）
pub fn get_run_dir(workspace_root: &PathBuf, task_id: &str, run_id: &str) -> PathBuf {
    get_task_at_run_dir(workspace_root, task_id).join(run_id)
}

/// 获取 agent 下的 run 目录路径
pub fn get_agent_at_run_dir(workspace_root: &PathBuf, agent_id: &str) -> PathBuf {
    workspace_root.join("agents").join(agent_id).join("run")
}

/// 获取指定 run 的目录路径（agent 模式）
pub fn get_agent_run_dir(workspace_root: &PathBuf, agent_id: &str, run_id: &str) -> PathBuf {
    get_agent_at_run_dir(workspace_root, agent_id).join(run_id)
}

/// 判断是否为 agent 模式
pub fn is_agent_mode(task_id: &str) -> bool {
    task_id.starts_with("agent:")
}

/// 从 agent:{agent_id} 格式中提取 agent_id
pub fn parse_agent_from_task_id(task_id: &str) -> Option<&str> {
    if task_id.starts_with("agent:") {
        Some(&task_id[6..])
    } else {
        None
    }
}

// ============================================================================
// ID 生成和提取
// ============================================================================

/// 生成 Run ID
pub fn generate_run_id() -> String {
    let uuid_str = uuid::Uuid::new_v4().to_string();
    let random_suffix = uuid_str.split('-').next().unwrap_or("0000");
    format!("run_{}_{}", chrono::Utc::now().format("%Y%m%d_%H%M%S"), &random_suffix[..4])
}

/// 从 inputs 中提取 prompt 摘要
pub fn extract_prompt_summary(inputs: &Option<serde_json::Value>) -> String {
    if let Some(inputs) = inputs {
        if let Some(prompt) = inputs.get("prompt").and_then(|p| p.as_str()) {
            // 截取前 100 个字符作为摘要
            let chars: Vec<char> = prompt.chars().take(100).collect();
            let summary: String = chars.into_iter().collect();
            if summary.len() < prompt.len() {
                format!("{}...", summary)
            } else {
                summary
            }
        } else {
            inputs.to_string()
        }
    } else {
        String::new()
    }
}

/// 从 inputs 中提取用户消息
///
/// 支持多种格式：
/// - `{"prompt": "..."}` - 普通用户消息
/// - `{"child_result": "..."}` - callagent 返回的结果
/// - 直接字符串
pub fn extract_user_message(inputs: &serde_json::Value) -> String {
    // 普通用户消息
    if let Some(prompt) = inputs.get("prompt").and_then(|p| p.as_str()) {
        return prompt.to_string();
    }
    // callagent 返回的结果
    if let Some(child_result) = inputs.get("child_result").and_then(|r| r.as_str()) {
        return child_result.to_string();
    }
    // 直接字符串
    if inputs.is_string() {
        return inputs.as_str().unwrap_or("").to_string();
    }
    String::new()
}

// ============================================================================
// Agent 和 LLM 相关
// ============================================================================

/// 加载 Agent
pub fn load_agent(workspace_root: &PathBuf, agent_id: &str) -> Result<Agent, String> {
    let agent_json = workspace_root.join("agents").join(agent_id).join("agent.json");

    if !agent_json.exists() {
        return Err(format!("Agent {} not found", agent_id));
    }

    let content = std::fs::read_to_string(&agent_json)
        .map_err(|e| format!("Failed to read agent.json: {}", e))?;

    let agent: Agent = serde_json::from_str(&content)
        .map_err(|e| format!("Failed to parse agent.json: {}", e))?;

    Ok(agent)
}

/// 创建 LLM Provider
pub fn create_llm_provider(workspace_root: &PathBuf) -> Result<Arc<dyn LlmProvider>, String> {
    use artifacttrace_core::Settings;

    // settings.json 应该在 workspace_root/.at/ 目录下
    let settings_path = workspace_root.join(".at").join("settings.json");
    if !settings_path.exists() {
        return Err(format!("settings.json not found at {:?}", settings_path));
    }

    let settings = Settings::from_file(&settings_path)
        .map_err(|e| format!("Failed to load settings: {}", e))?;

    let default_model = settings.default_model
        .as_ref()
        .ok_or("No default model configured in settings.json")?;

    let parts: Vec<&str> = default_model.splitn(2, '/').collect();
    if parts.len() != 2 {
        return Err(format!("Invalid default model format: {}. Expected: provider/modelId", default_model));
    }

    let provider_name = parts[0];
    let model_id = parts[1];

    let (provider, _model_def) = settings.get_model(provider_name, model_id)
        .ok_or_else(|| format!("Model {}/{} not found in settings", provider_name, model_id))?;

    let llm = OpenAiProvider::new(
        provider.base_url.clone(),
        provider.api_key.clone(),
        model_id.to_string(),
    );

    Ok(Arc::new(llm))
}

// ============================================================================
// 其他工具函数
// ============================================================================

/// 截断文本
pub fn truncate_text(text: &str, max_len: usize) -> String {
    if text.chars().count() <= max_len {
        text.to_string()
    } else {
        format!("{}... (truncated)", text.chars().take(max_len).collect::<String>())
    }
}

/// 根据 agent_id 获取 agent 名称
pub fn get_agent_name_by_id(agent_id: &str) -> String {
    // 尝试加载 agent 配置获取名称
    let workspace_root = get_workspace_root();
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

/// 生成 SUMMARY.txt
pub fn generate_summary(
    run_id: &str,
    agent_id: &str,
    user_message: &str,
    tool_steps: &[artifacttrace_executor::runner::ToolStep],
    output: &str,
    status: &artifacttrace_core::RunStatus,
    error_msg: &Option<String>,
    caller_agent_id: Option<&str>,
) -> String {
    let status_icon = match status {
        artifacttrace_core::RunStatus::Completed => "✓",
        artifacttrace_core::RunStatus::Failed => "✗",
        _ => "○",
    };

    // Determine caller label: [User] or [CallerAgentName]
    let caller_label = if let Some(caller) = caller_agent_id {
        format!("[{}]", caller)
    } else {
        "[User]".to_string()
    };

    let mut summary = format!(
r#"════════════════════════════════════════════════════════════
Run: {}
Agent: {} | Status: {} {}
════════════════════════════════════════════════════════════

{} {}
"#,
        run_id, agent_id, status_icon, format!("{:?}", status),
        caller_label,
        if user_message.chars().count() > 500 {
            format!("{}...", user_message.chars().take(500).collect::<String>())
        } else {
            user_message.to_string()
        }
    );

    // 添加工具调用
    if !tool_steps.is_empty() {
        summary.push_str("\n[Tool Calls]\n");
        for step in tool_steps {
            summary.push_str(&format!("  - {} ({})\n", step.tool_name, step.tool_call_id));
        }
    }

    // 添加输出
    if !output.is_empty() {
        summary.push_str("\n[Assistant]\n");
        if output.chars().count() > 2000 {
            summary.push_str(&format!("{}...\n", output.chars().take(2000).collect::<String>()));
        } else {
            summary.push_str(output);
            summary.push('\n');
        }
    }

    // 添加错误信息
    if let Some(err) = error_msg {
        summary.push_str(&format!("\n[Error]\n{}\n", err));
    }

    summary.push_str("\n════════════════════════════════════════════════════════════\n");
    summary
}

// ============================================================================
// 历史消息相关
// ============================================================================

/// 从之前的 runs 加载历史消息
///
/// # Arguments
/// * `at_run_dir` - run 目录路径
/// * `_task_id` - task ID
/// * `current_agent_id` - 当前运行的 agent ID（用于区分 workgroup 模式下的消息归属）
/// * `max_runs` - 最大 run 数量
/// * `filter_by_agent` - 是否按 agent 过滤（false 表示 workgroup 模式）
pub fn load_history_messages(
    at_run_dir: &PathBuf,
    _task_id: &str,
    current_agent_id: &str,
    max_runs: usize,
    filter_by_agent: bool,
    after_run_id: Option<&str>,  // 只加载在这个 run_id 之后的 run
) -> Vec<ChatMessage> {
    const DEFAULT_CONTEXT_LIMIT: usize = 50_000;
    const MAX_TOOL_CALL_ARGS: usize = 2000;
    const MAX_TOOL_RESULT: usize = 2000;
    const MAX_MESSAGE_CONTENT: usize = 5000;

    if !at_run_dir.exists() {
        tracing::debug!("load_history_messages: at_run_dir does not exist: {:?}", at_run_dir);
        return Vec::new();
    }

    // 收集所有 run 并按创建时间排序
    let mut run_dirs: Vec<(String, PathBuf, Option<String>, String)> = Vec::new();

    if let Ok(entries) = std::fs::read_dir(at_run_dir) {
        for entry in entries.flatten() {
            let run_dir = entry.path();
            if run_dir.is_dir() {
                let trace_path = run_dir.join("trace.jsonl");
                if trace_path.exists() {
                    let (_, trace_agent_id) = parse_task_agent_from_trace(&trace_path);

                    tracing::debug!(
                        "load_history_messages: checking run {}, trace_agent_id={}, current_agent_id={}, filter_by_agent={}",
                        run_dir.file_name().unwrap().to_string_lossy(),
                        trace_agent_id,
                        current_agent_id,
                        filter_by_agent
                    );

                    if !filter_by_agent || trace_agent_id == current_agent_id {
                        let run_id = run_dir.file_name().unwrap().to_string_lossy().to_string();
                        let created_at = get_run_created_at(&trace_path);
                        run_dirs.push((run_id, run_dir, created_at, trace_agent_id));
                    }
                }
            }
        }
    }

    tracing::debug!(
        "load_history_messages: collected {} runs, after_run_id={:?}",
        run_dirs.len(),
        after_run_id
    );

    // 按创建时间正序（旧的在前）
    run_dirs.sort_by(|a, b| {
        let a_time = a.2.as_deref().unwrap_or("");
        let b_time = b.2.as_deref().unwrap_or("");
        a_time.cmp(b_time)
    });

    // 如果指定了 after_run_id，只保留它之后的 run
    if let Some(after_id) = after_run_id {
        let after_index = run_dirs.iter().position(|(id, _, _, _)| id == after_id);
        if let Some(idx) = after_index {
            tracing::debug!("load_history_messages: filtering runs after {} (index {}), keeping {} runs", after_id, idx, run_dirs.len() - idx - 1);
            // 保留 after_run_id 之后的 run（即 idx+1 开始）
            run_dirs.drain(0..idx + 1);
        } else {
            tracing::debug!("load_history_messages: after_run_id {} not found, keeping all {} runs", after_id, run_dirs.len());
        }
    }

    // 限制数量（max_runs=0 表示不限制）
    if max_runs > 0 && run_dirs.len() > max_runs {
        run_dirs.drain(0..run_dirs.len() - max_runs);
    }

    let run_dirs_count = run_dirs.len();

    // 从每个 run 解析消息
    let mut messages = Vec::new();

    for (_run_id, run_dir, _, run_agent_id) in run_dirs {
        // workgroup 模式下需要知道当前 agent_id 来决定消息格式
        let current_agent: Option<&str> = if filter_by_agent {
            None  // one_on_one 模式，不需要区分
        } else {
            Some(current_agent_id)  // workgroup 模式，需要区分
        };
        let run_messages = parse_run_messages(&run_dir, run_agent_id.as_str(), current_agent, MAX_TOOL_CALL_ARGS, MAX_TOOL_RESULT, MAX_MESSAGE_CONTENT);
        messages.extend(run_messages);

        // 检查是否超过限制
        let total_chars: usize = messages.iter()
            .map(|m| m.content.as_ref().map(|c| c.len()).unwrap_or(0))
            .sum();
        if total_chars > DEFAULT_CONTEXT_LIMIT {
            break;
        }
    }

    tracing::debug!("load_history_messages: loaded {} messages from {} runs", messages.len(), run_dirs_count);

    messages
}

/// 从 agent 的 run 目录加载历史消息
pub fn load_agent_history_messages(agent_run_dir: &PathBuf, current_agent_id: &str, max_runs: usize) -> Vec<ChatMessage> {
    const DEFAULT_CONTEXT_LIMIT: usize = 50_000;
    const MAX_TOOL_CALL_ARGS: usize = 2000;
    const MAX_TOOL_RESULT: usize = 2000;
    const MAX_MESSAGE_CONTENT: usize = 5000;

    if !agent_run_dir.exists() {
        tracing::debug!("load_agent_history_messages: agent_run_dir does not exist: {:?}", agent_run_dir);
        return Vec::new();
    }

    // 收集所有 run
    let mut run_dirs: Vec<(String, PathBuf, Option<String>)> = Vec::new();

    if let Ok(entries) = std::fs::read_dir(agent_run_dir) {
        for entry in entries.flatten() {
            let run_dir = entry.path();
            if run_dir.is_dir() {
                let trace_path = run_dir.join("trace.jsonl");
                if trace_path.exists() {
                    let run_id = run_dir.file_name().unwrap().to_string_lossy().to_string();
                    let created_at = get_run_created_at(&trace_path);
                    run_dirs.push((run_id, run_dir, created_at));
                }
            }
        }
    }

    tracing::debug!(
        "load_agent_history_messages: collected {} runs from {:?}, max_runs={}",
        run_dirs.len(),
        agent_run_dir,
        max_runs
    );

    // 按创建时间正序
    run_dirs.sort_by(|a, b| {
        let a_time = a.2.as_deref().unwrap_or("");
        let b_time = b.2.as_deref().unwrap_or("");
        a_time.cmp(b_time)
    });

    // 限制数量（max_runs=0 表示不限制）
    if max_runs > 0 && run_dirs.len() > max_runs {
        run_dirs.drain(0..run_dirs.len() - max_runs);
    }

    let run_dirs_count = run_dirs.len();

    // 解析消息
    let mut messages = Vec::new();

    for (_run_id, run_dir, _) in run_dirs {
        // agent 模式下，消息都来自自己，不需要区分 workgroup
        let run_messages = parse_run_messages(&run_dir, current_agent_id, None, MAX_TOOL_CALL_ARGS, MAX_TOOL_RESULT, MAX_MESSAGE_CONTENT);
        messages.extend(run_messages);

        let total_chars: usize = messages.iter()
            .map(|m| m.content.as_ref().map(|c| c.len()).unwrap_or(0))
            .sum();
        if total_chars > DEFAULT_CONTEXT_LIMIT {
            break;
        }
    }

    tracing::debug!("load_agent_history_messages: loaded {} messages from {} runs", messages.len(), run_dirs_count);

    messages
}

/// 从单个 run 的 trace.jsonl 解析出 ChatMessage 列表
///
/// # Arguments
/// * `run_dir` - run 目录路径
/// * `message_agent_id` - 该消息来源的 agent ID（run 的 agent_id）
/// * `current_agent_id` - 当前运行的 agent ID（workgroup 模式下用于区分消息归属）
/// * `max_args_len` - 工具参数最大长度
/// * `max_result_len` - 工具结果最大长度
/// * `max_content_len` - 消息内容最大长度
fn parse_run_messages(
    run_dir: &PathBuf,
    message_agent_id: &str,
    current_agent_id: Option<&str>,
    max_args_len: usize,
    max_result_len: usize,
    max_content_len: usize,
) -> Vec<ChatMessage> {
    let trace_path = run_dir.join("trace.jsonl");
    let background_trace_path = run_dir.join("trace.background.jsonl");
    let mut messages = Vec::new();

    if !trace_path.exists() {
        return messages;
    }

    // 判断是否是 workgroup 模式（current_agent_id 有值）
    let is_workgroup = current_agent_id.is_some();

    // 判断这条消息是否来自当前 agent
    let is_own_message = current_agent_id
        .map(|current| current == message_agent_id)
        .unwrap_or(true);  // one_on_one 模式都视为自己的消息

    // 获取消息来源 agent 名称（用于 workgroup 模式显示）
    let message_agent_name = if is_workgroup && !message_agent_id.is_empty() {
        get_agent_name_by_id(message_agent_id)
    } else {
        String::new()
    };

    // 用于过滤重复的 user message
    let mut last_user_content: Option<String> = None;

    // 先收集所有事件（包括 background），按 timestamp 排序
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
                if let Some(inputs) = json.get("tail").and_then(|t| t.get("inputs")).and_then(|i| i.as_array()) {
                    for input in inputs {
                        let data_type = input.get("data_type").and_then(|v| v.as_str()).unwrap_or("");
                        let content = input.get("content").and_then(|c| c.as_str()).unwrap_or("");

                        if data_type == "user_input" && !content.is_empty() {
                            let truncated = truncate_text(content, max_content_len);

                            // workgroup 模式下过滤重复的 user message
                            if is_workgroup {
                                if last_user_content.as_deref() == Some(truncated.as_str()) {
                                    // 重复的 user message，跳过
                                    continue;
                                }
                                last_user_content = Some(truncated.clone());
                            }

                            // workgroup 模式下，用户消息也用 system role 包裹
                            if is_workgroup && !is_own_message {
                                messages.push(ChatMessage::system(&format!("群聊历史 - 用户消息：{}", truncated)));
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
                if let Some(outputs) = json.get("head").and_then(|h| h.get("outputs")).and_then(|o| o.as_array()) {
                    for output in outputs {
                        let data_type = output.get("data_type").and_then(|v| v.as_str()).unwrap_or("");
                        let content = output.get("content").and_then(|c| c.as_str()).unwrap_or("");

                        match data_type {
                            "text" if !content.is_empty() => {
                                let truncated = truncate_text(content, max_content_len);

                                if is_workgroup && !is_own_message {
                                    // 其他 agent 的消息：用 system role
                                    assistant_content = Some(format!("群聊历史 - [{}]：{}", message_agent_name, truncated));
                                } else {
                                    // 自己的消息：不加前缀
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
                                            serde_json::Value::String(truncate_text(args_str, max_args_len))
                                        });
                                    let tool_call_id = output.get("data_id").and_then(|v| v.as_str()).unwrap_or("").to_string();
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
                    // workgroup 模式下，其他 agent 的消息用 system role
                    if is_workgroup && !is_own_message {
                        messages.push(ChatMessage::system(&text));
                    } else {
                        messages.push(ChatMessage::assistant(text));
                    }
                }
            }
            "tool_call_completed" => {
                // workgroup 模式下，其他 agent 的 tool_result 不加载
                if is_workgroup && !is_own_message {
                    continue;
                }

                let tool_call_id = json.get("tool_call_id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let tool_name = json.get("tail")
                    .and_then(|t| t.get("algorithm"))
                    .and_then(|a| a.get("algo_id"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let result = json.get("head")
                    .and_then(|h| h.get("outputs"))
                    .and_then(|o| o.as_array())
                    .and_then(|arr| arr.iter().find(|o| o.get("data_type").and_then(|dt| dt.as_str()) == Some("tool_output")))
                    .and_then(|output| output.get("content").and_then(|c| c.as_str()))
                    .unwrap_or("")
                    .to_string();

                if !tool_call_id.is_empty() {
                    messages.push(ChatMessage::tool_result(&tool_call_id, &tool_name, truncate_text(&result, max_result_len)));
                }
            }
            "tool_call_failed" => {
                // workgroup 模式下，其他 agent 的 tool_result 不加载
                if is_workgroup && !is_own_message {
                    continue;
                }

                let tool_call_id = json.get("tool_call_id").and_then(|v| v.as_str()).unwrap_or("").to_string();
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
                    messages.push(ChatMessage::tool_result(&tool_call_id, &tool_name, format!("Error: {}", error)));
                }
            }
            // Background tool events - create system message (not tool_result pair)
            "background_tool_completed" | "background_tool_failed" | "background_tool_cancelled" => {
                // workgroup 模式下，其他 agent 的 background tool 结果不加载
                if is_workgroup && !is_own_message {
                    continue;
                }

                let bg_tool_id = json.get("background_tool_id").and_then(|v| v.as_str()).unwrap_or("").to_string();

                // 从 tail.configuration 获取工具名
                let tool_name = json.get("tail")
                    .and_then(|t| t.get("configuration"))
                    .and_then(|c| c.get("arguments"))
                    .and_then(|a| a.get("command"))
                    .and_then(|cmd| cmd.as_str())
                    .map(|cmd| truncate_text(cmd, 50))
                    .unwrap_or_else(|| {
                        // 尝试从 algorithm.algo_id 获取
                        json.get("tail")
                            .and_then(|t| t.get("algorithm"))
                            .and_then(|a| a.get("algo_id"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("background_tool")
                            .to_string()
                    });

                let status = match event_type {
                    "background_tool_completed" => "完成",
                    "background_tool_failed" => "失败",
                    "background_tool_cancelled" => "已取消",
                    _ => "结束",
                };

                // 获取耗时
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

                // 获取输出内容
                let output_content = json.get("head")
                    .and_then(|h| h.get("outputs"))
                    .and_then(|o| o.as_array())
                    .and_then(|arr| arr.iter().find(|o| o.get("data_type").and_then(|dt| dt.as_str()) == Some("tool_output")))
                    .and_then(|output| output.get("content").and_then(|c| c.as_str()))
                    .unwrap_or("");

                // 构造 system 消息
                let system_msg = if output_content.is_empty() {
                    format!("后台任务 [{}] {} ({}) ID: {}", tool_name, status, duration_str, bg_tool_id)
                } else {
                    let truncated_output = truncate_text(output_content, max_result_len);
                    format!("后台任务 [{}] {} ({}) ID: {}\n输出:\n{}", tool_name, status, duration_str, bg_tool_id, truncated_output)
                };

                messages.push(ChatMessage::system(&system_msg));
            }
            _ => {}
        }
    }

    messages
}

/// 从 trace.jsonl 解析 task_id 和 agent_id
fn parse_task_agent_from_trace(trace_path: &PathBuf) -> (String, String) {
    let events = read_trace_events(trace_path).unwrap_or_default();
    let mut task_id = String::new();
    let mut agent_id = String::new();

    for event in &events {
        if let Ok(json) = serde_json::from_str::<serde_json::Value>(event) {
            if task_id.is_empty() {
                if let Some(tid) = json.get("task_id").and_then(|t| t.as_str()) {
                    task_id = tid.to_string();
                }
            }
            if agent_id.is_empty() {
                if let Some(aid) = json.get("agent_id").and_then(|a| a.as_str()) {
                    agent_id = aid.to_string();
                }
            }
            if !task_id.is_empty() && !agent_id.is_empty() {
                break;
            }
        }
    }

    (task_id, agent_id)
}

/// 从 trace.jsonl 读取所有事件
fn read_trace_events(trace_path: &PathBuf) -> Result<Vec<String>, std::io::Error> {
    let content = std::fs::read_to_string(trace_path)?;
    Ok(content.lines().filter(|l| !l.is_empty()).map(|l| l.to_string()).collect())
}

/// 获取 run 创建时间
fn get_run_created_at(trace_path: &PathBuf) -> Option<String> {
    if !trace_path.exists() {
        return None;
    }

    if let Ok(content) = std::fs::read_to_string(trace_path) {
        for line in content.lines() {
            if line.is_empty() { continue; }
            if let Ok(json) = serde_json::from_str::<serde_json::Value>(line) {
                let event_type = json.get("event_type").and_then(|v| v.as_str()).unwrap_or("");
                if event_type == "run_started" {
                    return json.get("timestamp").and_then(|t| t.as_i64())
                        .and_then(|ts| chrono::DateTime::from_timestamp_millis(ts))
                        .map(|dt| dt.to_rfc3339());
                }
            }
        }
    }
    None
}