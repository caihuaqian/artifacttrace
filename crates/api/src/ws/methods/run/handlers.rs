//! Run WebSocket 消息处理函数

use std::path::PathBuf;
use std::sync::Arc;

use artifacttrace_core::TraceEvent;
use artifacttrace_indexer::ArtifactStore;
use tokio::sync::mpsc;

use crate::config::get_workspace_root;
use crate::history::{estimate_text_tokens, estimate_messages_tokens};
use crate::run_registry::{get_run_registry, TaskMessage};
use crate::ws::handler::SubscriptionTracker;
use crate::ws::message::*;

use super::scheduler::start_scheduler;
use super::utils;

/// 初始化调度器（在服务器启动时调用一次）
pub fn init_scheduler(workspace_root: PathBuf) {
    start_scheduler(workspace_root);
}

/// 处理 runs.xxx 方法（无订阅）
pub async fn handle_runs(msg: &ClientMessage) -> ServerMessage {
    match msg.msg_type.as_str() {
        MSG_RUNS_LIST => handle_runs_list(msg),
        MSG_RUNS_GET => handle_runs_get(msg),
        MSG_RUNS_START => handle_runs_start(msg, None).await,
        MSG_RUNS_STOP => handle_runs_stop(msg).await,
        MSG_RUNS_DELETE => handle_runs_delete(msg).await,
        MSG_RUNS_HISTORY => handle_runs_history(msg),
        MSG_RUNS_TOKEN_STATS => handle_runs_token_stats(msg),
        MSG_RUNS_ESTIMATE => handle_runs_estimate(msg).await,
        MSG_RUNS_GET_QUEUE => handle_runs_get_queue(msg).await,
        MSG_RUNS_CANCEL_QUEUED => handle_runs_cancel_queued(msg).await,
        MSG_RUNS_CLEAR_QUEUE => handle_runs_clear_queue(msg).await,
        _ => ServerMessage::error_str(&msg.msg_type, msg.id.clone(), ErrorCode::MethodNotFound.as_str(), "Unknown run method"),
    }
}

/// 处理 runs.xxx 方法（带订阅支持）
pub async fn handle_runs_with_sub(
    msg: &ClientMessage,
    event_tx: &mpsc::Sender<TaskMessage>,
    subscription_tracker: &SubscriptionTracker,
) -> ServerMessage {
    match msg.msg_type.as_str() {
        MSG_RUNS_LIST => handle_runs_list(msg),
        MSG_RUNS_GET => handle_runs_get(msg),
        MSG_RUNS_START => handle_runs_start(msg, Some(event_tx)).await,
        MSG_RUNS_STOP => handle_runs_stop(msg).await,
        MSG_RUNS_DELETE => handle_runs_delete(msg).await,
        MSG_RUNS_HISTORY => handle_runs_history(msg),
        MSG_RUNS_TOKEN_STATS => handle_runs_token_stats(msg),
        MSG_RUNS_ESTIMATE => handle_runs_estimate(msg).await,
        MSG_RUNS_SUBSCRIBE => handle_runs_subscribe(msg, event_tx, subscription_tracker).await,
        MSG_RUNS_UNSUBSCRIBE => {
            ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                "unsubscribed": true
            }))
        }
        MSG_RUNS_GET_QUEUE => handle_runs_get_queue(msg).await,
        MSG_RUNS_CANCEL_QUEUED => handle_runs_cancel_queued(msg).await,
        MSG_RUNS_CLEAR_QUEUE => handle_runs_clear_queue(msg).await,
        _ => ServerMessage::error_str(&msg.msg_type, msg.id.clone(), ErrorCode::MethodNotFound.as_str(), "Unknown run method"),
    }
}

// ============================================================================
// 消息处理函数
// ============================================================================

