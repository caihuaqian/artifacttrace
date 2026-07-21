//! Task 相关方法实现

use crate::ws::message::*;
use crate::config::get_workspace_root;
use crate::run_registry::{get_run_registry, TaskMessage};
use crate::history::get_history_manager;
use crate::ws::methods::artifact::is_artifact_file;
use crate::ws::handler::SubscriptionTracker;
use crate::ws::methods::run::build_export_prompt;
use artifacttrace_core::Task;
use artifacttrace_indexer::ArtifactStore;
use artifacttrace_workspace::{get_task_status_manager, MarkedStatus};
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc;

/// 获取全局 ArtifactStore 单例
fn get_store() -> Result<Arc<Mutex<ArtifactStore>>, String> {
    let workspace_root = get_workspace_root();
    ArtifactStore::get_or_create(&workspace_root)
        .map_err(|e| format!("Failed to get artifact store: {}", e))
}

/// 处理 tasks.xxx 方法
pub async fn handle_tasks(msg: &ClientMessage, event_tx: &mpsc::Sender<TaskMessage>, subscription_tracker: &SubscriptionTracker) -> ServerMessage {
    match msg.msg_type.as_str() {
        MSG_TASKS_LIST => handle_tasks_list(msg),
        MSG_TASKS_CREATE => handle_tasks_create(msg),
        MSG_TASKS_GET => handle_tasks_get(msg),
        MSG_TASKS_BROWSE => handle_tasks_browse(msg).await,
        MSG_TASKS_DELETE_FILE => handle_tasks_delete_file(msg),
        MSG_TASKS_SUBSCRIBE => handle_tasks_subscribe(msg, event_tx, subscription_tracker).await,
        MSG_TASKS_UPDATE => handle_tasks_update(msg),
        MSG_TASKS_DELETE => handle_tasks_delete(msg),
        MSG_TASKS_EXPORT_PROMPT => handle_tasks_export_prompt(msg).await,
        _ => ServerMessage::error_str(&msg.msg_type, msg.id.clone(), ErrorCode::MethodNotFound.as_str(), "Unknown task method"),
    }
}

/// tasks.list - 列出所有 Task
fn handle_tasks_list(msg: &ClientMessage) -> ServerMessage {
    let workspace_root = get_workspace_root();
    let tasks_dir = workspace_root.join("tasks");

    if !tasks_dir.exists() {
        return ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
            "tasks": []
        }));
    }

    // 获取 store 用于查询 token 统计
    let store = get_store().ok();

    // 获取任务标注状态
    let status_manager = get_task_status_manager(&workspace_root);
    let marked_statuses = status_manager.get_all_statuses();

    let mut tasks = Vec::new();

    // 扫描 tasks 目录
    if let Ok(entries) = std::fs::read_dir(&tasks_dir) {
        for entry in entries.flatten() {
            let task_dir = entry.path();
            if task_dir.is_dir() {
                if let Some(task) = Task::from_dir(&task_dir) {
                    // 获取该 task 的 token 统计
                    let (input_tokens, output_tokens) = if let Some(store_arc) = &store {
                        let store_guard = store_arc.lock().unwrap();
                        store_guard.get_task_token_stats(&task.id).unwrap_or((0, 0))
                    } else {
                        (0, 0)
                    };

                    // 获取标注状态
                    let marked_status = marked_statuses.get(&task.id).map(|s| {
                        match s {
                            MarkedStatus::Completed => "completed",
                            MarkedStatus::InProgress => "in_progress",
                        }
                    });

                    tasks.push(task_to_json_with_tokens_and_status(&task, input_tokens, output_tokens, marked_status));
                }
            }
        }
    }

    // 按创建时间倒序
    tasks.sort_by(|a, b| {
        let a_time = a.get("created_at").and_then(|v| v.as_str()).unwrap_or("");
        let b_time = b.get("created_at").and_then(|v| v.as_str()).unwrap_or("");
        b_time.cmp(a_time)
    });

    ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
        "tasks": tasks
    }))
}

