//! Agent 相关方法实现

use crate::ws::message::*;
use crate::config::get_workspace_root;
use crate::run_registry::get_run_registry;
use crate::ws::handler::SubscriptionTracker;
use artifacttrace_core::Agent;
use std::path::PathBuf;
use std::fs;

/// 获取 task 下的 .at/run 目录路径
fn get_task_at_run_dir(workspace_root: &PathBuf, task_id: &str) -> PathBuf {
    workspace_root.join("tasks").join(task_id).join(".at").join("run")
}

/// 从 trace.jsonl 解析 agent_id
fn parse_agent_id_from_trace(trace_path: &PathBuf) -> String {
    if let Ok(content) = fs::read_to_string(trace_path) {
        for line in content.lines() {
            if let Ok(json) = serde_json::from_str::<serde_json::Value>(line) {
                if let Some(agent_id) = json.get("agent_id").and_then(|a| a.as_str()) {
                    return agent_id.to_string();
                }
            }
        }
    }
    String::new()
}

/// 处理 agents.xxx 方法
pub async fn handle_agents(msg: &ClientMessage) -> ServerMessage {
    match msg.msg_type.as_str() {
        MSG_AGENTS_LIST => handle_agents_list(msg),
        MSG_AGENTS_GET => handle_agents_get(msg),
        MSG_AGENTS_CREATE => handle_agents_create(msg),
        MSG_AGENTS_UPDATE => handle_agents_update(msg),
        MSG_AGENTS_DELETE => handle_agents_delete(msg),
        MSG_AGENTS_HISTORY => handle_agents_history(msg),
        _ => ServerMessage::error_str(&msg.msg_type, msg.id.clone(), ErrorCode::MethodNotFound.as_str(), "Unknown agent method"),
    }
}

/// 处理 agents.xxx 方法（带订阅支持）
pub async fn handle_agents_with_sub(
    msg: &ClientMessage,
    event_tx: &tokio::sync::mpsc::Sender<crate::run_registry::TaskMessage>,
    subscription_tracker: &SubscriptionTracker,
) -> ServerMessage {
    match msg.msg_type.as_str() {
        MSG_AGENTS_LIST => handle_agents_list(msg),
        MSG_AGENTS_GET => handle_agents_get(msg),
        MSG_AGENTS_CREATE => handle_agents_create(msg),
        MSG_AGENTS_UPDATE => handle_agents_update(msg),
        MSG_AGENTS_DELETE => handle_agents_delete(msg),
        MSG_AGENTS_HISTORY => handle_agents_history(msg),
        MSG_AGENTS_SUBSCRIBE => handle_agents_subscribe(msg, event_tx, subscription_tracker).await,
        MSG_AGENTS_UNSUBSCRIBE => {
            ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                "unsubscribed": true
            }))
        },
        _ => ServerMessage::error_str(&msg.msg_type, msg.id.clone(), ErrorCode::MethodNotFound.as_str(), "Unknown agent method"),
    }
}

/// agents.subscribe - 订阅 Agent 的执行事件
async fn handle_agents_subscribe(
    msg: &ClientMessage,
    event_tx: &tokio::sync::mpsc::Sender<crate::run_registry::TaskMessage>,
    subscription_tracker: &SubscriptionTracker,
) -> ServerMessage {
    let params: Result<AgentsSubscribeParams, _> = msg.parse_payload();

    match params {
        Ok(p) => {
            // task_id 格式：agent:{agent_id} 或真实 task_id
            let task_id = match p.task_id {
                Some(tid) if tid.starts_with("agent:") => tid,
                Some(tid) => tid,  // task mode - use actual task_id
                None => format!("agent:{}", p.agent_id),  // agent mode
            };

            let registry = get_run_registry();

            // 检查是否已有 Task 级别订阅
            if subscription_tracker.is_task_subscribed(&task_id).await {
                return ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                    "subscribed": true,
                    "message": "Already subscribed at task level"
                }));
            }

            // 尝试订阅特定 agent
            if let Some(mut rx) = registry.subscribe(&task_id, &p.agent_id).await {
                let tx = event_tx.clone();
                let task_id_clone = task_id.clone();
                let agent_id = p.agent_id.clone();

                tokio::spawn(async move {
                    tracing::info!("Started agent event subscription for ({}, {})", task_id_clone, agent_id);
                    while let Ok(event) = rx.recv().await {
                        if tx.send(crate::run_registry::TaskMessage::TraceEvent(event)).await.is_err() {
                            break;
                        }
                    }
                    tracing::info!("Stopped agent event subscription for ({}, {})", task_id_clone, agent_id);
                });

                ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                    "subscribed": true
                }))
            } else {
                // Run 不存在，但仍然返回成功（等待 run 启动）
                ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                    "subscribed": true,
                    "message": "Subscription registered, waiting for run to start"
                }))
            }
        }
        Err(_) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid parameters. Required: agent_id"),
    }
}