/// runs.list - 列出所有 Run
fn handle_runs_list(msg: &ClientMessage) -> ServerMessage {
    let params: Result<RunsListParams, _> = msg.parse_payload();
    let workspace_root = get_workspace_root();

    if !workspace_root.exists() {
        return ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::WorkspaceNotInitialized, "Workspace not initialized");
    }

    let runs = match params {
        Ok(p) => {
            if let Some(task_id) = p.task_id {
                list_runs_for_task(&workspace_root, &task_id)
            } else {
                list_all_runs(&workspace_root)
            }
        }
        Err(_) => list_all_runs(&workspace_root),
    };

    ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
        "runs": runs
    }))
}

/// runs.get - 获取单个 Run 详情
fn handle_runs_get(msg: &ClientMessage) -> ServerMessage {
    let params: Result<RunsGetParams, _> = msg.parse_payload();

    match params {
        Ok(p) => {
            let workspace_root = get_workspace_root();

            if let Some((task_id, run_dir, agent_id)) = find_run_anywhere(&workspace_root, &p.run_id) {
                let trace_path = run_dir.join("trace.jsonl");
                let detail = parse_run_from_trace(&trace_path, &p.run_id, &task_id, &agent_id);
                ServerMessage::success(&msg.msg_type, msg.id.clone(), detail)
            } else {
                ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError, "Run not found")
            }
        }
        Err(_) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid parameters"),
    }
}

/// runs.start - 启动 Run（入队，立即返回）
async fn handle_runs_start(msg: &ClientMessage, _event_tx: Option<&mpsc::Sender<TaskMessage>>) -> ServerMessage {
    let params: Result<RunsStartParams, _> = msg.parse_payload();

    match params {
        Ok(request) => {
            let workspace_root = get_workspace_root();

            // 验证参数
            let mode = request.mode.as_deref().unwrap_or("task");
            let (task_id, agent_id) = match validate_request(&workspace_root, &request, mode) {
                Ok(ids) => ids,
                Err(e) => {
                    return ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, &e);
                }
            };

            // 入队
            let registry = get_run_registry();
            let queue_id = registry.enqueue(&task_id, &agent_id, request.clone()).await;

            // 发送 run_queued 事件
            let prompt_summary = utils::extract_prompt_summary(&request.inputs);
            let queued_event = TraceEvent::run_queued(&queue_id, &task_id, &agent_id, &prompt_summary);
            registry.publish(&task_id, &agent_id, queued_event).await;

            // 唤醒调度器
            registry.wakeup_scheduler();

            tracing::info!("Enqueued run.start for ({}, {}), queue_id={}", task_id, agent_id, queue_id);

            ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                "queue_id": queue_id,
                "status": "queued",
                "message": "Request enqueued, will start when agent is available"
            }))
        }
        Err(_) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid parameters"),
    }
}

/// runs.stop - 停止 Run
async fn handle_runs_stop(msg: &ClientMessage) -> ServerMessage {
    let params: Result<RunsStopParams, _> = msg.parse_payload();

    match params {
        Ok(p) => {
            let registry = get_run_registry();

            if registry.cancel_by_run_id(&p.run_id).await {
                ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                    "stopped": true,
                    "run_id": p.run_id
                }))
            } else {
                ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError, "Run not found or already completed")
            }
        }
        Err(_) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid parameters"),
    }
}

/// runs.delete - 删除 Run
async fn handle_runs_delete(msg: &ClientMessage) -> ServerMessage {
    let params: Result<RunsDeleteParams, _> = msg.parse_payload();

    match params {
        Ok(p) => {
            let workspace_root = get_workspace_root();

            if let Some((task_id, run_dir, _agent_id)) = find_run_anywhere(&workspace_root, &p.run_id) {
                // 删除 run 目录
                if let Err(e) = std::fs::remove_dir_all(&run_dir) {
                    return ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError, &format!("Failed to delete run: {}", e));
                }

                // 使 HistoryManager 缓存失效
                let history_manager = crate::history::get_history_manager();
                history_manager.invalidate_cache(&task_id).await;

                // 发送 run.deleted 事件
                let registry = get_run_registry();
                registry.publish_run_deleted(&task_id, &p.run_id).await;

                // 重新计算 stats 并发送 task.history_stats_updated 事件
                let stats = history_manager.get_history_stats(&task_id).await;
                registry.publish_history_stats(
                    &task_id,
                    stats.history_summary_tokens,
                    stats.history_messages_tokens,
                    stats.has_summary,
                    stats.recent_messages_count,
                ).await;

                ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                    "deleted": true,
                    "run_id": p.run_id,
                    "task_id": task_id
                }))
            } else {
                ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError, "Run not found")
            }
        }
        Err(_) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid parameters"),
    }
}

