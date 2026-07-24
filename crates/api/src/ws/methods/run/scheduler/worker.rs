//! Run execution worker.
//!
//! Core logic for executing a single Run.

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use artifacttrace_core::{DpmlHead, RunStatus, TraceEvent};
use artifacttrace_executor::mcp::manager::get_mcp_manager;
use artifacttrace_executor::{
    register_builtin_tools, BlobStore, CommitType, IndexRecord, ToolRegistry,
};
use artifacttrace_file_memory::FileMemoryService;
use artifacttrace_trace::FileTracer;
use tokio::sync::{broadcast, mpsc, Notify};

use crate::config::get_workspace_root;
use crate::history::get_history_manager;
use crate::run_registry::{get_run_registry, QueuedRunRequest};

use super::super::utils;
use super::events::create_event_forwarding_callback;
use super::history::{create_return_run, parse_request_params};
use super::prompt_utils::{build_full_prompt, build_messages_from_result};
use super::retry::handle_retry_after_compact;

/// 执行 Run 的 Worker
///
/// 这是一个独立的 tokio task，负责执行单个 Run。
/// 完成后通知调度器检查队列。
///
/// 改进：接收预注册的资源，不再需要调用 register()，防止 race condition。
pub async fn execute_run_worker(
    workspace_root: PathBuf,
    queued_request: QueuedRunRequest,
    run_id: String,
    task_id: String,
    agent_id: String,
    _event_tx: broadcast::Sender<TraceEvent>,
    cancelled_flag: Arc<AtomicBool>,
    _tracer: Arc<FileTracer>, // tracer 已在预注册时创建，由 registry 管理
    notify: Arc<Notify>,
    file_memory: Option<Arc<FileMemoryService>>,
) {
    let request = queued_request.request;

    // 解析参数获取 working_dir
    let mode = request.mode.as_deref().unwrap_or("task");
    let working_dir =
        match parse_request_params(&workspace_root, &request, mode, &task_id, &agent_id) {
            Ok(dir) => dir,
            Err(e) => {
                tracing::error!("Failed to parse request params: {}", e);
                // 发送失败事件
                let fail_event =
                    TraceEvent::run_failed(&run_id, &agent_id, e.clone()).with_task_id(&task_id);
                let registry = get_run_registry();
                registry.publish(&task_id, &agent_id, fail_event).await;
                registry.unregister(&task_id, &agent_id).await;
                notify.notify_one();
                return;
            }
        };

    // 确定 run 目录
    let run_dir = if utils::is_agent_mode(&task_id) {
        utils::get_agent_run_dir(&workspace_root, &agent_id, &run_id)
    } else {
        utils::get_run_dir(&workspace_root, &task_id, &run_id)
    };

    // 先异步获取 last_compacted_run_id（只加载未压缩的消息）
    // 注意：build_full_prompt 内部会加载历史消息，这里不需要单独加载

    // 创建 run 目录
    if !run_dir.exists() {
        if let Err(e) = std::fs::create_dir_all(&run_dir) {
            tracing::error!("Failed to create run dir: {}", e);
            let fail_event =
                TraceEvent::run_failed(&run_id, &agent_id, e.to_string()).with_task_id(&task_id);
            let registry = get_run_registry();
            registry.publish(&task_id, &agent_id, fail_event).await;
            registry.unregister(&task_id, &agent_id).await;
            notify.notify_one();
            return;
        }
    }

    // 已在调度器中预注册，不需要再次调用 register()
    // 发送 run_started 事件
    let registry = get_run_registry();
    let start_event = TraceEvent::run_started(&run_id, &agent_id).with_task_id(&task_id);
    registry.publish(&task_id, &agent_id, start_event).await;

    // 加载 Agent
    let agent = match utils::load_agent(&workspace_root, &agent_id) {
        Ok(a) => a,
        Err(e) => {
            tracing::error!("Failed to load agent: {}", e);
            let fail_event =
                TraceEvent::run_failed(&run_id, &agent_id, e.clone()).with_task_id(&task_id);
            registry.publish(&task_id, &agent_id, fail_event).await;
            registry.unregister(&task_id, &agent_id).await;
            notify.notify_one();
            return;
        }
    };
    let agent_dir = workspace_root.join("agents").join(&agent_id);

    // 提取用户消息（用于 Layer 6 用户提及加分）
    let user_message =
        utils::extract_user_message(&request.inputs.clone().unwrap_or(serde_json::Value::Null));

    // 读取 injection_plan.json (如果存在)
    let mut injection_plan: Option<artifacttrace_core::InjectionPlan> =
        request.injection_plan.clone().or_else(|| {
            // 尝试从 run_dir/input/injection_plan.json 读取
            let run_dir = working_dir.join("runs").join(&run_id);
            let plan_path = run_dir.join("input").join("injection_plan.json");
            if plan_path.exists() {
                if let Ok(content) = std::fs::read_to_string(&plan_path) {
                    if let Ok(plan) =
                        serde_json::from_str::<artifacttrace_core::InjectionPlan>(&content)
                    {
                        tracing::info!("Loaded injection_plan.json from {}", plan_path.display());
                        return Some(plan);
                    }
                }
            }
            None
        });

    // 合并 injected_files 到 injection_plan.working_items
    if let Some(ref files) = request.injected_files {
        if !files.is_empty() {
            // 如果没有 injection_plan，创建一个空的
            let plan = injection_plan.get_or_insert_with(artifacttrace_core::InjectionPlan::empty);
            plan.add_injected_files(files, &working_dir);
            tracing::info!(
                "Merged {} injected_files into injection_plan.working_items for run {}",
                files.len(),
                run_id
            );
        }
    }

    // 构建完整 prompt layers（使用统一的 build_full_prompt）
    let user_message_ref = if user_message.is_empty() {
        None
    } else {
        Some(user_message.as_str())
    };
    let prompt_result = build_full_prompt(
        &workspace_root,
        &working_dir,
        &task_id,
        &agent_id,
        &request,
        user_message_ref,
        injection_plan.as_ref(),
    )
    .await;

    // 获取工具定义
    let tools = Arc::new(ToolRegistry::new());
    register_builtin_tools(&tools, file_memory.clone());

    // 注册 MCP 工具
    let mcp_manager = get_mcp_manager();
    if let Err(e) = mcp_manager.register_tools(&tools).await {
        tracing::warn!("Failed to register MCP tools: {}", e);
    }

    let tool_definitions = tools.get_definitions();
    tracing::info!(
        "Total {} tool definitions registered for agent {} (mode={:?})",
        tool_definitions.len(),
        agent_id,
        agent.tool_permissions.mode
    );

    // 构建完整 messages 数组 (8层架构)
    let messages = build_messages_from_result(&prompt_result, &user_message);
    let original_messages_count = messages.len();
    let has_subdir_task_mds = prompt_result.has_subdir_task_mds;
    let has_related_files = prompt_result.has_related_files;
    tracing::info!(
        "Built {} messages for run {} (8-layer: L1=Identity, L2=TeamContext[{}], L3=HistorySummary, L4=RecentHistory, L5=TaskContext[subdirs={}], L6=Environment, L7=WorkingSet[related_files={}], L8=UserQuestion)",
        original_messages_count, run_id, prompt_result.layer_team_context.is_some(), has_subdir_task_mds, has_related_files
    );

    // 创建 LLM provider（优先使用 agent 的 default_model）
    let llm = match utils::create_llm_provider(&workspace_root, Some(&agent)) {
        Ok(l) => l,
        Err(e) => {
            tracing::error!("Failed to create LLM provider: {}", e);
            let fail_event =
                TraceEvent::run_failed(&run_id, &agent_id, e.clone()).with_task_id(&task_id);
            registry.publish(&task_id, &agent_id, fail_event).await;
            registry.unregister(&task_id, &agent_id).await;
            notify.notify_one();
            return;
        }
    };

    // 创建事件转发通道：回调发送事件，主循环接收并调用 registry.publish() 持久化
    // 注意：不使用 spawn，在主循环中顺序处理以保持事件顺序
    let (event_forward_tx, mut event_forward_rx) = mpsc::channel::<TraceEvent>(256);

    // 事件回调：发送到转发通道（同步，适合在闭包中调用）
    let event_callback =
        create_event_forwarding_callback(event_forward_tx.clone(), &run_id, &agent_id, &task_id);

    // streaming_callback 已删除 - PTY 输出通过 Terminal WebSocket 专用通道推送
    // tools.list_running API 提供 output_buffer 缓存供 ToolOutputStatusBar 使用

    // 执行 - 同时处理事件转发以保证顺序
    let executor = artifacttrace_executor::RunExecutor::new(llm, tools)
        .with_file_memory(file_memory.clone())
        .with_event_callback(event_callback);

    // 启动事件转发任务（使用 join 保所有事件处理完再继续）
    let registry_clone = registry.clone();
    let task_id_forward = task_id.clone();
    let agent_id_forward = agent_id.clone();

    let forwarder_handle = tokio::spawn(async move {
        while let Some(evt) = event_forward_rx.recv().await {
            registry_clone
                .publish(&task_id_forward, &agent_id_forward, evt)
                .await;
        }
    });

    let result = executor
        .execute_with_messages(
            &run_id,
            &task_id,
            &agent_id,
            messages,
            Some(working_dir.clone()),
            workspace_root.clone(),
            agent.tool_permissions.clone(),
            Some(cancelled_flag),
            // Multi-agent scheduling parameters from request and settings
            request.depth,
            request.root_run_id.clone(),
            request.parent_run_id.clone(),
            // Get from global settings, use defaults if not available
            artifacttrace_core::settings()
                .map(|s| s.max_agent_depth)
                .unwrap_or(4),
            artifacttrace_core::settings()
                .map(|s| s.max_callagent_per_run)
                .unwrap_or(4),
            // Call source parameters
            request.run_mode.clone(),
            request.parent_agent_id.clone(),
            // Inheritance parameters (for call_agent)
            request.history_mode.clone(),
            request.context.clone(),
            request.mode.clone(),
            // User message (for version tracking commit_message)
            Some(user_message.clone()),
            // Injection plan
            request
                .injection_plan
                .clone()
                .map(|p| std::sync::Arc::new(p)),
        )
        .await;

    // 先 drop executor，这样 callback 中的 sender clone 会被释放
    // 然后通道才能关闭，forwarder 才能退出
    drop(executor);

    // 再 drop 原始 sender，确保通道关闭
    drop(event_forward_tx);

    // 等待所有事件处理完成
    let _ = forwarder_handle.await;

    // 处理结果
    let (
        mut status,
        mut output,
        mut error_msg,
        mut tool_steps,
        mut input_tokens,
        mut output_tokens,
    ) = match result {
        Ok(r) => (
            r.status,
            r.output,
            r.error,
            r.tool_steps,
            r.total_input_tokens,
            r.total_output_tokens,
        ),
        Err(e) => {
            tracing::error!("Run {} failed: {}", run_id, e);
            (
                RunStatus::Failed,
                String::new(),
                Some(e.to_string()),
                vec![],
                0,
                0,
            )
        }
    };

    // If the run failed with a context-overflow-like error,
    // auto-compact history and retry once.
    if status == RunStatus::Failed {
        if let Some(retry_result) = handle_retry_after_compact(
            &workspace_root,
            &working_dir,
            &task_id,
            &agent_id,
            &run_id,
            &request,
            &agent_dir,
            &user_message,
            original_messages_count,
            &error_msg,
            registry.clone(),
            &agent,
            file_memory.clone(),
        )
        .await
        {
            status = retry_result.0;
            output = retry_result.1;
            error_msg = retry_result.2;
            tool_steps = retry_result.3;
            input_tokens = retry_result.4;
            output_tokens = retry_result.5;
        }
    }

    // 发送完成事件
    // 注意：如果是 Paused（被取消），executor 已经通过 event_callback 发送了 run_cancelled，
    // 不需要再发送 end_event，否则会重复或冲突
    if status != RunStatus::Paused {
        let end_event = if status == RunStatus::Completed {
            TraceEvent::run_completed(&run_id, &agent_id)
                .with_task_id(&task_id)
                .with_head(
                    DpmlHead::success().with_token_usage(input_tokens as u32, output_tokens as u32),
                )
        } else {
            TraceEvent::run_failed(&run_id, &agent_id, error_msg.clone().unwrap_or_default())
                .with_task_id(&task_id)
                .with_head(
                    DpmlHead::failed(error_msg.clone().unwrap_or_default())
                        .with_token_usage(input_tokens as u32, output_tokens as u32),
                )
        };
        registry.publish(&task_id, &agent_id, end_event).await;
    }

    // 生成 SUMMARY.txt
    let summary = utils::generate_summary(
        &run_id,
        &agent_id,
        &user_message,
        &tool_steps,
        &output,
        &status,
        &error_msg,
        request.parent_agent_id.as_deref(),
    );
    let _ = std::fs::write(run_dir.join("SUMMARY.txt"), &summary);

    // ========== Run 结束时检查 shell 等造成的文件变化 ==========
    // 遍历有版本记录的文件，检查是否有未记录的修改
    if status == RunStatus::Completed && !utils::is_agent_mode(&task_id) {
        check_and_commit_side_effect_files(&task_id, &run_id, &user_message);
    }

    // 注销并通知调度器
    registry.unregister(&task_id, &agent_id).await;
    tracing::info!("Run {} completed with status {:?}", run_id, status);

    // ========== 推送 History Stats 更新 ==========
    // Run 结束后，重新计算并推送 history stats 给前端
    if !utils::is_agent_mode(&task_id) {
        let history_manager = get_history_manager();
        let stats = history_manager.get_history_stats(&task_id).await;
        registry
            .publish_history_stats(
                &task_id,
                stats.history_summary_tokens,
                stats.history_messages_tokens,
                stats.has_summary,
                stats.recent_messages_count,
            )
            .await;
        tracing::debug!(
            "Published history stats for task {}: summary={}, messages={}",
            task_id,
            stats.history_summary_tokens,
            stats.history_messages_tokens
        );
    }

    // ========== 多智能体：创建 return run ==========
    // 如果这是一个 delegate run，需要创建 return run 把结果带回父 agent
    if request.run_mode.as_deref() == Some("delegate") {
        if let Some(parent_agent_id) = &request.parent_agent_id {
            // queue_id 用于 LLM 关联 call_agent 的结果
            let queue_id = queued_request.queue_id.clone();
            if let Err(e) = create_return_run(
                &task_id,
                parent_agent_id,
                &agent_id, // 子智能体 ID
                &run_id,
                &queue_id,
                &request,
                &output,
                status,
            )
            .await
            {
                tracing::error!("Failed to create return run: {}", e);
            }
        }
    }

    // 唤醒调度器检查下一个队列项
    notify.notify_one();
}

