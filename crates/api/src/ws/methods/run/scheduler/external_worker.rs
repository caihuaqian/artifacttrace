//! External Agent Scheduler Worker
//!
//! 与内置智能体的 worker.rs 保持一致的架构：
//! - 监听 ExternalAgentQueue 的 Notify
//! - 通过 dequeue_and_pre_register() 原子取出请求
//! - 执行 external_agent_loop（统一处理五种命令）
//! - 完成后创建 return_run（与内置智能体一致）
//!
//! Return Run 机制：
//! - 在 scheduler worker 内统一处理
//! - 与内置智能体保持一致的实现（scheduler/worker.rs:370-384）
//!
//! 事件推送：
//! - 所有命令：run_started → run_completed
//! - takeover：额外推送 external_agent_takeover_completed
//! - status：额外推送 external_agent_status_completed
//! - update_context：额外推送 external_agent_update_context_completed

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use artifacttrace_core::{TraceEvent, RunStatus};
use artifacttrace_executor::{
    get_external_agent_queue,
    OutputCallback, TraceEventCallback, external_agent_loop,
    external_loop::StreamOutputParser,
    QueuedRequest,
};
use artifacttrace_trace::{FileTracer, Tracer};

use crate::run_registry::get_run_registry;
use crate::history::get_history_manager;

use super::super::utils;
use super::history::create_return_run;