/// runs.subscribe - 订阅 Run 事件
async fn handle_runs_subscribe(
    msg: &ClientMessage,
    event_tx: &mpsc::Sender<TaskMessage>,
    subscription_tracker: &SubscriptionTracker,
) -> ServerMessage {
    let params: Result<RunsSubscribeParams, _> = msg.parse_payload();

    match params {
        Ok(p) => {
            let registry = get_run_registry();

            // 检查是否已有 Task 级别订阅
            if subscription_tracker.is_task_subscribed(&p.task_id).await {
                return ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                    "subscribed": true,
                    "message": "Already subscribed at task level"
                }));
            }

            // 尝试订阅特定 agent
            if let Some(mut rx) = registry.subscribe(&p.task_id, &p.agent_id).await {
                let tx = event_tx.clone();
                let task_id = p.task_id.clone();
                let agent_id = p.agent_id.clone();

                tokio::spawn(async move {
                    tracing::info!("Started run event subscription for ({}, {})", task_id, agent_id);
                    while let Ok(event) = rx.recv().await {
                        if tx.send(TaskMessage::TraceEvent(event)).await.is_err() {
                            break;
                        }
                    }
                    tracing::info!("Stopped run event subscription for ({}, {})", task_id, agent_id);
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
        Err(_) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid parameters"),
    }
}

/// runs.history - 获取历史 runs 列表
fn handle_runs_history(msg: &ClientMessage) -> ServerMessage {
    let params: Result<RunsHistoryParams, _> = msg.parse_payload();

    match params {
        Ok(p) => {
            let workspace_root = get_workspace_root();

            let (runs_dir, agent_filter) = if let Some(task_id) = &p.task_id {
                let dir = utils::get_task_at_run_dir(&workspace_root, task_id);
                (dir, p.agent_id.clone())
            } else if let Some(agent_id) = &p.agent_id {
                let dir = utils::get_agent_at_run_dir(&workspace_root, agent_id);
                (dir, None)
            } else {
                return ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Either task_id or agent_id is required");
            };

            let count = p.count.unwrap_or(20);
            let (runs, total) = list_history_runs_detail(&runs_dir, p.offset, count, agent_filter.as_deref());

            ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                "runs": runs,
                "total": total,
                "offset": p.offset,
                "count": count
            }))
        }
        Err(_) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid parameters"),
    }
}

/// runs.token_stats - 获取 token 统计
fn handle_runs_token_stats(msg: &ClientMessage) -> ServerMessage {
    #[derive(serde::Deserialize)]
    struct Params {
        task_id: String,
        agent_id: Option<String>,
    }

    let params: Result<Params, _> = msg.parse_payload();

    match params {
        Ok(p) => {
            let workspace_root = get_workspace_root();
            let (input_tokens, output_tokens) = ArtifactStore::get_or_create(&workspace_root)
                .ok()
                .and_then(|store| {
                    let guard = store.lock().ok()?;
                    if let Some(agent_id) = &p.agent_id {
                        guard.get_agent_token_stats(&p.task_id, agent_id).ok()
                    } else {
                        guard.get_task_token_stats(&p.task_id).ok()
                    }
                })
                .unwrap_or((0, 0));

            ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                "task_id": p.task_id,
                "agent_id": p.agent_id,
                "input_tokens": input_tokens,
                "output_tokens": output_tokens
            }))
        }
        Err(_) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid parameters. Required: task_id"),
    }
}