/// tasks.create - 创建 Task
fn handle_tasks_create(msg: &ClientMessage) -> ServerMessage {
    let params: Result<TasksCreateParams, _> = msg.parse_payload();

    match params {
        Ok(p) => {
            let workspace_root = get_workspace_root();

            match Task::create_dir(&workspace_root, &p.title) {
                Ok(task_id) => {
                    let task_path = workspace_root.join("tasks").join(&task_id);

                    // 如果指定了 template_id，复制模板内容
                    if let Some(ref template_id) = p.template_id {
                        let template_path = workspace_root.join("templates").join(template_id);
                        if template_path.exists() && template_path.is_dir() {
                            if let Err(e) = copy_template_to_task(&template_path, &task_path, &p.description) {
                                tracing::warn!("Failed to copy template {}: {}", template_id, e);
                            } else {
                                tracing::info!("Template {} copied to task {}", template_id, task_id);
                            }
                        } else {
                            tracing::warn!("Template {} not found at {:?}", template_id, template_path);
                        }
                    } else if let Some(ref description) = p.description {
                        // 没有 template_id 但有 description，写入 TASK.md
                        let task_md_path = task_path.join("TASK.md");
                        let content = format!(
                            "# {}\n\n{}\n\n---\n\ncreated: {}\n",
                            p.title,
                            description,
                            chrono::Utc::now().format("%Y-%m-%d %H:%M:%S")
                        );
                        if let Err(e) = std::fs::write(&task_md_path, &content) {
                            tracing::warn!("Failed to write TASK.md: {}", e);
                        }
                    }

                    // 读取新创建的 Task
                    match Task::from_dir(&task_path) {
                        Some(task) => ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                            "task": task_to_json(&task)
                        })),
                        None => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError, "Failed to read created task"),
                    }
                }
                Err(e) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::WorkspaceError, &e),
            }
        }
        Err(_) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid parameters. Required: title"),
    }
}

/// 复制模板目录内容到新 Task 目录
fn copy_template_to_task(template_path: &std::path::Path, task_path: &std::path::Path, description: &Option<String>) -> Result<(), String> {
    use std::fs;

    // 复制模板目录中的所有文件和子目录（排除 .at 等隐藏目录）
    fn copy_dir_recursive(src: &std::path::Path, dst: &std::path::Path) -> Result<(), String> {
        if !src.exists() {
            return Err(format!("Source path does not exist: {:?}", src));
        }

        for entry in fs::read_dir(src).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let entry_path = entry.path();
            let name = entry_path.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("");

            // 跳过隐藏文件和目录
            if name.starts_with('.') {
                continue;
            }

            let dst_path = dst.join(name);

            if entry_path.is_dir() {
                fs::create_dir_all(&dst_path).map_err(|e| e.to_string())?;
                copy_dir_recursive(&entry_path, &dst_path)?;
            } else {
                fs::copy(&entry_path, &dst_path).map_err(|e| e.to_string())?;
            }
        }

        Ok(())
    }

    copy_dir_recursive(template_path, task_path)?;

    // 如果有 description，追加到 TASK.md（如果存在）
    if let Some(ref desc) = description {
        let task_md_path = task_path.join("TASK.md");
        if task_md_path.exists() {
            let existing_content = fs::read_to_string(&task_md_path).map_err(|e| e.to_string())?;
            // 在现有内容末尾追加 description
            let new_content = format!(
                "{}\n\n## 任务描述\n\n{}\n",
                existing_content.trim(),
                desc
            );
            fs::write(&task_md_path, &new_content).map_err(|e| e.to_string())?;
        } else {
            // TASK.md 不存在，创建新的
            let content = format!(
                "# Task\n\n{}\n\n---\n\ncreated: {}\n",
                desc,
                chrono::Utc::now().format("%Y-%m-%d %H:%M:%S")
            );
            fs::write(&task_md_path, &content).map_err(|e| e.to_string())?;
        }
    }

    Ok(())
}

/// tasks.get - 获取 Task 详情
fn handle_tasks_get(msg: &ClientMessage) -> ServerMessage {
    let params: Result<TasksGetParams, _> = msg.parse_payload();

    match params {
        Ok(p) => {
            let workspace_root = get_workspace_root();
            let task_path = workspace_root.join("tasks").join(&p.task_id);

            match Task::from_dir(&task_path) {
                Some(task) => {
                    // 获取 token 统计
                    let (input_tokens, output_tokens) = get_store()
                        .ok()
                        .and_then(|store| {
                            let guard = store.lock().ok()?;
                            guard.get_task_token_stats(&task.id).ok()
                        })
                        .unwrap_or((0, 0));

                    ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                        "task": task_to_json_with_tokens(&task, input_tokens, output_tokens)
                    }))
                }
                None => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::TaskNotFound, &format!("Task {} not found", p.task_id)),
            }
        }
        Err(_) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid parameters. Required: task_id"),
    }
}