/// agents.list - 列出所有 Agent
fn handle_agents_list(msg: &ClientMessage) -> ServerMessage {
    tracing::info!("=== agents.list START === id={:?}", msg.id);

    let workspace_root = get_workspace_root();
    tracing::info!("agents.list: workspace_root={}", workspace_root.display());

    let agents_dir = workspace_root.join("agents");
    tracing::info!("agents.list: agents_dir={}", agents_dir.display());

    if !agents_dir.exists() {
        tracing::info!("agents.list: agents_dir does not exist, returning empty list");
        return ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
            "agents": []
        }));
    }

    let mut agents = Vec::new();

    // 扫描 agents 目录
    if let Ok(entries) = fs::read_dir(&agents_dir) {
        tracing::info!("agents.list: scanning agents_dir entries");
        for entry in entries.flatten() {
            let agent_dir = entry.path();
            if agent_dir.is_dir() {
                if let Some(agent) = load_agent_from_dir(&agent_dir) {
                    tracing::info!("agents.list: loaded agent {} from {}", agent.id, agent_dir.display());
                    agents.push(agent_to_summary(&agent));
                }
            }
        }
    }

    tracing::info!("agents.list: found {} agents", agents.len());

    // 按创建时间倒序
    agents.sort_by(|a, b| {
        let a_time = a.get("created_at").and_then(|v| v.as_str()).unwrap_or("");
        let b_time = b.get("created_at").and_then(|v| v.as_str()).unwrap_or("");
        b_time.cmp(a_time)
    });

    tracing::info!("agents.list: sending success response with {} agents", agents.len());
    ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
        "agents": agents
    }))
}

/// agents.get - 获取 Agent 详情
fn handle_agents_get(msg: &ClientMessage) -> ServerMessage {
    let params: Result<AgentsGetParams, _> = msg.parse_payload();

    match params {
        Ok(p) => {
            let workspace_root = get_workspace_root();
            let agent_dir = workspace_root.join("agents").join(&p.agent_id);

            match load_agent_from_dir(&agent_dir) {
                Some(agent) => ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                    "agent": agent_to_json(&agent, &agent_dir)
                })),
                None => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::AgentNotFound, &format!("Agent {} not found", p.agent_id)),
            }
        }
        Err(_) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid parameters. Required: agent_id"),
    }
}

/// agents.create - 创建 Agent
fn handle_agents_create(msg: &ClientMessage) -> ServerMessage {
    let params: Result<AgentsCreateParams, _> = msg.parse_payload();

    match params {
        Ok(p) => {
            let workspace_root = get_workspace_root();
            // 目录名直接使用 name 的 slug 形式
            let agent_id = slugify_name(&p.name);

            // 创建 Agent 目录
            let agent_dir = workspace_root.join("agents").join(&agent_id);
            if agent_dir.exists() {
                return ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::AgentAlreadyExists, &format!("Agent {} already exists", agent_id));
            }

            // 创建 Agent 对象
            let mut agent = Agent::new(&agent_id, &p.name);
            agent.description = p.description;
            agent.avatar = p.avatar;
            if let Some(default_model) = p.default_model {
                agent.default_model = Some(default_model);
            }
            if let Some(tool_permissions) = p.tool_permissions {
                agent.tool_permissions = tool_permissions;
            }

            // 创建目录和文件
            if let Err(e) = create_agent_dir(&agent_dir, &agent) {
                return ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::WorkspaceError, &format!("Failed to create agent: {}", e));
            }

            ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                "agent": agent_to_json(&agent, &agent_dir)
            }))
        }
        Err(_) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid parameters. Required: name"),
    }
}

