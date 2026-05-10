//! CallAgent handler implementation
//!
//! Implements the CallAgentHandler trait for the API layer,
//! handling the actual enqueueing of delegated runs.
//!
//! Also implements ExternalAgentEventHandler for pushing events to frontend.
//!
//! Also implements ExternalAgentQueueNextHandler for triggering queued requests.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use artifacttrace_executor::{
    CallAgentHandler, ExternalAgentEventHandler, ExternalAgentQueueNextHandler,
    get_external_agent_queue, ExternalAgentRegistry, external_agent_loop,
    OutputCallback, TraceEventCallback, ExecuteResult,
};
use artifacttrace_core::{RunStartContext, InjectionPlan, TraceEvent, SessionYaml};
use artifacttrace_trace::{FileTracer, Tracer};
use crate::run_registry::get_run_registry;
use crate::ws::message::RunsStartParams;
use crate::config::get_workspace_root;
use crate::history::get_history_manager;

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

/// Implementation of CallAgentHandler for the API layer
pub struct ApiCallAgentHandler;

impl CallAgentHandler for ApiCallAgentHandler {
    fn handle_callagent(
        &self,
        task_id: &str,
        target_agent_id: &str,
        prompt: &str,
        context: Option<serde_json::Value>,
        current_depth: u32,
        run_id: &str,
        root_run_id: Option<&str>,
        agent_id: &str,
        // Inheritance parameters
        history_mode: Option<&str>,
        ui_context: Option<&RunStartContext>,
        mode: Option<&str>,
        injection_plan: Option<&InjectionPlan>,
    ) -> Pin<Box<dyn Future<Output = Result<String, String>> + Send + '_>> {
        // Clone all strings to owned values to avoid lifetime issues
        let task_id = task_id.to_string();
        let target_agent_id = target_agent_id.to_string();
        let prompt = prompt.to_string();
        let run_id = run_id.to_string();
        let root_run_id = root_run_id.map(|s| s.to_string());
        let agent_id = agent_id.to_string();
        let history_mode = history_mode.map(|s| s.to_string());
        let ui_context = ui_context.cloned();
        let mode = mode.map(|s| s.to_string());
        let injection_plan = injection_plan.cloned();
        let context_clone = context.clone();