/// tasks.browse - 浏览 Task 目录结构
async fn handle_tasks_browse(msg: &ClientMessage) -> ServerMessage {
    let params: Result<TasksBrowseParams, _> = msg.parse_payload();

    match params {
        Ok(p) => {
            let workspace_root = get_workspace_root();
            let task_path = workspace_root.join("tasks").join(&p.task_id);

            if !task_path.exists() || !task_path.is_dir() {
                return ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::TaskNotFound, &format!("Task {} not found", p.task_id));
            }

            // 确定要浏览的目录
            let browse_path = if let Some(sub_path) = &p.path {
                // 安全检查：防止路径遍历攻击
                let sub_path = sub_path.trim();
                if sub_path.contains("..") || sub_path.starts_with('/') {
                    return ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid path: path traversal not allowed");
                }
                task_path.join(sub_path)
            } else {
                task_path.clone()
            };

            if !browse_path.exists() || !browse_path.is_dir() {
                return ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, &format!("Path not found: {}", p.path.unwrap_or_default()));
            }

            // 列出目录内容
            let mut folders = Vec::new();
            let mut files = Vec::new();

            if let Ok(entries) = std::fs::read_dir(&browse_path) {
                for entry in entries.flatten() {
                    let entry_path = entry.path();
                    let name = entry_path.file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default();

                    // 跳过隐藏文件 (包括 .at 目录)
                    if name.starts_with('.') {
                        continue;
                    }

                    // Compute relative_path using cloned name since we use name later
                    let relative_path = p.path.as_ref().map(|base| format!("{}/{}", base, &name)).unwrap_or_else(|| name.clone());

                    if entry_path.is_dir() {
                        let mtime = entry.metadata().ok()
                            .and_then(|m| m.modified().ok())
                            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                            .map(|d| d.as_millis() as u64)
                            .unwrap_or(0);
                        folders.push(serde_json::json!({
                            "name": name,
                            "type": "folder",
                            "path": relative_path,
                            "mtime": mtime
                        }));
                    } else {
                        // 获取文件扩展名
                        let ext = entry_path.extension()
                            .map(|e| e.to_string_lossy().to_string())
                            .unwrap_or_default();

                        // 获取文件元数据：大小 + 修改时间
                        let meta = entry.metadata().ok();
                        let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
                        let mtime = meta.as_ref()
                            .and_then(|m| m.modified().ok())
                            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                            .map(|d| d.as_millis() as u64)
                            .unwrap_or(0);

                        // 检查是否是 artifact
                        let is_artifact = is_artifact_file(&p.task_id, &relative_path).await;

                        files.push(serde_json::json!({
                            "name": name,
                            "type": "file",
                            "ext": ext,
                            "size": size,
                            "mtime": mtime,
                            "path": relative_path,
                            "is_artifact": is_artifact
                        }));
                    }
                }
            }

            // 排序：文件夹在前，然后按名称排序
            folders.sort_by(|a, b| {
                a.get("name").and_then(|n| n.as_str()).unwrap_or("")
                    .cmp(b.get("name").and_then(|n| n.as_str()).unwrap_or(""))
            });
            files.sort_by(|a, b| {
                a.get("name").and_then(|n| n.as_str()).unwrap_or("")
                    .cmp(b.get("name").and_then(|n| n.as_str()).unwrap_or(""))
            });

            // 计算相对路径（相对于 task 目录）
            let relative_path = p.path.clone();

            ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                "task_id": p.task_id,
                "path": relative_path,
                "folders": folders,
                "files": files
            }))
        }
        Err(_) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid parameters. Required: task_id"),
    }
}