/// agents.update - 更新 Agent
fn handle_agents_update(msg: &ClientMessage) -> ServerMessage {
    let params: Result<AgentsUpdateParams, _> = msg.parse_payload();

    match params {
        Ok(p) => {
            let workspace_root = get_workspace_root();
            let agent_dir = workspace_root.join("agents").join(&p.agent_id);

            // 加载现有 Agent
            let mut agent = match load_agent_from_dir(&agent_dir) {
                Some(a) => a,
                None => return ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::AgentNotFound, &format!("Agent {} not found", p.agent_id)),
            };

            // 更新字段
            if let Some(name) = p.name {
                agent.name = name;
            }
            if let Some(description) = p.description {
                agent.description = Some(description);
            }
            if let Some(avatar) = p.avatar {
                agent.avatar = Some(avatar);
            }
            if let Some(default_model) = p.default_model {
                agent.default_model = Some(default_model);
            }
            if let Some(tool_permissions) = p.tool_permissions {
                agent.tool_permissions = tool_permissions;
            }

            // 保存更新
            let agent_json_path = agent_dir.join("agent.json");
            match serde_json::to_string_pretty(&agent) {
                Ok(json) => {
                    if let Err(e) = fs::write(&agent_json_path, json) {
                        return ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::WorkspaceError, &format!("Failed to save agent: {}", e));
                    }
                }
                Err(e) => {
                    return ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError, &format!("Failed to serialize agent: {}", e));
                }
            }

            ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                "agent": agent_to_json(&agent, &agent_dir)
            }))
        }
        Err(_) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid parameters. Required: agent_id"),
    }
}

/// agents.delete - 删除 Agent（移到 trash 目录）
fn handle_agents_delete(msg: &ClientMessage) -> ServerMessage {
    let params: Result<AgentsDeleteParams, _> = msg.parse_payload();

    match params {
        Ok(p) => {
            let workspace_root = get_workspace_root();
            let agent_dir = workspace_root.join("agents").join(&p.agent_id);

            if !agent_dir.exists() {
                return ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::AgentNotFound, &format!("Agent {} not found", p.agent_id));
            }

            // 移动到 trash 目录而不是直接删除
            let trash_dir = workspace_root.join("trash").join("agents");
            if let Err(e) = fs::create_dir_all(&trash_dir) {
                return ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::WorkspaceError, &format!("Failed to create trash directory: {}", e));
            }

            // 添加时间戳后缀避免冲突
            let timestamp = chrono::Utc::now().format("%Y%m%d-%H%M%S");
            let trashed_name = format!("{}.{}", p.agent_id, timestamp);
            let trashed_path = trash_dir.join(&trashed_name);

            match fs::rename(&agent_dir, &trashed_path) {
                Ok(_) => ServerMessage::success_empty(&msg.msg_type, msg.id.clone()),
                Err(e) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::WorkspaceError, &format!("Failed to move agent to trash: {}", e)),
            }
        }
        Err(_) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid parameters. Required: agent_id"),
    }
}

// ============================================================================
// 辅助函数
// ============================================================================

/// 从目录加载 Agent
fn load_agent_from_dir(dir: &PathBuf) -> Option<Agent> {
    let agent_json_path = dir.join("agent.json");
    if !agent_json_path.exists() {
        return None;
    }

    let content = fs::read_to_string(&agent_json_path).ok()?;
    serde_json::from_str(&content).ok()
}

/// 创建 Agent 目录和相关文件
fn create_agent_dir(dir: &PathBuf, agent: &Agent) -> Result<(), String> {
    // 创建目录
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;

    // 写入 agent.json
    let json = serde_json::to_string_pretty(agent).map_err(|e| e.to_string())?;
    fs::write(dir.join("agent.json"), json).map_err(|e| e.to_string())?;

    // 从 workspace 目录下的 templates 目录复制 AGENTS.md 和 TOOLS.md
    let workspace_root = get_workspace_root();
    let template_dir = workspace_root.join("templates");

    for filename in &["AGENTS.md", "TOOLS.md"] {
        let template_path = template_dir.join(filename);
        let dest_path = dir.join(filename);

        if template_path.exists() {
            if let Ok(content) = fs::read_to_string(&template_path) {
                fs::write(&dest_path, content).map_err(|e| e.to_string())?;
                tracing::info!(template = %template_path.display(), dest = %dest_path.display(), "Copied template file");
            }
        } else {
            // 如果模板不存在，创建空文件
            tracing::warn!(template = %template_path.display(), "Template file not found, creating empty file");
            fs::write(&dest_path, "").map_err(|e| e.to_string())?;
        }
    }

    // 创建 memory 目录
    fs::create_dir_all(dir.join("memory")).map_err(|e| e.to_string())?;

    // 创建 run 目录
    fs::create_dir_all(dir.join("run")).map_err(|e| e.to_string())?;

    Ok(())
}