        Box::pin(async move {
            let workspace_root = get_workspace_root();

            // Check if target_agent_id is an external agent
            if let Ok(registry) = ExternalAgentRegistry::load(&task_id, &workspace_root) {
                if let Some(Some(session)) = registry.get(&target_agent_id).ok() {
                    // External agent - use ExternalAgentQueue
                    tracing::info!("CallAgentHandler: detected external agent {}", target_agent_id);

                    // Get SESSION_ID from session.custom_env_vars
                    let session_id = session.custom_env_vars.as_ref()
                        .and_then(|v| v.get("SESSION_ID").cloned())
                        .unwrap_or_else(|| {
                            tracing::warn!("External agent {} has no SESSION_ID, using agent_id as queue key", target_agent_id);
                            target_agent_id.clone()
                        });

                    // Generate run_id for external agent
                    let external_run_id = crate::ws::methods::run::utils::generate_run_id();

                    // Build queue params
                    let queue_params = serde_json::json!({
                        "prompt": prompt.clone(),
                        "context": context_clone,
                        "injection_plan": injection_plan.clone(),
                        "run_id": external_run_id.clone(),
                        "session_id": session_id.clone(),
                    });

                    let external_queue = get_external_agent_queue();
                    let queue_result = external_queue.try_start_or_enqueue(
                        &session_id,
                        &external_run_id,
                        &target_agent_id,
                        &task_id,
                        "send",
                        queue_params,
                    ).await;

                    match queue_result {
                        ExecuteResult::Queued { queue_id, .. } => {
                            tracing::info!(
                                "CallAgentHandler: external agent {} (session {}) busy, queued request {}",
                                target_agent_id, session_id, queue_id
                            );

                            // Push run_queued event
                            let run_registry = get_run_registry();
                            let prompt_summary = if prompt.len() > 50 {
                                format!("{}...", &prompt[..50])
                            } else {
                                prompt.clone()
                            };
                            let queued_event = TraceEvent::run_queued(&queue_id, &task_id, &target_agent_id, &prompt_summary);
                            run_registry.publish_to_task(&task_id, &queued_event).await;

                            // Push updated external agents list
                            push_external_agents_list(&task_id, &workspace_root, &run_registry).await;

                            return Ok(queue_id);
                        }
                        ExecuteResult::Started { run_id: started_run_id, cancel_flag } => {
                            tracing::info!(
                                "CallAgentHandler: external agent {} (session {}) idle, started run {}",
                                target_agent_id, session_id, started_run_id
                            );

                            let run_registry = get_run_registry();

                            // Create run directory
                            let run_dir = workspace_root
                                .join("tasks")
                                .join(&task_id)
                                .join(".at")
                                .join("run")
                                .join(&started_run_id);

                            // Save injection_plan.json if provided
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

                            // Create tracer
                            let trace_path = run_dir.join("trace.jsonl");
                            let tracer = Arc::new(FileTracer::new(trace_path));

                            // Send run_started event
                            let start_event = TraceEvent::run_started(&started_run_id, &target_agent_id)
                                .with_task_id(&task_id);
                            if let Err(e) = Tracer::append(&*tracer, &start_event).await {
                                tracing::warn!("Failed to write run_started to trace.jsonl: {:?}", e);
                            }
                            run_registry.publish_to_task(&task_id, &start_event).await;

                            // Get history data
                            let history_manager = get_history_manager();
                            let history_summary = history_manager.get_summary(&task_id).await;
                            let recent_conversation = history_manager.load_recent_messages_text(&task_id, &target_agent_id, 10).await;

                            // Clone for async task
                            let task_id_clone = task_id.clone();
                            let agent_id_clone = target_agent_id.clone();
                            let session_id_clone = session_id.clone();
                            let workspace_root_clone = workspace_root.clone();
                            let prompt_clone = prompt.clone();
                            let run_id_clone = started_run_id.clone();
                            let run_registry_clone = run_registry.clone();
                            let tracer_clone = tracer.clone();
                            let history_summary_clone = history_summary.clone();
                            let recent_conversation_clone = recent_conversation.clone();
                            let cancel_flag_clone = cancel_flag.clone();
                            let external_queue_clone = external_queue.clone();

                            // Tokio handle for callbacks
                            let tokio_handle = tokio::runtime::Handle::current();
                            let handle_for_output = tokio_handle.clone();
                            let handle_for_event = tokio_handle.clone();

                            // Output callback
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

                            // Event callback
                            let task_id_for_callback = task_id.clone();
                            let run_registry_for_event_callback = run_registry.clone();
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
                                    Some(prompt_clone.clone()),
                                    history_summary_clone,
                                    recent_conversation_clone,
                                    None,  // selected_content
                                    Some(output_callback),
                                    Some(event_callback),
                                    Some(cancel_flag_clone),
                                ).await;

                                // Send run_completed/run_failed event
                                let end_event = match result {
                                    Ok(r) => {
                                        tracing::info!("External agent (call_agent) completed: status={}, summary={}", r.status, r.summary);
                                        if r.status == "success" {
                                            TraceEvent::run_completed(&run_id_clone, &agent_id_clone)
                                                .with_task_id(&task_id_clone)
                                        } else {
                                            TraceEvent::run_failed(&run_id_clone, &agent_id_clone, &r.summary)
                                                .with_task_id(&task_id_clone)
                                        }
                                    },
                                    Err(e) => {
                                        tracing::error!("External agent (call_agent) failed: {}", e);
                                        TraceEvent::run_failed(&run_id_clone, &agent_id_clone, e.to_string())
                                            .with_task_id(&task_id_clone)
                                    }
                                };

                                if let Err(e) = tracer_clone.append(&end_event).await {
                                    tracing::warn!("Failed to write run_completed to trace.jsonl: {:?}", e);
                                }
                                run_registry_clone.publish_to_task(&task_id_clone, &end_event).await;

                                // Mark completed and trigger next queued request
                                if let Some(next_request) = external_queue_clone.mark_completed(&session_id_clone).await {
                                    tracing::info!("External agent session {} has queued request {}, triggering next",
                                        session_id_clone, next_request.request_id);

                                    if let Some(handler) = artifacttrace_executor::get_external_agent_queue_next_handler() {
                                        let _ = handler.handle_queued_request(
                                            &next_request.task_id,
                                            &next_request.agent_id,
                                            &next_request.command,
                                            next_request.params.clone(),
                                        ).await;
                                    }
                                }
                            });

                            return Ok(format!("external-{}", started_run_id));
                        }
                    }
                }
            }

            // Not an external agent - use regular RunRegistry queue
            tracing::info!("CallAgentHandler: target {} is not external agent, using RunRegistry", target_agent_id);

            // Build the runs.start request with inherited parameters
            let request = RunsStartParams {
                task_id: Some(task_id.clone()),
                agent_id: Some(target_agent_id.clone()),
                mode: mode.or(Some("task".to_string())),
                history_mode,  // Inherit from parent run
                inputs: Some(serde_json::json!({
                    "prompt": prompt,
                    "context": context
                })),
                context: ui_context,  // Inherit from parent run
                depth: current_depth + 1,
                parent_run_id: Some(run_id),
                root_run_id,
                parent_agent_id: Some(agent_id),
                run_mode: Some("delegate".to_string()),
                injection_plan,  // Inherit from parent run
                ..Default::default()
            };

            // Log before enqueue (clone for logging)
            let history_mode_log = request.history_mode.clone();

            // Enqueue the request
            let registry = get_run_registry();
            let queue_id = registry.enqueue_only(&task_id, &target_agent_id, request).await;

            tracing::info!(
                "CallAgentHandler: enqueued request for ({}, {}) with queue_id={}, depth={}, history_mode={:?}",
                task_id, target_agent_id, queue_id, current_depth + 1, history_mode_log
            );

            Ok(queue_id)
        })
    }
}