/// tasks.delete_file - 删除 Task 目录中的文件
fn handle_tasks_delete_file(msg: &ClientMessage) -> ServerMessage {
    let params: Result<TasksDeleteFileParams, _> = msg.parse_payload();

    match params {
        Ok(p) => {
            let workspace_root = get_workspace_root();
            let task_path = workspace_root.join("tasks").join(&p.task_id);

            if !task_path.exists() || !task_path.is_dir() {
                return ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::TaskNotFound, &format!("Task {} not found", p.task_id));
            }

            // 安全检查：防止路径遍历攻击
            let file_path = p.path.trim();
            if file_path.contains("..") || file_path.starts_with('/') {
                return ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid path: path traversal not allowed");
            }

            let full_path = task_path.join(file_path);

            // 检查路径是否存在
            if !full_path.exists() {
                return ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, &format!("Path not found: {}", p.path));
            }

            // 删除文件或目录
            if full_path.is_file() {
                match std::fs::remove_file(&full_path) {
                    Ok(_) => ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                        "task_id": p.task_id,
                        "path": p.path,
                        "deleted": true
                    })),
                    Err(e) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError, &format!("Failed to delete file: {}", e)),
                }
            } else if full_path.is_dir() {
                match std::fs::remove_dir_all(&full_path) {
                    Ok(_) => ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                        "task_id": p.task_id,
                        "path": p.path,
                        "deleted": true
                    })),
                    Err(e) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError, &format!("Failed to delete directory: {}", e)),
                }
            } else {
                ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, &format!("Path is not a file or directory: {}", p.path))
            }
        }
        Err(_) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid parameters. Required: task_id, path"),
    }
}

/// tasks.subscribe - 订阅 Task 下所有 Agent 的事件
/// 使用持久订阅机制：订阅后，新启动的 agent 事件也会被转发
async fn handle_tasks_subscribe(msg: &ClientMessage, event_tx: &mpsc::Sender<TaskMessage>, subscription_tracker: &SubscriptionTracker) -> ServerMessage {
    let params: Result<TasksSubscribeParams, _> = msg.parse_payload();

    match params {
        Ok(p) => {
            // 检查是否已订阅（防止重复订阅）
            if !subscription_tracker.try_subscribe_task(&p.task_id).await {
                tracing::info!(
                    "Already subscribed to task {}, returning existing subscription",
                    p.task_id
                );
                return ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                    "subscribed": true,
                    "message": "Already subscribed to this task"
                }));
            }

            let registry = get_run_registry();

            // 使用持久订阅：订阅者会被记录，新 run 启动时自动转发
            let running_runs = registry.add_task_subscriber(&p.task_id, event_tx.clone()).await;

            // 为当前正在运行的 run 创建转发
            let running_count = running_runs.len();

            for (agent_id, run_id) in running_runs {
                // 获取该 run 的 event receiver
                if let Some(rx) = registry.subscribe(&p.task_id, &agent_id).await {
                    let tx = event_tx.clone();
                    let aid = agent_id.clone();
                    let rid = run_id.clone();
                    tokio::spawn(async move {
                        let mut rx = rx; // move ownership
                        tracing::info!("Started forwarding events for existing run agent={}, run={}", aid, rid);
                        while let Ok(event) = rx.recv().await {
                            if tx.send(TaskMessage::TraceEvent(event)).await.is_err() {
                                break;
                            }
                        }
                        tracing::info!("Stopped forwarding events for run agent={}, run={}", aid, rid);
                    });
                }
            }

            // 获取历史事件
            let history_runs = registry.get_running_for_task(&p.task_id).await;
            let total_history: usize = history_runs.iter().map(|(_, _, h)| h.len()).sum();

            // 发送历史事件
            if total_history > 0 {
                let tx = event_tx.clone();
                tokio::spawn(async move {
                    for (_, _, history) in history_runs {
                        for event in history {
                            if tx.send(TaskMessage::TraceEvent(event)).await.is_err() {
                                break;
                            }
                        }
                    }
                });
            }

            // 获取队列状态
            let agent_queues = registry.get_all_queues_for_task(&p.task_id).await;
            let queue_count: usize = agent_queues.values().map(|q| q.len()).sum();

            // 发送初始 history stats
            let history_manager = get_history_manager();
            let stats = history_manager.get_history_stats(&p.task_id).await;
            let _ = event_tx.send(TaskMessage::HistoryStats(crate::run_registry::TaskHistoryStatsMsg {
                task_id: p.task_id.clone(),
                history_summary_tokens: stats.history_summary_tokens,
                history_messages_tokens: stats.history_messages_tokens,
                has_summary: stats.has_summary,
                recent_messages_count: stats.recent_messages_count,
            })).await;
            tracing::info!(
                "Sent initial history stats for task {}: summary={}, messages={}",
                p.task_id, stats.history_summary_tokens, stats.history_messages_tokens
            );

            ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                "subscribed": true,
                "running_count": running_count,
                "history_count": total_history,
                "queue_count": queue_count,
                "agent_queues": agent_queues,
                "message": "Subscribed to task. New agents will automatically forward events."
            }))
        }
        Err(_) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid parameters. Required: task_id"),
    }
}