/// 执行外置智能体的 Worker
///
/// 与 execute_run_worker() 保持一致的接口设计
pub async fn execute_external_agent_worker(
    workspace_root: PathBuf,
    queued_request: QueuedRequest,
    run_id: String,
    cancel_flag: Arc<AtomicBool>,
    notify: Arc<tokio::sync::Notify>,
) {
    let session_id = queued_request.session_id.clone();
    let task_id = queued_request.task_id.clone();
    let agent_id = queued_request.agent_id.clone();
    let command = queued_request.command.clone();
    let parent_agent_id = queued_request.parent_agent_id.clone();
    let parent_run_id = queued_request.parent_run_id.clone();
    let depth = queued_request.depth;
    let root_run_id = queued_request.root_run_id.clone();

    tracing::info!(
        "ExternalAgentWorker: starting run {} for agent {} (session {}, command {}, depth={})",
        run_id, agent_id, session_id, command, depth
    );

    // 从 params 提取执行参数
    let prompt = queued_request.params.get("prompt")
        .and_then(|p| p.as_str())
        .unwrap_or("")
        .to_string();
    let context_update = queued_request.params.get("context_update")
        .and_then(|p| p.as_str())
        .map(|s| s.to_string());
    let mut injection_plan = queued_request.params.get("injection_plan")
        .and_then(|p| serde_json::from_value(p.clone()).ok());
    let injected_files = queued_request.params.get("injected_files")
        .and_then(|p| p.as_array())
        .map(|arr| arr.iter()
            .filter_map(|item| item.as_str().map(|s| s.to_string()))
            .collect::<Vec<String>>()
        );

    // 获取 task_dir 用于文件路径解析
    let task_dir = workspace_root.join("tasks").join(&task_id);

    // 合并 injected_files 到 injection_plan.working_items
    if let Some(ref files) = injected_files {
        if !files.is_empty() {
            // 如果没有 injection_plan，创建一个空的
            let plan = injection_plan.get_or_insert_with(artifacttrace_core::InjectionPlan::empty);
            plan.add_injected_files(files, &task_dir);
            tracing::info!(
                "Merged {} injected_files into injection_plan.working_items for external agent run {}",
                files.len(), run_id
            );
        }
    }

    // ========== 创建 run 目录（根据 command 类型选择）==========
    // - init/send/update_context: 使用 .at/run/{run_id}/ （需要记录执行过程）
    // - takeover/status: 使用 .at/external_agents/{agent_id}/{run_id}/ （控制命令）
    let run_dir = match command.as_str() {
        "init" | "send" | "update_context" => {
            if utils::is_agent_mode(&task_id) {
                utils::get_agent_run_dir(&workspace_root, &agent_id, &run_id)
            } else {
                utils::get_run_dir(&workspace_root, &task_id, &run_id)
            }
        },
        "takeover" | "status" => {
            // 控制命令使用 agent 目录
            workspace_root
                .join("tasks")
                .join(&task_id)
                .join(".at")
                .join("external_agents")
                .join(&agent_id)
                .join(&run_id)
        },
        _ => {
            utils::get_run_dir(&workspace_root, &task_id, &run_id)
        }
    };

    if !run_dir.exists() {
        if let Err(e) = std::fs::create_dir_all(&run_dir) {
            tracing::error!("Failed to create run dir: {}", e);
            send_fail_event(&task_id, &agent_id, &run_id, &e.to_string());
            let queue = get_external_agent_queue();
            queue.mark_completed(&session_id).await;
            notify.notify_one();
            return;
        }
    }

    // 保存 injection_plan.json（如果存在）
    if let Some(plan) = &injection_plan {
        let input_dir = run_dir.join("input");
        if let Err(e) = std::fs::create_dir_all(&input_dir) {
            tracing::warn!("Failed to create input dir: {:?}", e);
        }
        let plan_path = input_dir.join("injection_plan.json");
        if let Ok(plan_json) = serde_json::to_string_pretty(plan) {
            if let Err(e) = std::fs::write(&plan_path, plan_json) {
                tracing::warn!("Failed to write injection_plan.json: {:?}", e);
            }
        }
    }

    // takeover/status 不需要完整的事件链和 stdio 输出
    // init/send/update_context 需要事件链和 stdio 输出
    let need_full_event_chain = command == "init" || command == "send" || command == "update_context";

    // 创建 tracer（仅 init/send 需要）
    let trace_path = run_dir.join("trace.jsonl");
    let tracer = if need_full_event_chain {
        Some(Arc::new(FileTracer::new(trace_path.clone())))
    } else {
        None
    };

    // 发送 run_started 事件（仅 init/send/update_context 需要）
    let registry = get_run_registry();
    if need_full_event_chain {
        let start_event = TraceEvent::run_started(&run_id, &agent_id)
            .with_task_id(&task_id);
        if let Some(ref t) = tracer {
            // 使用 FileTracer 的 append 方法
            if let Err(e) = t.append(&start_event).await {
                tracing::warn!("Failed to write run_started to trace.jsonl: {:?}", e);
            }
        }
        registry.publish_to_task(&task_id, &start_event).await;
    }

    // 获取 history 数据
    let history_manager = get_history_manager();
    let history_summary = history_manager.get_summary(&task_id).await;
    let recent_conversation = history_manager.load_recent_messages_text(&task_id, &agent_id, 10).await;

    // 创建回调（仅 init/send 需要）
    let output_callback = if need_full_event_chain {
        // Output callback - 用于推送实时输出
        // 用 StreamOutputParser 解析 stdout（codex JSONL / claude 文本）成统一的可读片段
        let registry_for_callback = registry.clone();
        let handle_for_output = tokio::runtime::Handle::current();
        let parser = Arc::new(Mutex::new(StreamOutputParser::new()));
        Some(Arc::new(
            move |run_id: &str, agent_id: &str, task_id: &str, call_id: &str, content: &str, _content_type: &str| {
                // 解析原始输出为可读片段
                let chunks = {
                    let mut p = parser.lock().unwrap();
                    p.feed(content)
                };

                for chunk in chunks {
                    let chunk_event = TraceEvent::external_call_output_chunk(
                        run_id, agent_id, task_id, call_id, &chunk.content, &chunk.content_type,
                    );
                    let reg = registry_for_callback.clone();
                    let event = chunk_event;
                    let tid = task_id.to_string();
                    let handle = handle_for_output.clone();
                    std::thread::spawn(move || {
                        handle.block_on(async {
                            reg.publish_to_task(&tid, &event).await;
                        });
                    });
                }
            }
        ) as OutputCallback)
    } else {
        None
    };

    let event_callback = if need_full_event_chain {
        // Event callback - 用于转发事件
        let task_id_for_callback = task_id.clone();
        let registry_for_event_callback = registry.clone();
        let handle_for_event = tokio::runtime::Handle::current();
        Some(Arc::new(
            move |event: &TraceEvent| {
                let reg = registry_for_event_callback.clone();
                let event = event.clone();
                let tid = task_id_for_callback.clone();
                let handle = handle_for_event.clone();
                std::thread::spawn(move || {
                    handle.block_on(async {
                        reg.publish_to_task(&tid, &event).await;
                    });
                });
            }
        ) as TraceEventCallback)
    } else {
        None
    };

    // 从排队的 context 提取用户选中的文本（RunStartContext.selection.text），
    // 注入到 selected_content.md，由 runner 的 <selected_content> 段注入提示词。
    let selected_content = queued_request.params.get("context")
        .and_then(|c| c.get("selection"))
        .and_then(|s| s.get("text"))
        .and_then(|t| t.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());

    // 执行外部智能体（统一处理五种命令）
    let result = external_agent_loop(
        run_id.clone(),
        task_id.clone(),
        agent_id.clone(),
        workspace_root.clone(),
        &command,  // 传入命令类型
        Some(prompt.clone()),
        context_update,
        history_summary,
        recent_conversation,
        selected_content,
        output_callback,
        event_callback,
        Some(cancel_flag),
    ).await;

    // 处理结果
    let (end_event, run_status, output, runner_result) = match result {
        Ok(r) => {
            tracing::info!("External agent completed: command={}, status={}, message_len={}",
                command, r.status, r.message.len());
            let status_ok = r.status == "success" || r.status == "completed" || r.status == "takeover_ready";
            if status_ok {
                (
                    TraceEvent::run_completed(&run_id, &agent_id)
                        .with_task_id(&task_id),
                    RunStatus::Completed,
                    r.message.clone(),
                    Some(r),  // 保存完整结果用于推送特定事件
                )
            } else {
                (
                    TraceEvent::run_failed(&run_id, &agent_id, &r.message)
                        .with_task_id(&task_id),
                    RunStatus::Failed,
                    r.message.clone(),
                    Some(r),
                )
            }
        },
        Err(e) => {
            tracing::error!("External agent failed: {}", e);
            (
                TraceEvent::run_failed(&run_id, &agent_id, e.to_string())
                    .with_task_id(&task_id),
                RunStatus::Failed,
                e.to_string(),
                None,
            )
        }
    };

    // 写入结束事件（仅 init/send 需要）
    if need_full_event_chain {
        if let Some(ref t) = tracer {
            if let Err(e) = t.append(&end_event).await {
                tracing::warn!("Failed to write run_completed to trace.jsonl: {:?}", e);
            }
        }
        registry.publish_to_task(&task_id, &end_event).await;
    }

    // ========== 根据 command 推送特定事件 ==========
    if let Some(r) = &runner_result {
        match command.as_str() {
            "takeover" => {
                // 推送 takeover_completed 事件
                let takeover_event = serde_json::json!({
                    "type": "external_agent_takeover_completed",
                    "task_id": task_id,
                    "agent_id": agent_id,
                    "run_id": run_id,
                    "status": r.status,
                    "message": r.message,
                    "takeover_type": r.takeover_type,
                    "takeover_url": r.takeover_url,
                    "takeover_command": r.takeover_command,
                });
                registry.publish_raw_to_task(&task_id, takeover_event).await;
                tracing::info!("Pushed takeover_completed event for {}", agent_id);
            },
            "status" => {
                // 推送 status_completed 事件
                let status_event = serde_json::json!({
                    "type": "external_agent_status_completed",
                    "task_id": task_id,
                    "agent_id": agent_id,
                    "run_id": run_id,
                    "status": r.status,
                    "message": r.message,
                    "session_status": r.session_status,
                    "can_takeover": r.can_takeover,
                });
                registry.publish_raw_to_task(&task_id, status_event).await;
                tracing::info!("Pushed status_completed event for {}", agent_id);
            },
            "update_context" => {
                // 推送 update_context_completed 事件
                let update_event = serde_json::json!({
                    "type": "external_agent_update_context_completed",
                    "task_id": task_id,
                    "agent_id": agent_id,
                    "run_id": run_id,
                    "status": r.status,
                    "message": r.message,
                });
                registry.publish_raw_to_task(&task_id, update_event).await;
                tracing::info!("Pushed update_context_completed event for {}", agent_id);
            },
            _ => {
                // send/init 不需要额外事件（已有完整 trace 事件链）
            }
        }
    }

    // ========== Return Run 创建（与内置智能体一致）==========
    // 只有当有 parent_agent_id 且是通过 call_agent 调用时才创建
    if let (Some(parent_agent), Some(parent_run)) = (&parent_agent_id, &parent_run_id) {
        // 使用统一的 create_return_run 函数
        // 构建 request 参数（用于 return_run 创建）
        let request = crate::ws::message::RunsStartParams {
            task_id: Some(task_id.clone()),
            agent_id: Some(agent_id.clone()),  // 子智能体
            depth: depth,
            root_run_id: root_run_id.clone(),
            parent_run_id: Some(parent_run.clone()),
            parent_agent_id: Some(parent_agent.clone()),
            run_mode: Some("delegate".to_string()),  // 标记为委托模式
            ..Default::default()
        };

        // queue_id 用于 LLM 关联 call_agent 的结果
        let queue_id = queued_request.request_id.clone();

        if let Err(e) = create_return_run(
            &task_id,
            parent_agent,  // 父智能体
            &agent_id,     // 子智能体
            &run_id,
            &queue_id,
            &request,
            &output,
            run_status.clone(),
        ).await {
            tracing::error!("Failed to create return run for external agent: {}", e);
        }
    }

    // 标记完成并唤醒 scheduler
    let external_queue = get_external_agent_queue();
    external_queue.mark_completed(&session_id).await;

    // 推送队列状态更新
    push_external_agent_queue_status(&task_id, &workspace_root, &registry).await;

    tracing::info!(
        "ExternalAgentWorker: run {} completed with status {:?}",
        run_id, run_status
    );

    // 唤醒 scheduler 检查下一个队列项
    notify.notify_one();
}