/// Implementation of ExternalAgentEventHandler for the API layer
pub struct ApiExternalAgentEventHandler;

impl ExternalAgentEventHandler for ApiExternalAgentEventHandler {
    /// Handle external agent created event - 推送完整 agents 列表
    fn handle_created(
        &self,
        task_id: &str,
        agent_id: &str,
        template_id: &str,
        status: &str,
    ) -> Pin<Box<dyn Future<Output = ()> + Send + '_>> {
        let task_id = task_id.to_string();
        let agent_id = agent_id.to_string();
        let template_id = template_id.to_string();
        let status = status.to_string();

        Box::pin(async move {
            let registry = get_run_registry();
            let workspace_root = get_workspace_root();

            // 获取最新的 agents 列表
            let agents = build_external_agents_list(&task_id, &workspace_root).await;

            // 推送 external_agent_created 事件到前端（包含完整列表）
            let event = serde_json::json!({
                "type": "external_agent_created",
                "task_id": task_id,
                "agent_id": agent_id,
                "template_id": template_id,
                "status": status,
                "agents": agents,
                "count": agents.len(),
            });
            registry.publish_raw_to_task(&task_id, event).await;
            tracing::info!("ExternalAgentEventHandler: pushed created event for {} with {} agents", agent_id, agents.len());
        })
    }

    /// Handle external agent initialized event - 推送完整 agents 列表
    fn handle_initialized(
        &self,
        task_id: &str,
        agent_id: &str,
        init_run_id: &str,
        success: bool,
    ) -> Pin<Box<dyn Future<Output = ()> + Send + '_>> {
        let task_id = task_id.to_string();
        let agent_id = agent_id.to_string();
        let init_run_id = init_run_id.to_string();

        Box::pin(async move {
            let registry = get_run_registry();
            let workspace_root = get_workspace_root();

            // 获取最新的 agents 列表
            let agents = build_external_agents_list(&task_id, &workspace_root).await;

            // 推送 external_agent_initialized 事件到前端（包含完整列表）
            let event = serde_json::json!({
                "type": "external_agent_initialized",
                "task_id": task_id,
                "agent_id": agent_id,
                "init_run_id": init_run_id,
                "success": success,
                "agents": agents,
                "count": agents.len(),
            });
            registry.publish_raw_to_task(&task_id, event).await;
            tracing::info!("ExternalAgentEventHandler: pushed initialized event for {} (success={}) with {} agents", agent_id, success, agents.len());
        })
    }
}