/// Agent 转摘要 JSON（用于 list）
fn agent_to_summary(agent: &Agent) -> serde_json::Value {
    serde_json::json!({
        "id": agent.id,
        "name": agent.name,
        "description": agent.description,
        "avatar": agent.avatar,
        "defaultModel": agent.default_model,
        "toolPermissions": agent.tool_permissions,
        "createdAt": agent.metadata.created_at.map(|t| t.to_rfc3339())
    })
}

/// Agent 转完整 JSON（用于 get）
fn agent_to_json(agent: &Agent, agent_dir: &PathBuf) -> serde_json::Value {
    let has_agents_md = agent_dir.join("AGENTS.md").exists();
    let has_tools_md = agent_dir.join("TOOLS.md").exists();

    serde_json::json!({
        "id": agent.id,
        "name": agent.name,
        "description": agent.description,
        "avatar": agent.avatar,
        "defaultModel": agent.default_model,
        "toolPermissions": agent.tool_permissions,
        "metadata": {
            "version": agent.metadata.version,
            "createdAt": agent.metadata.created_at.map(|t| t.to_rfc3339()),
            "createdBy": agent.metadata.created_by
        },
        "hasAgentsMd": has_agents_md,
        "hasToolsMd": has_tools_md
    })
}

/// 将名称转为 URL 友好的 slug
fn slugify_name(name: &str) -> String {
    name.to_lowercase()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() {
                c
            } else {
                '-'
            }
        })
        .collect::<String>()
        .split('-')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

/// agents.history - 获取 Agent 的历史 runs
fn handle_agents_history(msg: &ClientMessage) -> ServerMessage {
    let params: Result<AgentsHistoryParams, _> = msg.parse_payload();

    match params {
        Ok(p) => {
            let workspace_root = get_workspace_root();
            let agent_dir = workspace_root.join("agents").join(&p.agent_id);

            if !agent_dir.exists() {
                return ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::AgentNotFound, &format!("Agent {} not found", p.agent_id));
            }

            if let Some(run_id) = &p.run_id {
                // 返回指定 run 的详细消息 - 需要查找 run 所属的 task
                let run_dir = find_run_dir(&workspace_root, run_id);
                if !run_dir.exists() {
                    return ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::RunNotFound, &format!("Run {} not found", run_id));
                }

                let messages = parse_run_messages(&run_dir);
                ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                    "run_id": run_id,
                    "messages": messages
                }))
            } else {
                // 返回所有历史 runs 列表（过滤当前 agent）
                let runs = list_agent_runs(&workspace_root, &p.agent_id);
                ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                    "runs": runs
                }))
            }
        }
        Err(_) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid parameters. Required: agent_id"),
    }
}

/// 查找 run 目录
fn find_run_dir(workspace_root: &PathBuf, run_id: &str) -> PathBuf {
    let tasks_dir = workspace_root.join("tasks");
    if let Ok(entries) = fs::read_dir(&tasks_dir) {
        for entry in entries.flatten() {
            let task_dir = entry.path();
            if task_dir.is_dir() {
                let run_dir = task_dir.join(".at").join("run").join(run_id);
                if run_dir.exists() {
                    return run_dir;
                }
            }
        }
    }
    PathBuf::new()
}