/// runs.estimate - 估算输入 token 数量
///
/// 计算方式与 run.start 相近：
/// - system_prompt (包含 tools 定义)
/// - history_summary (如果存在)
/// - history_messages
/// - user_input
/// - context (focused file, selection)
async fn handle_runs_estimate(msg: &ClientMessage) -> ServerMessage {
    use artifacttrace_executor::runner::{PromptBuilder, ToolRegistry, UiContext, TextSelection, register_builtin_tools};
    use artifacttrace_executor::runner::mcp::manager::get_mcp_manager;

    #[derive(serde::Deserialize)]
    struct Params {
        task_id: String,
        agent_id: String,
        user_input: Option<String>,
        context: Option<crate::ws::message::RunStartContext>,
        history_mode: Option<String>,
    }

    let params: Result<Params, _> = msg.parse_payload();

    match params {
        Ok(p) => {
            let workspace_root = get_workspace_root();

            // 验证 task 和 agent
            let agent = match utils::load_agent(&workspace_root, &p.agent_id) {
                Ok(a) => a,
                Err(e) => {
                    return ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError, &format!("Agent not found: {}", e));
                }
            };

            // 获取 last_compacted_run_id
            let history_manager = crate::history::get_history_manager();
            let state = history_manager.get_state(&p.task_id).await;
            let after_run_id = state.last_compacted_run_id;

            // 加载历史消息
            let history_mode = p.history_mode.as_deref().unwrap_or("one_on_one");
            let filter_by_agent = history_mode != "workgroup";

            let history_messages = if utils::is_agent_mode(&p.task_id) {
                let agent_run_dir = utils::get_agent_at_run_dir(&workspace_root, &p.agent_id);
                utils::load_agent_history_messages(&agent_run_dir, &p.agent_id, 10)
            } else {
                let at_run_dir = utils::get_task_at_run_dir(&workspace_root, &p.task_id);
                utils::load_history_messages(&at_run_dir, &p.task_id, &p.agent_id, 10, filter_by_agent, after_run_id.as_deref())
            };

            // 构建系统提示词
            let working_dir = if utils::is_agent_mode(&p.task_id) {
                workspace_root.join("agents").join(&p.agent_id)
            } else {
                workspace_root.join("tasks").join(&p.task_id)
            };

            let agent_dir = workspace_root.join("agents").join(&p.agent_id);
            let mut prompt_builder = PromptBuilder::new(
                if utils::is_agent_mode(&p.task_id) { None } else { Some(working_dir.clone()) },
                Some(agent_dir.clone()),
            ).with_working_dir(working_dir.clone());

            // 注入 UI 上下文
            if let Some(ref ctx) = p.context {
                let ui_context = UiContext {
                    focused_file: ctx.focused_file.clone(),
                    selection: ctx.selection.as_ref().map(|s| TextSelection {
                        text: s.text.clone(),
                        start_line: s.start_line,
                        end_line: s.end_line,
                        byte_offset: s.byte_offset,
                        byte_count: s.byte_count,
                    }),
                };
                prompt_builder = prompt_builder.with_ui_context(ui_context);
            }

            // 获取工具定义
            let tools = Arc::new(ToolRegistry::new());
            register_builtin_tools(&tools);
            artifacttrace_executor::runner::register_callagent_tool(&tools);

            // 注册 MCP 工具
            let mcp_manager = get_mcp_manager();
            let _ = mcp_manager.register_tools(&tools).await;

            let tool_definitions = tools.get_definitions();
            let system_prompt = prompt_builder.build_with_tools(&tool_definitions);

            // 计算各部分 token
            let system_tokens = estimate_text_tokens(&system_prompt);

            let summary_tokens = state
                .summary
                .as_ref()
                .map(|s| estimate_text_tokens(s))
                .unwrap_or(0);

            let history_tokens = estimate_messages_tokens(&history_messages);

            let user_tokens = p.user_input
                .as_ref()
                .map(|s| estimate_text_tokens(s))
                .unwrap_or(0);

            // context tokens (focused file, selection)
            let context_tokens = p.context.as_ref()
                .map(|ctx| {
                    let focused = ctx.focused_file.as_ref().map(|f| estimate_text_tokens(f)).unwrap_or(0);
                    let sel = ctx.selection.as_ref().map(|s| estimate_text_tokens(&s.text)).unwrap_or(0);
                    focused + sel
                })
                .unwrap_or(0);

            let total_tokens = system_tokens + summary_tokens + history_tokens + user_tokens + context_tokens;

            ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                "system_prompt_tokens": system_tokens,
                "history_summary_tokens": summary_tokens,
                "history_messages_tokens": history_tokens,
                "user_input_tokens": user_tokens,
                "context_tokens": context_tokens,
                "total_tokens": total_tokens,
                "has_summary": state.summary.is_some(),
                "recent_messages_count": history_messages.len()
            }))
        }
        Err(_) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid parameters. Required: task_id, agent_id"),
    }
}