/// Helper function to build external agents list
async fn build_external_agents_list(task_id: &str, workspace_root: &std::path::PathBuf) -> Vec<serde_json::Value> {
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
                if let Some(agent_id) = path.file_stem().and_then(|s| s.to_str()) {
                    if let Ok(session) = SessionYaml::from_file(&path) {
                        // 查询队列状态
                        let session_id = session.custom_env_vars.as_ref()
                            .and_then(|v| v.get("SESSION_ID").cloned());
                        let external_queue = get_external_agent_queue();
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
    }
    agents
}

/// Initialize the CallAgent handler
pub fn init_call_agent_handler() {
    let handler = Arc::new(ApiCallAgentHandler);
    artifacttrace_executor::set_call_agent_handler(handler);
    tracing::info!("CallAgent handler initialized");
}

/// Initialize the ExternalAgent event handler
pub fn init_external_agent_event_handler() {
    let handler = Arc::new(ApiExternalAgentEventHandler);
    artifacttrace_executor::set_external_agent_event_handler(handler);
    tracing::info!("ExternalAgent event handler initialized");
}

/// Implementation of ExternalAgentQueueNextHandler for the API layer
pub struct ApiExternalAgentQueueNextHandler;

impl ExternalAgentQueueNextHandler for ApiExternalAgentQueueNextHandler {
    /// Handle a queued request that should be executed
    fn handle_queued_request(
        &self,
        task_id: &str,
        agent_id: &str,
        command: &str,
        params: serde_json::Value,
    ) -> Pin<Box<dyn Future<Output = Result<String, String>> + Send + '_>> {
        let task_id = task_id.to_string();
        let agent_id = agent_id.to_string();
        let command = command.to_string();
        let params = params.clone();

        Box::pin(async move {
            match command.as_str() {
                "send" => {
                    // 从 params 提取参数，构建 runs.start request
                    let prompt = params.get("prompt")
                        .and_then(|p| p.as_str())
                        .map(|s| s.to_string())
                        .unwrap_or_default();
                    let context = params.get("context")
                        .and_then(|c| serde_json::from_value::<RunStartContext>(c.clone()).ok());
                    let injection_plan = params.get("injection_plan")
                        .and_then(|p| serde_json::from_value::<InjectionPlan>(p.clone()).ok());

                    let request = RunsStartParams {
                        task_id: Some(task_id.clone()),
                        agent_id: Some(agent_id.clone()),
                        mode: Some("task".to_string()),
                        inputs: Some(serde_json::json!({ "prompt": prompt })),
                        context,
                        injection_plan,
                        ..Default::default()
                    };

                    // Enqueue the request
                    let registry = get_run_registry();
                    let queue_id = registry.enqueue_only(&task_id, &agent_id, request).await;

                    tracing::info!(
                        "ExternalAgentQueueNextHandler: enqueued send request for ({}, {}) with queue_id={}",
                        task_id, agent_id, queue_id
                    );

                    // Wakeup scheduler to trigger execution
                    registry.wakeup_scheduler();

                    Ok(queue_id)
                }
                "status" | "update_context" | "takeover" => {
                    // 其他命令暂时返回错误，后续完善
                    tracing::warn!(
                        "ExternalAgentQueueNextHandler: unsupported command {} for ({}, {})",
                        command, task_id, agent_id
                    );
                    Err(format!("Unsupported queued command: {}", command))
                }
                _ => {
                    Err(format!("Unknown queued command: {}", command))
                }
            }
        })
    }
}

/// Initialize the ExternalAgent queue next handler
pub fn init_external_agent_queue_next_handler() {
    let handler = Arc::new(ApiExternalAgentQueueNextHandler);
    artifacttrace_executor::set_external_agent_queue_next_handler(handler);
    tracing::info!("ExternalAgent queue next handler initialized");
}