/// 列出 Agent 的所有 runs - 遍历 tasks/{task_id}/.at/run/ 查找
fn list_agent_runs(workspace_root: &PathBuf, agent_id: &str) -> Vec<serde_json::Value> {
    let tasks_dir = workspace_root.join("tasks");
    let mut runs = Vec::new();

    if !tasks_dir.exists() {
        return runs;
    }

    if let Ok(task_entries) = fs::read_dir(&tasks_dir) {
        for task_entry in task_entries.flatten() {
            let task_dir = task_entry.path();
            if task_dir.is_dir() {
                let at_run_dir = task_dir.join(".at").join("run");
                if at_run_dir.exists() {
                    if let Ok(run_entries) = fs::read_dir(&at_run_dir) {
                        for run_entry in run_entries.flatten() {
                            let run_dir = run_entry.path();
                            if run_dir.is_dir() {
                                let trace_path = run_dir.join("trace.jsonl");
                                if trace_path.exists() {
                                    // 检查 agent_id 是否匹配
                                    let trace_agent_id = parse_agent_id_from_trace(&trace_path);
                                    if trace_agent_id == agent_id {
                                        let run_id = run_dir.file_name().unwrap().to_string_lossy().to_string();
                                        let summary_path = run_dir.join("SUMMARY.txt");

                                        // 解析 run 基本信息
                                        let (status, created_at) = parse_run_status(&trace_path);

                                        // 从 SUMMARY.txt 提取用户消息预览
                                        let preview = if summary_path.exists() {
                                            if let Ok(content) = fs::read_to_string(&summary_path) {
                                                // 提取 [User] 后的第一行作为预览
                                                content.lines()
                                                    .skip_while(|line| !line.starts_with("[User]"))
                                                    .nth(0)
                                                    .map(|line| line.replace("[User] ", ""))
                                                    .map(|s| if s.chars().count() > 100 { format!("{}...", s.chars().take(100).collect::<String>()) } else { s })
                                                    .unwrap_or_default()
                                            } else {
                                                String::new()
                                            }
                                        } else {
                                            String::new()
                                        };

                                        runs.push(serde_json::json!({
                                            "id": run_id,
                                            "status": status,
                                            "preview": preview,
                                            "created_at": created_at
                                        }));
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // 按创建时间倒序
    runs.sort_by(|a, b| {
        let a_time = a.get("created_at").and_then(|v| v.as_str()).unwrap_or("");
        let b_time = b.get("created_at").and_then(|v| v.as_str()).unwrap_or("");
        b_time.cmp(a_time)
    });

    runs
}

/// 解析 run 状态
fn parse_run_status(trace_path: &PathBuf) -> (String, Option<String>) {
    if !trace_path.exists() {
        return ("pending".to_string(), None);
    }

    let content = match fs::read_to_string(trace_path) {
        Ok(c) => c,
        Err(_) => return ("pending".to_string(), None),
    };

    let mut status = "pending".to_string();
    let mut created_at: Option<String> = None;

    for line in content.lines() {
        if line.is_empty() { continue; }

        if let Ok(json) = serde_json::from_str::<serde_json::Value>(line) {
            let event_type = json.get("event_type").and_then(|v| v.as_str()).unwrap_or("");

            match event_type {
                "run_started" => {
                    status = "completed".to_string(); // 默认假设完成
                    if let Some(ts) = json.get("timestamp").and_then(|t| t.as_i64()) {
                        if let Some(dt) = chrono::DateTime::from_timestamp_millis(ts) {
                            created_at = Some(dt.to_rfc3339());
                        }
                    }
                }
                "run_completed" => {
                    status = "completed".to_string();
                }
                "run_failed" => {
                    status = "failed".to_string();
                }
                _ => {}
            }
        }
    }

    (status, created_at)
}

/// 解析 run 的消息历史
fn parse_run_messages(run_dir: &PathBuf) -> Vec<serde_json::Value> {
    let _trace_path = run_dir.join("trace.jsonl");
    let summary_path = run_dir.join("SUMMARY.txt");

    let mut messages: Vec<serde_json::Value> = Vec::new();

    // 从 SUMMARY.txt 提取用户消息和响应
    if summary_path.exists() {
        if let Ok(content) = fs::read_to_string(&summary_path) {
            let mut in_response = false;
            let mut response_lines: Vec<String> = Vec::new();

            for line in content.lines() {
                if line.starts_with("[User]") {
                    // 用户消息
                    let user_msg = line.replace("[User] ", "");
                    messages.push(serde_json::json!({
                        "role": "user",
                        "content": user_msg
                    }));
                } else if line.starts_with("[Response]") {
                    in_response = true;
                } else if line.starts_with("───") || line.starts_with("═══") {
                    if in_response && !response_lines.is_empty() {
                        // 结束响应
                        messages.push(serde_json::json!({
                            "role": "assistant",
                            "content": response_lines.join("\n")
                        }));
                        response_lines.clear();
                        in_response = false;
                    }
                } else if in_response {
                    response_lines.push(line.to_string());
                }
            }

            // 处理最后可能的响应
            if !response_lines.is_empty() {
                messages.push(serde_json::json!({
                    "role": "assistant",
                    "content": response_lines.join("\n")
                }));
            }
        }
    }

    messages
}