//! Run 调度器
//!
//! 负责监控队列并启动可执行的 Run。
//! 采用 Monitor 模式：WSHandler 只入队，调度器负责调度执行。
//!
//! 关键改进：使用原子操作 dequeue_and_pre_register 防止 race condition。
//! 在取出队列项的同时完成预注册，确保同一 agent 不会有多个并发 run。

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use artifacttrace_core::{TraceEvent, DpmlHead, DpmlTail, DpmlDataRef, TraceEventType};
use artifacttrace_executor::runner::{
    EventCallback, PromptBuilder, RunExecutor, TextSelection, ToolRegistry, UiContext,
    register_builtin_tools,
};
use artifacttrace_executor::runner::mcp::manager::get_mcp_manager;
use artifacttrace_llm::ChatMessage;
use artifacttrace_trace::FileTracer;
use tokio::sync::{broadcast, mpsc, Notify};

use crate::run_registry::{get_run_registry, QueuedRunRequest};
use crate::history::get_history_manager;

use super::utils;

/// 启动调度器
///
/// 调度器是一个独立的 tokio task，持续监控队列并启动可执行的 Run。
/// 使用 dequeue_and_pre_register 实现原子操作，防止 race condition。
pub fn start_scheduler(workspace_root: PathBuf) {
    let registry = get_run_registry();
    let notify = registry.get_wakeup();
    let workspace = workspace_root.clone();

    tokio::spawn(async move {
        tracing::info!("Run scheduler started");

        loop {
            // 等待唤醒
            notify.notified().await;

            // 尝试调度所有可执行的队列项
            // 使用原子操作：取出队列项并预注册
            while let Some((task_id, agent_id, request, run_id, event_tx, cancelled_flag, tracer)) =
                registry.dequeue_and_pre_register().await
            {
                let ws = workspace.clone();
                let notify_clone = notify.clone();

                tracing::info!(
                    "Scheduler: atomically started queued run {} for ({}, {}), queue_id={}",
                    run_id, task_id, agent_id, request.queue_id
                );

                tokio::spawn(execute_run_worker(
                    ws, request, run_id, task_id, agent_id, event_tx, cancelled_flag, tracer, notify_clone
                ));
            }
        }
    });
}

