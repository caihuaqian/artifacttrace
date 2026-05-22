//! ApiExternalAgentEventHandler Implementation
//!
//! Implementation of ExternalAgentEventHandler for pushing events to frontend.
//! Also contains shared helper functions for external agent queue status.

use std::future::Future;
use std::pin::Pin;
use artifacttrace_executor::{ExternalAgentEventHandler, get_external_agent_queue};
use artifacttrace_core::{SessionYaml, TraceEvent};
use crate::run_registry::get_run_registry;
use crate::config::get_workspace_root;

/// Helper: Push updated external agents list to frontend
pub async fn push_external_agents_list(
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

/// 统一的队列状态推送函数
/// 推送 task 下所有 agent（内置+外置）的队列状态
pub async fn push_all_agents_queue_status(
    task_id: &str,
    workspace_root: &std::path::Path,
    run_registry: &crate::run_registry::RunRegistry,
) {
    // 1. 外置智能体队列状态
    let external_queue = get_external_agent_queue();
    let agents_dir = workspace_root
        .join("tasks")
        .join(task_id)
        .join(".at")
        .join("external_agents");

    let mut agents = Vec::new();

    // 外置智能体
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
                        "agent_type": "external",
                        "template_id": session.template_id,
                        "status": format!("{}", session.status),
                        "is_running": is_running,
                        "queue_length": queue_length,
                        "queue_items": queue_items,
                    }));
                }
            }
        }
    }

    // 2. 内置智能体队列状态
    let internal_queues = run_registry.get_all_queues_for_task(task_id).await;
    for (agent_id, queue_items) in internal_queues {
        let is_running = run_registry.is_running(task_id, &agent_id).await;
        agents.push(serde_json::json!({
            "agent_id": agent_id,
            "agent_type": "internal",
            "is_running": is_running,
            "queue_length": queue_items.len(),
            "queue_items": queue_items,
        }));
    }

    let event = serde_json::json!({
        "type": "agent_queue_updated",
        "task_id": task_id,
        "agents": agents,
        "count": agents.len(),
    });
    run_registry.publish_raw_to_task(task_id, event).await;
}

/// Helper function to build external agents list
pub async fn build_external_agents_list(task_id: &str, workspace_root: &std::path::PathBuf) -> Vec<serde_json::Value> {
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
                if let Some(_agent_id) = path.file_stem().and_then(|s| s.to_str()) {
                    if let Ok(session) = SessionYaml::from_file(&path) {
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