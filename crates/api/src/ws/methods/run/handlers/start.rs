//! runs.start handler.

use std::sync::Arc;
use artifacttrace_core::{TraceEvent, SessionYaml};
use artifacttrace_executor::{
    ExternalAgentRegistry, external_agent_loop, OutputCallback, TraceEventCallback,
    get_external_agent_queue, ExecuteResult,
};
use artifacttrace_trace::{FileTracer, Tracer};
use crate::config::get_workspace_root;
use crate::run_registry::get_run_registry;
use crate::history::get_history_manager;
use crate::ws::message::*;
use crate::ws::methods::run::utils::generate_run_id;

use super::super::utils;
use super::utils::validate_request;

/// Helper: Push updated external agents list to frontend
async fn push_external_agents_list(
    task_id: &str,
    workspace_root: &std::path::Path,
    run_registry: &crate::run_registry::RunRegistry,
) {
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
    run_registry.publish_raw_to_task(task_id, event).await;
}

/// runs.start - 启动 Run（入队或直接执行外部 agent）
pub async fn handle_runs_start(
    msg: &ClientMessage,
    _event_tx: Option<&tokio::sync::mpsc::Sender<crate::run_registry::TaskMessage>>,
) -> ServerMessage {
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

            // 检查是否为外部 agent
            if !utils::is_agent_mode(&task_id) {
                // 尝试加载 External Agent Registry
                if let Ok(registry) = ExternalAgentRegistry::load(&task_id, &workspace_root) {
                    if let Some(Some(session)) = registry.get(&agent_id).ok() {
                        // 外部 agent
                        tracing::info!("Detected external agent: {}", agent_id);

                        // 从 session.custom_env_vars 获取 SESSION_ID（排队 key）
                        let session_id = session.custom_env_vars.as_ref()
                            .and_then(|v| v.get("SESSION_ID").cloned())
                            .unwrap_or_else(|| {
                                // 如果没有 SESSION_ID，使用 agent_id 作为 fallback
                                tracing::warn!("External agent {} has no SESSION_ID, using agent_id as queue key", agent_id);
                                agent_id.clone()
                            });

                        tracing::info!("External agent session_id for queue: {}", session_id);

                        // 生成 run_id
                        let run_id = generate_run_id();

                        // 提取用户消息用于 params
                        let prompt = request.inputs
                            .as_ref()
                            .and_then(|i| i.get("prompt"))
                            .and_then(|p| p.as_str())
                            .map(|s| s.to_string());

                        // 构造 params（用于队列触发时重新执行）
                        let queue_params = serde_json::json!({
                            "prompt": prompt,
                            "context": request.context,
                            "injection_plan": request.injection_plan,
                            "inputs": request.inputs,
                        });

                        // 使用 ExternalAgentQueue 检查并排队（基于 SESSION_ID）
                        let external_queue = get_external_agent_queue();
                        let queue_result = external_queue.try_start_or_enqueue(
                            &session_id,
                            &run_id,
                            &agent_id,
                            &task_id,
                            "send",
                            queue_params,
                        ).await;

                        match queue_result {
                            ExecuteResult::Queued { queue_id, cancel_flag } => {
                                tracing::info!("External agent {} (session {}) busy, queued request {}",
                                    agent_id, session_id, queue_id);

                                // 发送 run_queued 事件（通过 RawEvent）
                                let run_registry = get_run_registry();
                                let prompt_summary = utils::extract_prompt_summary(&request.inputs);
                                let queued_event = TraceEvent::run_queued(&queue_id, &task_id, &agent_id, &prompt_summary);
                                run_registry.publish_to_task(&task_id, &queued_event).await;

                                // 推送更新后的 external agents 列表（包含队列信息）
                                push_external_agents_list(&task_id, &workspace_root, &run_registry).await;

                                return ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                                    "queue_id": queue_id,
                                    "status": "queued",
                                    "session_id": session_id,
                                    "message": "External agent is busy, request enqueued"
                                }));
                            }
                            ExecuteResult::Started { run_id: started_run_id, cancel_flag } => {
                                // 立即执行
                                tracing::info!("External agent {} (session {}) idle, started run {}",
                                    agent_id, session_id, started_run_id);

                                let run_registry = get_run_registry();

                                // 提取用户消息
                                let prompt = request.inputs
                                    .as_ref()
                                    .and_then(|i| i.get("prompt"))
                                    .and_then(|p| p.as_str())
                                    .map(|s| s.to_string());

                                // Run 目录
                                let run_dir = workspace_root
                                    .join("tasks")
                                    .join(&task_id)
                                    .join(".at")
                                    .join("run")
                                    .join(&started_run_id);

                                // 保存 injection_plan.json（如果用户提供了）
                                if let Some(plan) = &request.injection_plan {
                                    let input_dir = run_dir.join("input");
                                    if let Err(e) = std::fs::create_dir_all(&input_dir) {
                                        tracing::warn!("Failed to create input dir: {:?}", e);
                                    }
                                    let plan_path = input_dir.join("injection_plan.json");
                                    if let Ok(plan_json) = serde_json::to_string_pretty(plan) {
                                        if let Err(e) = std::fs::write(&plan_path, plan_json) {
                                            tracing::warn!("Failed to write injection_plan.json: {:?}", e);
                                        } else {
                                            tracing::info!("Saved injection_plan.json to {}", plan_path.display());
                                        }
                                    }
                                }

                                // 创建 trace.jsonl 路径和 tracer
                                let trace_path = run_dir.join("trace.jsonl");
                                let tracer = Arc::new(FileTracer::new(trace_path));

                                // 发送 run_started 事件
                                let start_event = TraceEvent::run_started(&started_run_id, &agent_id)
                                    .with_task_id(&task_id);

                                // 追加 run_started 到 trace.jsonl
                                if let Err(e) = Tracer::append(&*tracer, &start_event).await {
                                    tracing::warn!("Failed to write run_started to trace.jsonl: {:?}", e);
                                }

                                // 推送 WebSocket
                                run_registry.publish_to_task(&task_id, &start_event).await;

                                // 创建 output callback 用于实时推送 external_call_output_chunk
                                let tokio_handle = tokio::runtime::Handle::current();
                                let handle_for_output = tokio_handle.clone();
                                let handle_for_event = tokio_handle.clone();
                                let run_registry_for_callback = run_registry.clone();
                                let output_callback: OutputCallback = Arc::new(
                                    move |run_id: &str, agent_id: &str, task_id: &str, call_id: &str, content: &str, content_type: &str| {
                                        let chunk_event = TraceEvent::external_call_output_chunk(
                                            run_id, agent_id, task_id, call_id, content, content_type,
                                        );
                                        let reg = run_registry_for_callback.clone();
                                        let event = chunk_event;
                                        let tid = task_id.to_string();
                                        let handle = handle_for_output.clone();
                                        std::thread::spawn(move || {
                                            handle.block_on(async {
                                                reg.publish_to_task(&tid, &event).await;
                                            });
                                        });
                                    }
                                );

                                // 获取历史数据（Layer 2: History Summary, Layer 3: Recent Conversation）
                                let history_manager = get_history_manager();
                                let history_summary = history_manager.get_summary(&task_id).await;
                                let recent_conversation = history_manager.load_recent_messages_text(&task_id, &agent_id, 10).await;

                                // 获取选中内容（Layer 6: Working Set 的选中代码）
                                let selected_content = request.context
                                    .as_ref()
                                    .and_then(|c| c.selection.as_ref())
                                    .map(|s| s.text.clone());

                                // 克隆变量用于 async task
                                let task_id_clone = task_id.clone();
                                let agent_id_clone = agent_id.clone();
                                let session_id_clone = session_id.clone();
                                let workspace_root_clone = workspace_root.clone();
                                let prompt_clone = prompt.clone();
                                let run_id_clone = started_run_id.clone();
                                let run_registry_clone = run_registry.clone();
                                let tracer_clone = tracer.clone();
                                let history_summary_clone = history_summary.clone();
                                let recent_conversation_clone = recent_conversation.clone();
                                let selected_content_clone = selected_content.clone();
                                let cancel_flag_clone = cancel_flag.clone();
                                let external_queue_clone = external_queue.clone();

                                // Clone for event callback
                                let task_id_for_callback = task_id.clone();
                                let run_registry_for_event_callback = run_registry.clone();

                                // Create event callback for Trace Watcher
                                let event_callback: TraceEventCallback = Arc::new(
                                    move |event: &TraceEvent| {
                                        let reg = run_registry_for_event_callback.clone();
                                        let event = event.clone();
                                        let tid = task_id_for_callback.clone();
                                        let handle = handle_for_event.clone();
                                        std::thread::spawn(move || {
                                            handle.block_on(async {
                                                reg.publish_to_task(&tid, &event).await;
                                            });
                                        });
                                    }
                                );

                                tokio::spawn(async move {
                                    let result = external_agent_loop(
                                        run_id_clone.clone(),
                                        task_id_clone.clone(),
                                        agent_id_clone.clone(),
                                        workspace_root_clone.clone(),
                                        prompt_clone.clone(),
                                        history_summary_clone,
                                        recent_conversation_clone,
                                        selected_content_clone,
                                        Some(output_callback),
                                        Some(event_callback),
                                        Some(cancel_flag_clone),
                                    ).await;

                                    // 读取 runner.sh 写入的事件并推送
                                    let trace_path_for_read = tracer_clone.path().clone();
                                    if let Ok(trace_content) = tokio::fs::read_to_string(&trace_path_for_read).await {
                                        for line in trace_content.lines() {
                                            if let Ok(event) = serde_json::from_str::<TraceEvent>(line) {
                                                match event.event_type {
                                                    artifacttrace_core::TraceEventType::ModelCallStarted
                                                    | artifacttrace_core::TraceEventType::ModelCallCompleted
                                                    | artifacttrace_core::TraceEventType::ModelCallFailed => {
                                                        tracing::debug!("Pushing runner.sh event type {:?}", event.event_type);
                                                        run_registry_clone.publish_to_task(&task_id_clone, &event).await;
                                                    }
                                                    _ => {}
                                                }
                                            }
                                        }
                                    }

                                    // 发送 run_completed/run_failed 事件
                                    let end_event = match result {
                                        Ok(r) => {
                                            tracing::info!("External agent completed: status={}, summary={}", r.status, r.summary);
                                            if r.status == "success" {
                                                TraceEvent::run_completed(&run_id_clone, &agent_id_clone)
                                                    .with_task_id(&task_id_clone)
                                            } else {
                                                TraceEvent::run_failed(&run_id_clone, &agent_id_clone, &r.summary)
                                                    .with_task_id(&task_id_clone)
                                            }
                                        },
                                        Err(e) => {
                                            tracing::error!("External agent failed: {}", e);
                                            TraceEvent::run_failed(&run_id_clone, &agent_id_clone, e.to_string())
                                                .with_task_id(&task_id_clone)
                                        }
                                    };

                                    // 追加到 trace.jsonl
                                    if let Err(e) = tracer_clone.append(&end_event).await {
                                        tracing::warn!("Failed to write run_completed to trace.jsonl: {:?}", e);
                                    }

                                    // 推送到 WebSocket
                                    run_registry_clone.publish_to_task(&task_id_clone, &end_event).await;

                                    // 标记 ExternalAgentQueue 完成，并处理下一个排队请求
                                    if let Some(next_request) = external_queue_clone.mark_completed(&session_id_clone).await {
                                        tracing::info!("External agent session {} has queued request {}, triggering next",
                                            session_id_clone, next_request.request_id);

                                        // 使用 ExternalAgentQueueNextHandler 触发下一个请求
                                        if let Some(handler) = artifacttrace_executor::get_external_agent_queue_next_handler() {
                                            let result = handler.handle_queued_request(
                                                &next_request.task_id,
                                                &next_request.agent_id,
                                                &next_request.command,
                                                next_request.params.clone(),
                                            ).await;

                                            match result {
                                                Ok(id) => {
                                                    tracing::info!("ExternalAgentQueueNextHandler: started/queued request {}",
                                                        id);
                                                }
                                                Err(e) => {
                                                    tracing::error!("ExternalAgentQueueNextHandler: failed to trigger request: {}",
                                                        e);
                                                }
                                            }
                                        } else {
                                            tracing::warn!("ExternalAgentQueueNextHandler not initialized, cannot trigger queued request");
                                        }
                                    }
                                });

                                // 返回成功响应（格式与内置智能体一致）
                                return ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                                    "run_id": started_run_id,
                                    "status": "started",
                                    "agent_id": agent_id,
                                    "task_id": task_id,
                                    "session_id": session_id,
                                    "message": "External agent execution started"
                                }));
                            }
                        }
                    }
                }
            }

            // 内置 agent：入队
            let registry = get_run_registry();
            let queue_id = registry.enqueue_only(&task_id, &agent_id, request.clone()).await;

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