/// tasks.update - 更新 Task 属性（如标注状态）
fn handle_tasks_update(msg: &ClientMessage) -> ServerMessage {
    let params: Result<TasksUpdateParams, _> = msg.parse_payload();

    match params {
        Ok(p) => {
            let workspace_root = get_workspace_root();

            // 验证 task 存在
            let task_path = workspace_root.join("tasks").join(&p.task_id);
            if !task_path.exists() {
                return ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::TaskNotFound, &format!("Task {} not found", p.task_id));
            }

            // 处理 marked_status 更新
            if let Some(marked_status) = &p.marked_status {
                let status_manager = get_task_status_manager(&workspace_root);

                let status = match marked_status.as_str() {
                    "completed" => MarkedStatus::Completed,
                    "in_progress" => MarkedStatus::InProgress,
                    _ => return ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid marked_status. Must be 'completed' or 'in_progress'"),
                };

                match status_manager.mark_status(&p.task_id, status.clone()) {
                    Ok(record) => {
                        return ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                            "task_id": p.task_id,
                            "marked_status": marked_status,
                            "marked_at": record.marked_at
                        }));
                    }
                    Err(e) => {
                        return ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError, &e);
                    }
                }
            }

            // 未来可扩展 title 等其他字段的更新

            ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                "task_id": p.task_id,
                "updated": true
            }))
        }
        Err(_) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid parameters. Required: task_id"),
    }
}

/// tasks.delete - 删除 Task (暂不实现)
fn handle_tasks_delete(msg: &ClientMessage) -> ServerMessage {
    ServerMessage::error_str(&msg.msg_type, msg.id.clone(), ErrorCode::MethodNotFound.as_str(), "tasks.delete not implemented yet")
}