/// Run 结束时检查 shell 等造成的文件变化，并 commit 新版本
fn check_and_commit_side_effect_files(task_id: &str, run_id: &str, user_message: &str) {
    let workspace_root = get_workspace_root();
    let task_dir = workspace_root.join("tasks").join(task_id);
    let versions_dir = task_dir.join(".at").join("versions");

    if !versions_dir.exists() {
        return;
    }

    // 初始化 BlobStore
    let store = match BlobStore::new(&task_dir) {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to init BlobStore for side effect check: {}", e);
            return;
        }
    };

    // 遍历所有版本索引文件
    let index_files: Vec<PathBuf> = std::fs::read_dir(&versions_dir)
        .ok()
        .and_then(|entries| {
            entries
                .filter_map(|e| e.ok())
                .filter(|e| {
                    e.path()
                        .extension()
                        .map(|ext| ext == "jsonl")
                        .unwrap_or(false)
                })
                .map(|e| e.path())
                .collect::<Vec<_>>()
                .into()
        })
        .unwrap_or_default();

    for index_file in index_files {
        // 从索引文件获取文件路径和最后的 blob_id
        let (path, last_blob_id) = get_path_and_last_blob_id(&index_file);
        if path.is_empty() {
            continue;
        }

        // 检查文件是否存在
        let file_path = task_dir.join(&path);
        if !file_path.exists() || !file_path.is_file() {
            continue;
        }

        // 读取当前内容并计算 hash
        let content = match std::fs::read(&file_path) {
            Ok(c) => c,
            Err(_) => continue,
        };
        let current_hash = BlobStore::content_hash(&content);

        // 如果 hash 不同，commit 新版本
        if current_hash != last_blob_id {
            tracing::info!(
                "Side effect detected for {}: old={}, new={}, user_message={:?}",
                path,
                last_blob_id,
                current_hash,
                user_message
            );
            if let Err(e) = store.commit(
                &path,
                &content,
                run_id,
                CommitType::Patch,
                Some(user_message),
            ) {
                tracing::error!("Failed to commit side effect version for {}: {}", path, e);
            }
        }
    }
}

/// 从索引文件获取文件路径和最后一个版本记录的 blob_id
fn get_path_and_last_blob_id(index_file: &PathBuf) -> (String, String) {
    let content = match std::fs::read_to_string(index_file) {
        Ok(c) => c,
        Err(_) => return (String::new(), String::new()),
    };

    let mut path = String::new();
    let mut last_blob_id = String::new();

    for line in content.lines() {
        if let Ok(record) = serde_json::from_str::<IndexRecord>(line) {
            match record {
                IndexRecord::Meta { path: p, .. } => {
                    path = p;
                }
                IndexRecord::Version { blob_id, .. } => {
                    last_blob_id = blob_id;
                }
                IndexRecord::Delete { .. } => {
                    // 删除记录后，重置 last_blob_id（文件已不存在）
                    last_blob_id = String::new();
                }
            }
        }
    }

    (path, last_blob_id)
}