/// runs.get_queue - 获取队列状态
async fn handle_runs_get_queue(msg: &ClientMessage) -> ServerMessage {
    let params: Result<RunsGetQueueParams, _> = msg.parse_payload();

    match params {
        Ok(p) => {
            let registry = get_run_registry();
            let queued_items = registry.get_queue(&p.task_id, p.agent_id.as_deref()).await;

            let items: Vec<serde_json::Value> = queued_items.iter().map(|r| serde_json::json!({
                "queue_id": r.queue_id,
                "enqueued_at": r.enqueued_at,
                "prompt_summary": r.request.inputs.as_ref()
                    .and_then(|v: &serde_json::Value| v.get("prompt"))
                    .and_then(|p: &serde_json::Value| p.as_str())
                    .unwrap_or("")
            })).collect();

            ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                "task_id": p.task_id,
                "agent_id": p.agent_id,
                "items": items,
                "count": items.len()
            }))
        }
        Err(_) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid parameters"),
    }
}

/// runs.cancel_queued - 取消队列中的请求
async fn handle_runs_cancel_queued(msg: &ClientMessage) -> ServerMessage {
    let params: Result<RunsCancelQueuedParams, _> = msg.parse_payload();

    match params {
        Ok(p) => {
            let registry = get_run_registry();
            let removed = registry.cancel_queued(&p.queue_id).await;

            if removed {
                ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                    "cancelled": true,
                    "queue_id": p.queue_id
                }))
            } else {
                ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError, "Queue item not found or already started")
            }
        }
        Err(_) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid parameters"),
    }
}

/// runs.clear_queue - 清空队列
async fn handle_runs_clear_queue(msg: &ClientMessage) -> ServerMessage {
    let params: Result<RunsClearQueueParams, _> = msg.parse_payload();

    match params {
        Ok(p) => {
            let registry = get_run_registry();
            let count = registry.clear_queue(&p.task_id, p.agent_id.as_deref()).await;

            ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                "cleared": count
            }))
        }
        Err(_) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid parameters"),
    }
}

// ============================================================================
// 辅助函数
// ============================================================================

fn validate_request(workspace_root: &PathBuf, request: &RunsStartParams, mode: &str) -> Result<(String, String), String> {
    if mode == "agent" {
        let agent_id = request.agent_id.clone().unwrap_or_default();
        if agent_id.is_empty() {
            return Err("agent_id is required for agent mode".to_string());
        }
        let agent_dir = workspace_root.join("agents").join(&agent_id);
        if !agent_dir.exists() {
            return Err(format!("Agent {} not found", agent_id));
        }
        Ok((format!("agent:{}", agent_id), agent_id))
    } else {
        let task_id = request.task_id.clone().unwrap_or_default();
        let agent_id = request.agent_id.clone().unwrap_or_default();
        if task_id.is_empty() || agent_id.is_empty() {
            return Err("task_id and agent_id are required for task mode".to_string());
        }
        let task_dir = workspace_root.join("tasks").join(&task_id);
        if !task_dir.exists() {
            return Err(format!("Task {} not found", task_id));
        }
        Ok((task_id, agent_id))
    }
}