/// tasks.export_prompt - 导出提示词
///
/// 使用统一的 build_export_prompt 构建各层内容。
/// 输出格式便于直接粘贴使用：引导语 + <context> 包裹 layer2-6 + layer7 请求说明。
async fn handle_tasks_export_prompt(msg: &ClientMessage) -> ServerMessage {
    let params: Result<TasksExportPromptParams, _> = msg.parse_payload();

    match params {
        Ok(p) => {
            let workspace_root = get_workspace_root();
            let task_path = workspace_root.join("tasks").join(&p.task_id);

            if !task_path.exists() {
                return ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::TaskNotFound, &format!("Task {} not found", p.task_id));
            }

            let mut markdown = String::new();

            // 引导语
            markdown.push_str("你处理一个多智能体框架里的某些任务。请先仔细读该任务的上下文。\n\n");

            // Context wrapper begins
            markdown.push_str("<context>\n");

            // Build export prompt using unified function
            let agent_id = p.agent_id.clone().unwrap_or_default();

            let request = RunsStartParams {
                task_id: Some(p.task_id.clone()),
                agent_id: p.agent_id.clone(),
                mode: Some("task".to_string()),
                context: p.context.clone(),
                injection_plan: p.injection_plan.clone(),
                ..Default::default()
            };

            let result = build_export_prompt(
                &workspace_root,
                &task_path,
                &p.task_id,
                &agent_id,
                Some(&request),
                p.user_input.as_deref(),
                p.injection_plan.as_ref(),
            ).await;

            // Layer 2: History Summary (XML format)
            if let Some(ref summary) = result.layer_history_summary {
                // Remove any markdown headers from the content, keep only the body
                let content = summary.lines()
                    .skip_while(|line| line.starts_with('#'))
                    .skip(1)  // Skip the empty line after header
                    .collect::<Vec<_>>()
                    .join("\n");
                markdown.push_str(&format!(
                    "<layer2_history_summary>\n{}\n</layer2_history_summary>\n\n",
                    content.trim()
                ));
            }

            // Layer 3: Recent Conversation (XML format)
            if !result.layer_recent_messages.is_empty() {
                markdown.push_str("<layer3_recent_conversation>\n");
                for msg in &result.layer_recent_messages {
                    let role = msg.role.as_str();
                    if let Some(content) = &msg.content {
                        markdown.push_str(&format!(
                            "<message role=\"{}\">\n{}\n</message>\n",
                            role, content
                        ));
                    }
                }
                markdown.push_str("</layer3_recent_conversation>\n\n");
            }

            // Layer 4: Task Context (XML format)
            if let Some(ref task_context) = result.layer_task_context {
                // Remove any markdown headers from the content, keep only the body
                let content = task_context.lines()
                    .skip_while(|line| line.starts_with('#'))
                    .skip(1)
                    .collect::<Vec<_>>()
                    .join("\n");
                markdown.push_str(&format!(
                    "<layer4_task_context>\n{}\n</layer4_task_context>\n\n",
                    content.trim()
                ));
            }

            // Layer 5: Environment (XML format)
            if let Some(ref environment) = result.layer_environment {
                if !environment.is_empty() {
                    markdown.push_str(&format!(
                        "<layer5_environment>\n{}\n</layer5_environment>\n\n",
                        environment.trim()
                    ));
                }
            }

            // Layer 6: Working Set (XML format)
            if let Some(ref working_set) = result.layer_working_set {
                // Remove any markdown headers from the content, keep only the body
                let content = working_set.lines()
                    .skip_while(|line| line.starts_with('#'))
                    .skip(1)
                    .collect::<Vec<_>>()
                    .join("\n");
                markdown.push_str(&format!(
                    "<layer6_working_set>\n{}\n</layer6_working_set>\n\n",
                    content.trim()
                ));
            }

            // Context wrapper ends
            markdown.push_str("</context>\n\n");

            // Layer 7: User Request - with引导语
            markdown.push_str("基于以上任务上下文，继续完成用户的以下请求：\n\n");
            markdown.push_str("<layer7_user_request>\n");
            if let Some(ref user_question) = result.layer_user_question {
                markdown.push_str(user_question);
            } else {
                markdown.push_str("*（用户请求会在实际运行时添加）*");
            }
            markdown.push_str("\n</layer7_user_request>\n");

            let bytes = markdown.len();

            ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                "markdown": markdown,
                "bytes": bytes,
                "token_stats": {
                    "history_summary_tokens": result.token_stats.history_summary_tokens,
                    "recent_history_tokens": result.token_stats.recent_history_tokens,
                    "task_context_tokens": result.token_stats.task_context_tokens,
                    "environment_tokens": result.token_stats.environment_tokens,
                    "working_set_tokens": result.token_stats.working_set_tokens,
                    "user_question_tokens": result.token_stats.user_question_tokens,
                    "total_tokens": result.token_stats.total_tokens,
                }
            }))
        }
        Err(_) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid parameters. Required: task_id"),
    }
}

/// Task 转 JSON
fn task_to_json(task: &Task) -> serde_json::Value {
    serde_json::json!({
        "id": task.id,
        "title": task.title,
        "status": task.status,
        "created_at": task.created_at.to_rfc3339(),
        "updated_at": task.updated_at.to_rfc3339()
    })
}

/// Task 转 JSON (包含 token 统计)
fn task_to_json_with_tokens(task: &Task, input_tokens: i64, output_tokens: i64) -> serde_json::Value {
    serde_json::json!({
        "id": task.id,
        "title": task.title,
        "status": task.status,
        "created_at": task.created_at.to_rfc3339(),
        "updated_at": task.updated_at.to_rfc3339(),
        "total_input_tokens": input_tokens,
        "total_output_tokens": output_tokens
    })
}

/// Task 转 JSON (包含 token 统计和标注状态)
fn task_to_json_with_tokens_and_status(task: &Task, input_tokens: i64, output_tokens: i64, marked_status: Option<&str>) -> serde_json::Value {
    let mut json = serde_json::json!({
        "id": task.id,
        "title": task.title,
        "status": task.status,
        "created_at": task.created_at.to_rfc3339(),
        "updated_at": task.updated_at.to_rfc3339(),
        "total_input_tokens": input_tokens,
        "total_output_tokens": output_tokens
    });

    if let Some(status) = marked_status {
        json["marked_status"] = serde_json::json!(status);
    }

    json
}