/// 执行 Run 的 Worker
///
/// 这是一个独立的 tokio task，负责执行单个 Run。
/// 完成后通知调度器检查队列。
///
/// 改进：接收预注册的资源，不再需要调用 register()，防止 race condition。
async fn execute_run_worker(
    workspace_root: PathBuf,
    queued_request: QueuedRunRequest,
    run_id: String,
    task_id: String,
    agent_id: String,
    _event_tx: broadcast::Sender<TraceEvent>,
    cancelled_flag: Arc<AtomicBool>,
    _tracer: Arc<FileTracer>,  // tracer 已在预注册时创建，由 registry 管理
    notify: Arc<Notify>,
) {
    let request = queued_request.request;
    let _queue_id = queued_request.queue_id;

    // 解析参数获取 working_dir
    let mode = request.mode.as_deref().unwrap_or("task");
    let working_dir = match parse_request_params(&workspace_root, &request, mode, &task_id, &agent_id) {
        Ok(dir) => dir,
        Err(e) => {
            tracing::error!("Failed to parse request params: {}", e);
            // 发送失败事件
            let fail_event = TraceEvent::run_failed(&run_id, &agent_id, e.clone())
                .with_task_id(&task_id);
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
    let history_manager = crate::history::get_history_manager();
    let state = history_manager.get_state(&task_id).await;
    let after_run_id = state.last_compacted_run_id.clone();

    // 加载历史消息
    let history_messages = load_history(
        &workspace_root,
        &task_id,
        &agent_id,
        &request,
        after_run_id.as_deref(),
    );

    // 创建 run 目录
    if !run_dir.exists() {
        if let Err(e) = std::fs::create_dir_all(&run_dir) {
            tracing::error!("Failed to create run dir: {}", e);
            let fail_event = TraceEvent::run_failed(&run_id, &agent_id, e.to_string())
                .with_task_id(&task_id);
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
    let start_event = TraceEvent::run_started(&run_id, &agent_id)
        .with_task_id(&task_id);
    registry.publish(&task_id, &agent_id, start_event).await;

    // 加载 Agent
    let agent = match utils::load_agent(&workspace_root, &agent_id) {
        Ok(a) => a,
        Err(e) => {
            tracing::error!("Failed to load agent: {}", e);
            let fail_event = TraceEvent::run_failed(&run_id, &agent_id, e.clone())
                .with_task_id(&task_id);
            registry.publish(&task_id, &agent_id, fail_event).await;
            registry.unregister(&task_id, &agent_id).await;
            notify.notify_one();
            return;
        }
    };

    // 构建系统提示词
    let agent_dir = workspace_root.join("agents").join(&agent_id);
    let mut prompt_builder = PromptBuilder::new(
        if utils::is_agent_mode(&task_id) { None } else { Some(working_dir.clone()) },
        Some(agent_dir.clone()),
    ).with_working_dir(working_dir.clone());

    // 注入 UI 上下文
    if let Some(ref ctx) = request.context {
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

    // 获取 History Summary (Layer 2)
    if let Some(summary) = history_manager.get_summary(&task_id).await {
        prompt_builder = prompt_builder.with_history_summary(&summary);
        tracing::debug!("Loaded history summary for task {}", task_id);
    }

    // 获取工具定义
    let tools = Arc::new(ToolRegistry::new());
    register_builtin_tools(&tools);

    // 始终注册 callagent 工具，权限由 filtered_definitions 控制
    artifacttrace_executor::runner::register_callagent_tool(&tools);

    // 注册 MCP 工具
    let mcp_manager = get_mcp_manager();
    if let Err(e) = mcp_manager.register_tools(&tools).await {
        tracing::warn!("Failed to register MCP tools: {}", e);
    }

    let tool_definitions = tools.get_definitions();
    tracing::info!(
        "Total {} tool definitions registered for agent {} (mode={:?})",
        tool_definitions.len(), agent_id, agent.tool_permissions.mode
    );

    // 提取用户消息
    let user_message = utils::extract_user_message(&request.inputs.clone().unwrap_or(serde_json::Value::Null));

    // 构建完整 messages 数组 (5层架构)
    let messages = prompt_builder.build_all_layers(&user_message, &history_messages);
    let original_messages_count = messages.len();
    tracing::info!(
        "Built {} messages for run {} (Layer 1+2+3+4+5)",
        original_messages_count, run_id
    );

    // 创建 LLM provider
    let llm = match utils::create_llm_provider(&workspace_root) {
        Ok(l) => l,
        Err(e) => {
            tracing::error!("Failed to create LLM provider: {}", e);
            let fail_event = TraceEvent::run_failed(&run_id, &agent_id, e.clone())
                .with_task_id(&task_id);
            registry.publish(&task_id, &agent_id, fail_event).await;
            registry.unregister(&task_id, &agent_id).await;
            notify.notify_one();
            return;
        }
    };

    // 创建事件转发通道：回调发送事件，主循环接收并调用 registry.publish() 持久化
    // 注意：不使用 spawn，在主循环中顺序处理以保持事件顺序
    let (event_forward_tx, mut event_forward_rx) = mpsc::channel::<TraceEvent>(256);

    // 克隆 sender 用于回调（原始 sender 用于在执行完成后关闭通道）
    let event_forward_tx_clone = event_forward_tx.clone();

    // 事件回调：发送到转发通道（同步，适合在闭包中调用）
    let task_id_cb = task_id.clone();
    let agent_id_cb = agent_id.clone();
    let run_id_cb = run_id.clone();

    let event_callback: EventCallback = Box::new(move |event_type: &str, data: &str| {
        if let Ok(json) = serde_json::from_str::<serde_json::Value>(data) {
            if let Some(evt) = parse_executor_event(event_type, &json, &run_id_cb, &agent_id_cb, &task_id_cb) {
                // 发送到转发通道，由主循环顺序处理
                let _ = event_forward_tx_clone.try_send(evt);
            }
        }
    });

    // 执行 - 同时处理事件转发以保证顺序
    let executor = RunExecutor::new(llm, tools).with_event_callback(event_callback);

    // 启动事件转发任务（使用 join 确保所有事件处理完再继续）
    let registry_clone = registry.clone();
    let task_id_forward = task_id.clone();
    let agent_id_forward = agent_id.clone();

    let forwarder_handle = tokio::spawn(async move {
        while let Some(evt) = event_forward_rx.recv().await {
            registry_clone.publish(&task_id_forward, &agent_id_forward, evt).await;
        }
        tracing::debug!("Event forwarder stopped for ({}, {})", task_id_forward, agent_id_forward);
    });

    let result = executor.execute_with_messages(
        &run_id,
        &task_id,
        &agent_id,
        messages,
        Some(working_dir.clone()),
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
        // Inheritance parameters (for callagent)
        request.history_mode.clone(),
        request.context.clone(),
        request.mode.clone(),
    ).await;

    // 先 drop executor，这样 callback 中的 sender clone 会被释放
    // 然后通道才能关闭，forwarder 才能退出
    drop(executor);

    // 再 drop 原始 sender，确保通道关闭
    drop(event_forward_tx);

    // 等待所有事件处理完成
    let _ = forwarder_handle.await;

    // 处理结果
    let (mut status, mut output, mut error_msg, mut tool_steps, mut input_tokens, mut output_tokens) = match result {
        Ok(r) => (r.status, r.output, r.error, r.tool_steps, r.total_input_tokens, r.total_output_tokens),
        Err(e) => {
            tracing::error!("Run {} failed: {}", run_id, e);
            (artifacttrace_core::RunStatus::Failed, String::new(), Some(e.to_string()), vec![], 0, 0)
        }
    };

    // If the run failed with a context-overflow-like error,
    // auto-compact history and retry once.
    if status == artifacttrace_core::RunStatus::Failed {
        if let Some(ref err) = error_msg {
            // More precise detection: only trigger compact for actual context overflow errors
            // Not for other 400 errors like "tool_call_id not found"
            if err.contains("context") || err.contains("too long") || err.contains("token limit") || err.contains("maximum context") {
                tracing::info!(
                    "Run failed with context overflow for task {}. Triggering auto-compact + retry.",
                    task_id
                );

                // Step 1: Compact history
                let history_manager = get_history_manager();
                let compact_ok = match crate::history::compact_history(
                    &history_manager, &task_id, Some(&agent_id), 1
                ).await {
                    Ok(compact_result) => {
                        tracing::info!(
                            "Auto-compact on error: {} runs compacted, saved {} tokens for task {}",
                            compact_result.compacted_runs, compact_result.saved_tokens, task_id
                        );
                        true
                    }
                    Err(compact_err) => {
                        tracing::warn!("Auto-compact on error failed for task {}: {}", task_id, compact_err);
                        false
                    }
                };

                // Step 2: Retry with compacted history
                if compact_ok {
                    tracing::info!("Retrying run for task {} after compact...", task_id);

                    // Reload history with compacted summary
                    let retry_state = history_manager.get_state(&task_id).await;
                    let retry_after_run_id = retry_state.last_compacted_run_id.clone();
                    let retry_history = load_history(
                        &workspace_root, &task_id, &agent_id, &request,
                        retry_after_run_id.as_deref(),
                    );

                    // Rebuild prompt with fresh history summary
                    let mut retry_prompt_builder = PromptBuilder::new(
                        if utils::is_agent_mode(&task_id) { None } else { Some(working_dir.clone()) },
                        Some(agent_dir.clone()),
                    ).with_working_dir(working_dir.clone());

                    if let Some(ref ctx) = request.context {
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
                        retry_prompt_builder = retry_prompt_builder.with_ui_context(ui_context);
                    }

                    if let Some(summary) = history_manager.get_summary(&task_id).await {
                        retry_prompt_builder = retry_prompt_builder.with_history_summary(&summary);
                    }

                    let retry_messages = retry_prompt_builder.build_all_layers(&user_message, &retry_history);
                    tracing::info!(
                        "Retry: built {} messages (was {} before compact)",
                        retry_messages.len(), original_messages_count
                    );

                    // Re-create LLM, tools, executor for retry
                    if let Ok(retry_llm) = utils::create_llm_provider(&workspace_root) {
                        let retry_tools = Arc::new(ToolRegistry::new());
                        register_builtin_tools(&retry_tools);
                        artifacttrace_executor::runner::register_callagent_tool(&retry_tools);
                        let mcp_manager = get_mcp_manager();
                        let _ = mcp_manager.register_tools(&retry_tools).await;

                        // New run ID for retry
                        let retry_run_id = utils::generate_run_id();
                        let retry_run_dir = if utils::is_agent_mode(&task_id) {
                            utils::get_agent_run_dir(&workspace_root, &agent_id, &retry_run_id)
                        } else {
                            utils::get_run_dir(&workspace_root, &task_id, &retry_run_id)
                        };
                        let _ = std::fs::create_dir_all(&retry_run_dir);

                        // Register retry run
                        let (_retry_event_tx, retry_cancelled) = registry.register(&task_id, &agent_id, &retry_run_id).await;

                        let retry_start_event = TraceEvent::run_started(&retry_run_id, &agent_id)
                            .with_task_id(&task_id);
                        registry.publish(&task_id, &agent_id, retry_start_event).await;

                        // Event forwarding for retry
                        let (retry_tx, mut retry_rx) = mpsc::channel::<TraceEvent>(256);
                        let retry_tx_clone = retry_tx.clone();
                        let task_id_retry = task_id.clone();
                        let agent_id_retry = agent_id.clone();
                        let retry_run_id_clone = retry_run_id.clone();

                        let retry_callback: EventCallback = Box::new(move |event_type: &str, data: &str| {
                            if let Ok(json) = serde_json::from_str::<serde_json::Value>(data) {
                                if let Some(evt) = parse_executor_event(event_type, &json, &retry_run_id_clone, &agent_id_retry, &task_id_retry) {
                                    let _ = retry_tx_clone.try_send(evt);
                                }
                            }
                        });

                        let registry_retry = registry.clone();
                        let task_id_fwd = task_id.clone();
                        let agent_id_fwd = agent_id.clone();
                        let retry_fwd_handle = tokio::spawn(async move {
                            while let Some(evt) = retry_rx.recv().await {
                                registry_retry.publish(&task_id_fwd, &agent_id_fwd, evt).await;
                            }
                        });

                        let retry_executor = RunExecutor::new(retry_llm, retry_tools)
                            .with_event_callback(retry_callback);

                        let retry_result = retry_executor.execute_with_messages(
                            &retry_run_id, &task_id, &agent_id,
                            retry_messages,
                            Some(working_dir.clone()),
                            agent.tool_permissions.clone(),
                            Some(retry_cancelled.clone()),
                            request.depth,
                            request.root_run_id.clone(),
                            request.parent_run_id.clone(),
                            artifacttrace_core::settings().map(|s| s.max_agent_depth).unwrap_or(4),
                            artifacttrace_core::settings().map(|s| s.max_callagent_per_run).unwrap_or(4),
                            request.run_mode.clone(),
                            request.parent_agent_id.clone(),
                            request.history_mode.clone(),
                            request.context.clone(),
                            request.mode.clone(),
                        ).await;

                        drop(retry_executor);
                        drop(retry_tx);
                        let _ = retry_fwd_handle.await;

                        // Use retry result
                        match retry_result {
                            Ok(r) => {
                                status = r.status;
                                output = r.output;
                                error_msg = r.error;
                                tool_steps = r.tool_steps;
                                input_tokens = r.total_input_tokens;
                                output_tokens = r.total_output_tokens;
                                tracing::info!("Retry run {} completed with status {:?}", retry_run_id, status);
                            }
                            Err(e) => {
                                tracing::error!("Retry run {} failed: {}", retry_run_id, e);
                                status = artifacttrace_core::RunStatus::Failed;
                                output = String::new();
                                error_msg = Some(format!("Retry after compact also failed: {}", e));
                                tool_steps = vec![];
                                input_tokens = 0;
                                output_tokens = 0;
                            }
                        }

                        // Emit retry run end event
                        let retry_end_event = if status == artifacttrace_core::RunStatus::Completed {
                            TraceEvent::run_completed(&retry_run_id, &agent_id)
                                .with_task_id(&task_id)
                                .with_head(DpmlHead::success().with_token_usage(input_tokens as u32, output_tokens as u32))
                        } else {
                            TraceEvent::run_failed(&retry_run_id, &agent_id, error_msg.clone().unwrap_or_default())
                                .with_task_id(&task_id)
                                .with_head(DpmlHead::failed(error_msg.clone().unwrap_or_default())
                                    .with_token_usage(input_tokens as u32, output_tokens as u32))
                        };
                        registry.publish(&task_id, &agent_id, retry_end_event).await;

                        let retry_summary = utils::generate_summary(&retry_run_id, &agent_id, &user_message, &tool_steps, &output, &status, &error_msg);
                        let _ = std::fs::write(retry_run_dir.join("SUMMARY.txt"), &retry_summary);

                        registry.unregister(&task_id, &agent_id).await;
                    }
                }
            }
        }
    }

    // 发送完成事件
    let end_event = if status == artifacttrace_core::RunStatus::Completed {
        TraceEvent::run_completed(&run_id, &agent_id)
            .with_task_id(&task_id)
            .with_head(DpmlHead::success().with_token_usage(input_tokens as u32, output_tokens as u32))
    } else {
        TraceEvent::run_failed(&run_id, &agent_id, error_msg.clone().unwrap_or_default())
            .with_task_id(&task_id)
            .with_head(DpmlHead::failed(error_msg.clone().unwrap_or_default())
                .with_token_usage(input_tokens as u32, output_tokens as u32))
    };
    registry.publish(&task_id, &agent_id, end_event).await;

    // 生成 SUMMARY.txt
    let summary = utils::generate_summary(&run_id, &agent_id, &user_message, &tool_steps, &output, &status, &error_msg);
    let _ = std::fs::write(run_dir.join("SUMMARY.txt"), &summary);

    // 注销并通知调度器
    registry.unregister(&task_id, &agent_id).await;
    tracing::info!("Run {} completed with status {:?}", run_id, status);

    // ========== 推送 History Stats 更新 ==========
    // Run 结束后，重新计算并推送 history stats 给前端
    if !utils::is_agent_mode(&task_id) {
        let history_manager = get_history_manager();
        let stats = history_manager.get_history_stats(&task_id).await;
        registry.publish_history_stats(
            &task_id,
            stats.history_summary_tokens,
            stats.history_messages_tokens,
            stats.has_summary,
            stats.recent_messages_count,
        ).await;
        tracing::debug!(
            "Published history stats for task {}: summary={}, messages={}",
            task_id, stats.history_summary_tokens, stats.history_messages_tokens
        );
    }

    // ========== 多智能体：创建 return run ==========
    // 如果这是一个 delegate run，需要创建 return run 把结果带回父 agent
    if request.run_mode.as_deref() == Some("delegate") {
        if let Some(parent_agent_id) = &request.parent_agent_id {
            if let Err(e) = create_return_run(
                &task_id,
                parent_agent_id,
                &agent_id,  // 子智能体 ID
                &run_id,
                &request,
                &output,
                status,
            ).await {
                tracing::error!("Failed to create return run: {}", e);
            }
        }
    }

    // 唤醒调度器检查下一个队列项
    notify.notify_one();
}

// ============================================================================
// 辅助函数
// ============================================================================

fn parse_request_params(
    workspace_root: &PathBuf,
    _request: &crate::ws::message::RunsStartParams,
    mode: &str,
    task_id: &str,
    agent_id: &str,
) -> Result<PathBuf, String> {
    if mode == "agent" {
        let agent_dir = workspace_root.join("agents").join(agent_id);
        if !agent_dir.exists() {
            return Err(format!("Agent {} not found", agent_id));
        }
        Ok(agent_dir)
    } else {
        let task_dir = workspace_root.join("tasks").join(task_id);
        if !task_dir.exists() {
            return Err(format!("Task {} not found", task_id));
        }
        Ok(task_dir)
    }
}

fn load_history(
    workspace_root: &PathBuf,
    task_id: &str,
    agent_id: &str,
    request: &crate::ws::message::RunsStartParams,
    after_run_id: Option<&str>,  // 只加载在这个 run_id 之后的 run
) -> Vec<ChatMessage> {
    let history_mode = request.history_mode.as_deref().unwrap_or("one_on_one");
    let filter_by_agent = history_mode != "workgroup";

    if utils::is_agent_mode(task_id) {
        let agent_run_dir = utils::get_agent_at_run_dir(workspace_root, agent_id);
        utils::load_agent_history_messages(&agent_run_dir, agent_id, 10)
    } else {
        let at_run_dir = utils::get_task_at_run_dir(workspace_root, task_id);
        utils::load_history_messages(&at_run_dir, task_id, agent_id, 10, filter_by_agent, after_run_id)
    }
}

/// 创建 return run - 将 delegate run 的结果带回父 agent
async fn create_return_run(
    task_id: &str,
    parent_agent_id: &str,
    child_agent_id: &str,  // 子智能体 ID
    child_run_id: &str,
    request: &crate::ws::message::RunsStartParams,
    output: &str,
    status: artifacttrace_core::RunStatus,
) -> Result<(), String> {
    // 检查深度限制
    let settings = artifacttrace_core::settings()
        .ok_or("Settings not available")?;
    let max_depth = settings.max_agent_depth;
    let child_depth = request.depth;

    if child_depth + 1 > max_depth {
        tracing::warn!(
            "Skipping return run: depth {} would exceed max {}",
            child_depth + 1, max_depth
        );
        return Ok(());
    }

    // 构建 return run 请求
    let return_request = crate::ws::message::RunsStartParams {
        task_id: Some(task_id.to_string()),
        agent_id: Some(parent_agent_id.to_string()),
        mode: Some("task".to_string()),
        inputs: Some(serde_json::json!({
            "child_run_id": child_run_id,
            "child_agent_id": child_agent_id,
            "child_result": output,
            "child_status": format!("{:?}", status),
        })),
        depth: child_depth + 1,
        parent_run_id: None,  // return run 不需要 parent_run_id
        // 设置 parent_agent_id 为子智能体 ID，这样在 return_run 执行时，caller_agent_id 就是子智能体
        parent_agent_id: Some(child_agent_id.to_string()),
        root_run_id: request.root_run_id.clone(),
        run_mode: Some("return".to_string()),
        ..Default::default()
    };

    // 入队 return run
    let registry = get_run_registry();
    registry.enqueue_only(task_id, parent_agent_id, return_request).await;

    tracing::info!(
        "Created return run for agent {} with depth {} (from child agent {})",
        parent_agent_id, child_depth + 1, child_agent_id
    );

    Ok(())
}

/// 解析 executor 发送的事件
fn parse_executor_event(
    event_type: &str,
    json: &serde_json::Value,
    run_id: &str,
    agent_id: &str,
    task_id: &str,
) -> Option<TraceEvent> {
    match event_type {
        "model_call_started" => {
            let step_id = json.get("step_id").and_then(|v| v.as_str());
            let model_call_id = json.get("model_call_id").and_then(|v| v.as_str()).unwrap_or_default();
            let model_name = json.get("model_name").and_then(|v| v.as_str()).unwrap_or_default();

            // 解析 inputs 数组 - executor 发送的是对象数组，尝试直接反序列化为 DpmlDataRef
            let inputs: Vec<DpmlDataRef> = json.get("inputs")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter().filter_map(|i| {
                        // 尝试直接反序列化
                        serde_json::from_value(i.clone()).ok()
                    }).collect()
                })
                .unwrap_or_default();

            let mut evt = TraceEvent::model_call_started(run_id, agent_id, model_call_id, model_name, inputs);
            if let Some(id) = step_id {
                evt = evt.with_step(id);
            }
            Some(evt.with_task_id(task_id))
        }
        "model_call_completed" => {
            let step_id = json.get("step_id").and_then(|v| v.as_str());
            let model_call_id = json.get("model_call_id").and_then(|v| v.as_str()).unwrap_or_default();
            let model_name = json.get("model_name").and_then(|v| v.as_str()).unwrap_or_default();
            let response_content = json.get("content").and_then(|v| v.as_str()).map(|s| s.to_string());
            let response_type = json.get("response_type").and_then(|v| v.as_str()).unwrap_or("text");
            let duration_ms = json.get("duration_ms").and_then(|v| v.as_u64()).unwrap_or(0);

            // 解析 tool_calls（如果存在）
            let tool_calls: Vec<serde_json::Value> = json.get("tool_calls")
                .and_then(|v| v.as_array())
                .map(|arr| arr.clone())
                .unwrap_or_default();

            // 解析 token_usage 对象
            let (input_tokens, output_tokens) = json.get("token_usage")
                .map(|tu| {
                    let input = tu.get("input").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                    let output = tu.get("output").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                    (input, output)
                })
                .unwrap_or((0, 0));

            // Build outputs including tool_call_requests
            let mut head = DpmlHead::success()
                .with_duration(duration_ms)
                .with_token_usage(input_tokens, output_tokens);

            // Add text output if present
            if let Some(ref content) = response_content {
                if response_type == "text" && !content.is_empty() {
                    head = head.add_output(DpmlDataRef::text(model_call_id).with_content(content, 0));
                }
            }

            // Add tool_call_requests
            for tc in &tool_calls {
                let tc_id = tc.get("id").and_then(|v| v.as_str()).unwrap_or_default();
                let tc_name = tc.get("name").and_then(|v| v.as_str()).unwrap_or_default();
                let tc_args = tc.get("arguments").cloned().unwrap_or(serde_json::Value::Null);
                head = head.add_output(DpmlDataRef::tool_call_request(tc_id, tc_name, &tc_args));
            }

            let mut evt = TraceEvent::new(TraceEventType::ModelCallCompleted, run_id, agent_id)
                .with_task_id(task_id)
                .with_tail(DpmlTail::model(model_name))
                .with_head(head);
            if let Some(id) = step_id {
                evt = evt.with_step(id);
            }
            evt = evt.with_model_call_id(model_call_id);
            Some(evt)
        }
        "model_call_failed" => {
            let step_id = json.get("step_id").and_then(|v| v.as_str());
            let model_call_id = json.get("model_call_id").and_then(|v| v.as_str()).unwrap_or_default();
            let model_name = json.get("model_name").and_then(|v| v.as_str()).unwrap_or_default();
            let error = json.get("error").and_then(|v| v.as_str()).unwrap_or_default();

            let mut evt = TraceEvent::model_call_failed(run_id, agent_id, model_call_id, model_name, error);
            if let Some(id) = step_id {
                evt = evt.with_step(id);
            }
            Some(evt.with_task_id(task_id))
        }
        "model_call_chunk" => {
            let content = json.get("content").and_then(|v| v.as_str()).unwrap_or_default();
            Some(TraceEvent::model_call_chunk_with_context(run_id, agent_id, task_id, content))
        }
        "tool_call_chunk" => {
            // Tool call streaming progress - not persisted, only pushed to frontend
            let tool_call_id = json.get("tool_call_id").and_then(|v| v.as_str()).unwrap_or_default();
            let tool_name = json.get("tool_name").and_then(|v| v.as_str()).unwrap_or_default();
            let arguments_delta = json.get("arguments_delta").and_then(|v| v.as_str()).unwrap_or_default();
            let arguments_length = json.get("arguments_length").and_then(|v| v.as_u64()).unwrap_or(0) as usize;

            Some(TraceEvent::tool_call_chunk(run_id, tool_call_id, tool_name, arguments_delta, arguments_length))
        }
        "tool_call_started" => {
            let step_id = json.get("step_id").and_then(|v| v.as_str());
            let tool_call_id = json.get("tool_call_id").and_then(|v| v.as_str());
            let tool_name = json.get("tool_name").and_then(|v| v.as_str()).unwrap_or_default();
            let arguments = json.get("arguments").cloned().unwrap_or(serde_json::Value::Null);
            let input_files: Vec<String> = json.get("input_files")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(|i| i.as_str().map(|s| s.to_string())).collect())
                .unwrap_or_default();

            let mut tail = DpmlTail::tool(tool_name).add_config("arguments", arguments);
            for f in &input_files {
                tail = tail.add_input(DpmlDataRef::file_read(f));
            }

            let mut evt = TraceEvent::new(TraceEventType::ToolCallStarted, run_id, agent_id)
                .with_task_id(task_id)
                .with_tail(tail);
            if let Some(id) = step_id {
                evt = evt.with_step(id);
            }
            if let Some(id) = tool_call_id {
                evt = evt.with_tool_call_id(id);
            }
            Some(evt)
        }
        "tool_call_completed" => {
            let step_id = json.get("step_id").and_then(|v| v.as_str());
            let tool_call_id = json.get("tool_call_id").and_then(|v| v.as_str());
            let tool_name = json.get("tool_name").and_then(|v| v.as_str()).unwrap_or_default();
            let duration_ms = json.get("duration_ms").and_then(|v| v.as_u64()).unwrap_or(0);

            // Tool 返回结果 (serde_json::Value，可能是字符串或对象)
            let result_value = json.get("result");
            let result_str = result_value.and_then(|v| {
                // 尝试直接作为字符串
                v.as_str().map(|s| s.to_string())
                    .or_else(|| {
                        // 如果是 JSON 对象，序列化为字符串
                        serde_json::to_string(v).ok()
                    })
            }).unwrap_or_default();

            // 读取的文件（input_files）- 作为输出记录
            let input_files: Vec<String> = json.get("input_files")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(|i| i.as_str().map(|s| s.to_string())).collect())
                .unwrap_or_default();

            // 写入的文件（output_files）
            let output_files: Vec<String> = json.get("output_files")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(|i| i.as_str().map(|s| s.to_string())).collect())
                .unwrap_or_default();

            // 修改的文件（modified_files）
            let modified_files: Vec<String> = json.get("modified_files")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(|i| i.as_str().map(|s| s.to_string())).collect())
                .unwrap_or_default();

            let mut head = DpmlHead::success().with_duration(duration_ms);

            // Tool output (返回内容)
            if !result_str.is_empty() {
                head = head.add_output(DpmlDataRef::tool_output(tool_call_id.unwrap_or_default()).with_content(&result_str, 0));
            }

            // 读取的文件用 Read ref_type
            for f in &input_files {
                head = head.add_output(DpmlDataRef::file_read(f));
            }

            // 写入的文件用 Write ref_type
            for f in &output_files {
                head = head.add_output(DpmlDataRef::file_write(f));
            }

            // 修改的文件用 Modify ref_type
            for f in &modified_files {
                head = head.add_output(DpmlDataRef::file_modify(f));
            }

            let mut evt = TraceEvent::new(TraceEventType::ToolCallCompleted, run_id, agent_id)
                .with_task_id(task_id)
                .with_tail(DpmlTail::tool(tool_name))
                .with_head(head);
            if let Some(id) = step_id {
                evt = evt.with_step(id);
            }
            if let Some(id) = tool_call_id {
                evt = evt.with_tool_call_id(id);
            }
            Some(evt)
        }
        "tool_call_failed" => {
            let step_id = json.get("step_id").and_then(|v| v.as_str());
            let tool_call_id = json.get("tool_call_id").and_then(|v| v.as_str());
            let tool_name = json.get("tool_name").and_then(|v| v.as_str()).unwrap_or_default();
            let error = json.get("error").and_then(|v| v.as_str()).unwrap_or_default();

            let mut evt = TraceEvent::new(TraceEventType::ToolCallFailed, run_id, agent_id)
                .with_task_id(task_id)
                .with_tail(DpmlTail::tool(tool_name))
                .with_head(DpmlHead::failed(error));
            if let Some(id) = step_id {
                evt = evt.with_step(id);
            }
            if let Some(id) = tool_call_id {
                evt = evt.with_tool_call_id(id);
            }
            Some(evt)
        }
        "run_cancelled" => {
            let step_id = json.get("step_id").and_then(|v| v.as_str());
            let mut evt = TraceEvent::new(TraceEventType::RunCancelled, run_id, agent_id)
                .with_head(DpmlHead::failed("Cancelled by user".to_string()));
            if let Some(id) = step_id {
                evt = evt.with_step(id);
            }
            Some(evt.with_task_id(task_id))
        }
        _ => None,
    }
}