fn list_runs_for_task(workspace_root: &PathBuf, task_id: &str) -> Vec<serde_json::Value> {
    let at_run_dir = utils::get_task_at_run_dir(workspace_root, task_id);
    let mut runs = Vec::new();

    if !at_run_dir.exists() {
        return runs;
    }

    if let Ok(entries) = std::fs::read_dir(&at_run_dir) {
        for entry in entries.flatten() {
            let run_dir = entry.path();
            if run_dir.is_dir() {
                let trace_path = run_dir.join("trace.jsonl");
                if trace_path.exists() {
                    let run_id = run_dir.file_name().unwrap().to_string_lossy().to_string();
                    runs.push(parse_run_from_trace(&trace_path, &run_id, task_id, ""));
                }
            }
        }
    }

    runs.sort_by(|a, b| {
        let a_time = a.get("started_at").and_then(|t| t.as_str()).unwrap_or("");
        let b_time = b.get("started_at").and_then(|t| t.as_str()).unwrap_or("");
        b_time.cmp(a_time)
    });

    runs
}

fn list_all_runs(workspace_root: &PathBuf) -> Vec<serde_json::Value> {
    let tasks_dir = workspace_root.join("tasks");
    let mut runs = Vec::new();

    if !tasks_dir.exists() {
        return runs;
    }

    if let Ok(task_entries) = std::fs::read_dir(&tasks_dir) {
        for task_entry in task_entries.flatten() {
            let task_dir = task_entry.path();
            if task_dir.is_dir() {
                let at_run_dir = task_dir.join(".at").join("run");
                if at_run_dir.exists() {
                    if let Ok(run_entries) = std::fs::read_dir(&at_run_dir) {
                        for run_entry in run_entries.flatten() {
                            let run_dir = run_entry.path();
                            if run_dir.is_dir() {
                                let trace_path = run_dir.join("trace.jsonl");
                                if trace_path.exists() {
                                    let run_id = run_dir.file_name().unwrap().to_string_lossy().to_string();
                                    let task_id = task_dir.file_name().unwrap().to_string_lossy().to_string();
                                    runs.push(parse_run_from_trace(&trace_path, &run_id, &task_id, ""));
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    runs.sort_by(|a, b| {
        let a_time = a.get("started_at").and_then(|t| t.as_str()).unwrap_or("");
        let b_time = b.get("started_at").and_then(|t| t.as_str()).unwrap_or("");
        b_time.cmp(a_time)
    });

    runs
}

fn find_run_anywhere(workspace_root: &PathBuf, run_id: &str) -> Option<(String, PathBuf, String)> {
    // 先在 agents 目录中查找
    let agents_dir = workspace_root.join("agents");
    if agents_dir.exists() {
        if let Ok(entries) = std::fs::read_dir(&agents_dir) {
            for entry in entries.flatten() {
                let agent_dir = entry.path();
                if agent_dir.is_dir() {
                    let run_dir = agent_dir.join("run").join(run_id);
                    if run_dir.exists() {
                        let agent_id = agent_dir.file_name().unwrap().to_string_lossy().to_string();
                        return Some((format!("agent:{}", agent_id), run_dir, agent_id));
                    }
                }
            }
        }
    }

    // 再在 tasks 目录中查找
    let tasks_dir = workspace_root.join("tasks");
    if tasks_dir.exists() {
        if let Ok(entries) = std::fs::read_dir(&tasks_dir) {
            for entry in entries.flatten() {
                let task_dir = entry.path();
                if task_dir.is_dir() {
                    let run_dir = task_dir.join(".at").join("run").join(run_id);
                    if run_dir.exists() {
                        let task_id = task_dir.file_name().unwrap().to_string_lossy().to_string();
                        let trace_path = run_dir.join("trace.jsonl");
                        let (_, agent_id) = parse_task_agent_from_trace(&trace_path);
                        return Some((task_id, run_dir, agent_id));
                    }
                }
            }
        }
    }

    None
}

fn parse_task_agent_from_trace(trace_path: &PathBuf) -> (String, String) {
    if let Ok(content) = std::fs::read_to_string(trace_path) {
        for line in content.lines() {
            if line.is_empty() { continue; }
            if let Ok(json) = serde_json::from_str::<serde_json::Value>(line) {
                let event_type = json.get("event_type").and_then(|v| v.as_str()).unwrap_or("");
                if event_type == "run_started" {
                    let task_id = json.get("task_id").and_then(|t| t.as_str()).unwrap_or("").to_string();
                    let agent_id = json.get("agent_id").and_then(|a| a.as_str()).unwrap_or("").to_string();
                    return (task_id, agent_id);
                }
            }
        }
    }
    (String::new(), String::new())
}

fn parse_run_from_trace(trace_path: &PathBuf, run_id: &str, task_id: &str, agent_id: &str) -> serde_json::Value {
    let mut status = "pending".to_string();
    let mut started_at: Option<String> = None;
    let mut completed_at: Option<String> = None;
    let mut resolved_task_id = task_id.to_string();
    let mut resolved_agent_id = agent_id.to_string();

    if trace_path.exists() {
        if let Ok(content) = std::fs::read_to_string(trace_path) {
            for line in content.lines() {
                if line.is_empty() { continue; }

                if let Ok(json) = serde_json::from_str::<serde_json::Value>(line) {
                    let event_type = json.get("event_type").and_then(|v| v.as_str()).unwrap_or("");
                    let timestamp = json.get("timestamp").and_then(|t| t.as_i64());

                    match event_type {
                        "run_started" => {
                            status = "running".to_string();
                            if let Some(ts) = timestamp {
                                if let Some(dt) = chrono::DateTime::from_timestamp_millis(ts) {
                                    started_at = Some(dt.to_rfc3339());
                                }
                            }
                            if resolved_task_id.is_empty() {
                                resolved_task_id = json.get("task_id").and_then(|t| t.as_str()).unwrap_or("").to_string();
                            }
                            if resolved_agent_id.is_empty() {
                                resolved_agent_id = json.get("agent_id").and_then(|a| a.as_str()).unwrap_or("").to_string();
                            }
                        }
                        "run_completed" => {
                            status = "completed".to_string();
                            if let Some(ts) = timestamp {
                                if let Some(dt) = chrono::DateTime::from_timestamp_millis(ts) {
                                    completed_at = Some(dt.to_rfc3339());
                                }
                            }
                        }
                        "run_failed" => {
                            status = "failed".to_string();
                            if let Some(ts) = timestamp {
                                if let Some(dt) = chrono::DateTime::from_timestamp_millis(ts) {
                                    completed_at = Some(dt.to_rfc3339());
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    serde_json::json!({
        "id": run_id,
        "task_id": resolved_task_id,
        "agent_id": resolved_agent_id,
        "status": status,
        "started_at": started_at,
        "completed_at": completed_at
    })
}

fn list_history_runs_detail(runs_dir: &PathBuf, offset: usize, count: usize, agent_filter: Option<&str>) -> (Vec<serde_json::Value>, usize) {
    let mut runs = Vec::new();

    if !runs_dir.exists() {
        return (runs, 0);
    }

    let mut run_dirs: Vec<(String, PathBuf, Option<String>, Option<String>)> = Vec::new();

    if let Ok(entries) = std::fs::read_dir(runs_dir) {
        for entry in entries.flatten() {
            let run_dir = entry.path();
            if run_dir.is_dir() {
                let run_id = run_dir.file_name().unwrap().to_string_lossy().to_string();
                let trace_path = run_dir.join("trace.jsonl");
                let (created_at, agent_id) = get_run_created_at_and_agent(&trace_path);
                run_dirs.push((run_id, run_dir, created_at, agent_id));
            }
        }
    }

    if let Some(filter_agent) = agent_filter {
        run_dirs = run_dirs.into_iter()
            .filter(|(_, _, _, agent_id)| agent_id.as_deref() == Some(filter_agent))
            .collect();
    }

    run_dirs.sort_by(|a, b| {
        let a_time = a.2.as_deref().unwrap_or("");
        let b_time = b.2.as_deref().unwrap_or("");
        b_time.cmp(a_time)
    });

    let total = run_dirs.len();

    for (run_id, run_dir, _, _) in run_dirs.into_iter().skip(offset).take(count) {
        let detail = parse_run_details(&run_dir, &run_id);
        runs.push(detail);
    }

    (runs, total)
}

fn get_run_created_at_and_agent(trace_path: &PathBuf) -> (Option<String>, Option<String>) {
    if !trace_path.exists() {
        return (None, None);
    }

    if let Ok(content) = std::fs::read_to_string(trace_path) {
        for line in content.lines() {
            if line.is_empty() { continue; }
            if let Ok(json) = serde_json::from_str::<serde_json::Value>(line) {
                let event_type = json.get("event_type").and_then(|v| v.as_str()).unwrap_or("");
                if event_type == "run_started" {
                    let created_at = json.get("timestamp").and_then(|t| t.as_i64())
                        .and_then(|ts| chrono::DateTime::from_timestamp_millis(ts))
                        .map(|dt| dt.to_rfc3339());
                    let agent_id = json.get("agent_id").and_then(|v| v.as_str()).map(|s| s.to_string());
                    return (created_at, agent_id);
                }
            }
        }
    }
    (None, None)
}

fn parse_run_details(run_dir: &PathBuf, run_id: &str) -> serde_json::Value {
    let trace_path = run_dir.join("trace.jsonl");

    let mut status = "pending".to_string();
    let mut created_at: Option<String> = None;
    let mut completed_at: Option<String> = None;
    let mut events: Vec<serde_json::Value> = Vec::new();

    if trace_path.exists() {
        if let Ok(content) = std::fs::read_to_string(&trace_path) {
            for line in content.lines() {
                if line.is_empty() { continue; }

                if let Ok(json) = serde_json::from_str::<serde_json::Value>(line) {
                    let event_type = json.get("event_type").and_then(|v| v.as_str()).unwrap_or("");
                    let timestamp = json.get("timestamp").and_then(|t| t.as_i64());

                    match event_type {
                        "run_started" => {
                            status = "running".to_string();
                            if let Some(ts) = timestamp {
                                if let Some(dt) = chrono::DateTime::from_timestamp_millis(ts) {
                                    created_at = Some(dt.to_rfc3339());
                                }
                            }
                        }
                        "run_completed" => {
                            status = "completed".to_string();
                            if let Some(ts) = timestamp {
                                if let Some(dt) = chrono::DateTime::from_timestamp_millis(ts) {
                                    completed_at = Some(dt.to_rfc3339());
                                }
                            }
                        }
                        "run_failed" => {
                            status = "failed".to_string();
                            if let Some(ts) = timestamp {
                                if let Some(dt) = chrono::DateTime::from_timestamp_millis(ts) {
                                    completed_at = Some(dt.to_rfc3339());
                                }
                            }
                        }
                        _ => {}
                    }

                    events.push(json);
                }
            }
        }
    }

    serde_json::json!({
        "id": run_id,
        "status": status,
        "created_at": created_at,
        "completed_at": completed_at,
        "events": events
    })
}