/// 推送外置智能体队列状态更新
pub async fn push_external_agent_queue_status(
    task_id: &str,
    workspace_root: &std::path::Path,
    registry: &crate::run_registry::RunRegistry,
) {
    use artifacttrace_executor::get_external_agent_queue;
    use artifacttrace_core::SessionYaml;

    let external_queue = get_external_agent_queue();
    let agents_dir = workspace_root
        .join("tasks")
        .join(task_id)
        .join(".at")
        .join("external_agents");

    let mut agents = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&agents_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().map(|e| e == "yaml").unwrap_or(false) {
                if let Ok(session) = SessionYaml::from_file(&path) {
                    let session_id = session.custom_env_vars.as_ref()
                        .and_then(|v| v.get("SESSION_ID").cloned());
                    let session_id_ref = session_id.as_deref().unwrap_or("");
                    let is_running = external_queue.is_running(session_id_ref).await;
                    let queue_length = external_queue.get_queue_length(session_id_ref).await;
                    let queue_items = external_queue.list_queued_for_session(session_id_ref).await;

                    agents.push(serde_json::json!({
                        "agent_id": session.agent_id,
                        "template_id": session.template_id,
                        "agent_type": format!("{}", session.agent_type),
                        "status": format!("{}", session.status),
                        "last_run_id": session.last_run_id,
                        "last_run_summary": session.last_run_summary,
                        "session_id": session_id,
                        "is_running": is_running,
                        "queue_length": queue_length,
                        "queue_items": queue_items,
                    }));
                }
            }
        }
    }

    let event = serde_json::json!({
        "type": "external_agent_queue_updated",
        "task_id": task_id,
        "agents": agents,
        "count": agents.len(),
    });
    registry.publish_raw_to_task(task_id, event).await;
}

/// 发送失败事件（简化版本）
fn send_fail_event(task_id: &str, agent_id: &str, run_id: &str, error: &str) {
    let registry = get_run_registry();
    let fail_event = TraceEvent::run_failed(run_id, agent_id, error)
        .with_task_id(task_id);
    let handle = tokio::runtime::Handle::current();
    handle.block_on(async {
        registry.publish_to_task(task_id, &fail_event).await;
    });
}