//! External Agents WebSocket methods
//!
//! 接口：
//! - external_agents.list_templates: 列出可用的外部 agent 模板（workspace 级别）
//! - external_agents.list: 列出某个 task 已初始化的外部 agent（用于 AgentStatusBar）
//! - external_agents.status: 查询某个外部 agent 的当前状态
//! - external_agents.update_context: 更新某个外部 agent 的上下文
//! - external_agents.takeover: 接管某个外部 agent 的会话
//!
//! 队列管理：
//! - 所有操作使用 ExternalAgentQueue，基于 SESSION_ID 排队
//! - init 不入队（优先执行）

use std::path::PathBuf;
use std::sync::Arc;
use serde::{Deserialize, Serialize};
use crate::config::get_workspace_root;
use crate::ws::message::*;
use artifacttrace_executor::{
    ExternalAgentRegistry,
    execute_status, execute_update_context, execute_takeover,
    RunnerResult,
    get_external_agent_queue, ExecuteResult,
};
use artifacttrace_core::{SessionYaml, TraceEvent};
use crate::run_registry::get_run_registry;

/// Request params for list
#[derive(Debug, Deserialize)]
struct ExternalAgentsListParams {
    task_id: String,
}

/// Request params for init
#[derive(Debug, Deserialize)]
struct ExternalAgentsInitParams {
    task_id: String,
    template_id: String,
    agent_id: String,
}

/// External agent template info
#[derive(Debug, Clone, Serialize)]
pub struct ExternalAgentTemplate {
    pub template_id: String,
    pub name: Option<String>,
    pub agent_type: String,
    pub runner_path: String,
    pub default_timeout_secs: Option<u32>,
    pub capabilities: Option<Vec<String>>,
}

/// Initialized external agent info（用于 AgentStatusBar）
#[derive(Debug, Clone, Serialize)]
pub struct InitializedExternalAgent {
    pub agent_id: String,
    pub template_id: String,
    pub agent_type: String,
    pub status: String,
    pub created_at: Option<String>,
    pub last_run_id: Option<String>,
    pub last_run_summary: Option<String>,
    pub init_result: Option<serde_json::Value>,
    /// SESSION_ID（排队 key）
    pub session_id: Option<String>,
    /// 是否正在运行（从 ExternalAgentQueue 获取）
    pub is_running: bool,
    /// 队列长度（从 ExternalAgentQueue 获取）
    pub queue_length: usize,
    /// 排队中的请求列表
    pub queue_items: Vec<artifacttrace_executor::QueuedRequestInfo>,
}

/// 从 session.yaml 获取 SESSION_ID（排队 key）
fn get_session_id(session: &SessionYaml, agent_id: &str) -> String {
    session.custom_env_vars.as_ref()
        .and_then(|v| v.get("SESSION_ID").cloned())
        .unwrap_or_else(|| {
            tracing::warn!("External agent {} has no SESSION_ID, using agent_id as queue key", agent_id);
            agent_id.to_string()
        })
}

/// Handle external_agents WebSocket requests
pub async fn handle_external_agents(
    msg: &ClientMessage,
) -> ServerMessage {
    match msg.msg_type.as_str() {
        "external_agents.list_templates" => handle_list_templates(msg).await,
        "external_agents.list" => handle_list(msg).await,
        "external_agents.init" => handle_init(msg).await,
        "external_agents.status" => handle_status(msg).await,
        "external_agents.update_context" => handle_update_context(msg).await,
        "external_agents.takeover" => handle_takeover(msg).await,
        "external_agents.delete" => handle_delete(msg).await,
        _ => ServerMessage::error(
            &msg.msg_type,
            msg.id.clone(),
            ErrorCode::MethodNotFound,
            &format!("Unknown method: {}", msg.msg_type),
        ),
    }
}

/// external_agents.list_templates - 列出可用的外部 agent 模板（从 workspace/external_agents/registry.yaml）
async fn handle_list_templates(msg: &ClientMessage) -> ServerMessage {
    let workspace_root = get_workspace_root();
    let registry_path = workspace_root.join("external_agents").join("registry.yaml");

    if !registry_path.exists() {
        tracing::info!("external_agents.list_templates: registry.yaml not found at {}", registry_path.display());
        return ServerMessage::success(
            &msg.msg_type,
            msg.id.clone(),
            serde_json::json!({ "templates": [], "count": 0 }),
        );
    }

    // 读取 registry.yaml
    let registry = match artifacttrace_core::RegistryYaml::from_file(&registry_path) {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("external_agents.list_templates: failed to read registry.yaml: {}", e);
            return ServerMessage::error(
                &msg.msg_type,
                msg.id.clone(),
                ErrorCode::InternalError,
                &format!("Failed to read registry.yaml: {}", e),
            );
        }
    };

    let templates: Vec<ExternalAgentTemplate> = registry.templates
        .into_iter()
        .map(|t| ExternalAgentTemplate {
            template_id: t.template_id,
            name: Some(t.name),
            agent_type: t.agent_type.to_string(),
            runner_path: t.runner_path,
            default_timeout_secs: Some(t.default_timeout_secs),
            capabilities: Some(t.capabilities),
        })
        .collect();

    tracing::info!("external_agents.list_templates: returning {} templates", templates.len());

    ServerMessage::success(
        &msg.msg_type,
        msg.id.clone(),
        serde_json::json!({ "templates": templates, "count": templates.len() }),
    )
}

/// external_agents.list - 列出某个 task 已初始化的外部 agent
async fn handle_list(msg: &ClientMessage) -> ServerMessage {
    let params: Result<ExternalAgentsListParams, _> = msg.parse_payload();

    match params {
        Ok(request) => {
            tracing::info!("external_agents.list: task_id={}", request.task_id);

            let workspace_root = get_workspace_root();

            // 加载 Registry（目录不存在时返回空列表）
            let registry = ExternalAgentRegistry::load(&request.task_id, &workspace_root);

            match registry {
                Ok(reg) => {
                    // 列出所有实例（读取目录下所有 .yaml 文件）
                    let base_dir = workspace_root
                        .join("tasks")
                        .join(&request.task_id)
                        .join(".at")
                        .join("external_agents");

                    let mut agents: Vec<InitializedExternalAgent> = Vec::new();

                    // 获取 ExternalAgentQueue 用于查询队列状态
                    let external_queue = get_external_agent_queue();

                    if base_dir.exists() {
                        if let Ok(entries) = std::fs::read_dir(&base_dir) {
                            for entry in entries.flatten() {
                                let path = entry.path();

                                // 只读取 .yaml 文件
                                if path.extension().map(|e| e == "yaml").unwrap_or(false) {
                                    if let Ok(session) = SessionYaml::from_file(&path) {
                                        // 获取 SESSION_ID（排队 key）
                                        let session_id = session.custom_env_vars.as_ref()
                                            .and_then(|v| v.get("SESSION_ID").cloned());

                                        // 查询队列状态
                                        let is_running = if let Some(sid) = &session_id {
                                            external_queue.is_running(sid).await
                                        } else {
                                            false
                                        };

                                        let queue_length = if let Some(sid) = &session_id {
                                            external_queue.get_queue_length(sid).await
                                        } else {
                                            0
                                        };

                                        let queue_items = if let Some(sid) = &session_id {
                                            external_queue.list_queued_for_session(sid).await
                                        } else {
                                            Vec::new()
                                        };

                                        agents.push(InitializedExternalAgent {
                                            agent_id: session.agent_id.clone(),
                                            template_id: session.template_id.clone(),
                                            agent_type: session.agent_type.to_string(),
                                            status: session.status.to_string(),
                                            created_at: session.created_at.map(|t| t.to_rfc3339()),
                                            last_run_id: session.last_run_id.clone(),
                                            last_run_summary: session.last_run_summary.clone(),
                                            init_result: session.init_result.clone(),
                                            session_id,
                                            is_running,
                                            queue_length,
                                            queue_items,
                                        });
                                    }
                                }
                            }
                        }
                    }

                    tracing::info!("external_agents.list: returning {} agents", agents.len());

                    ServerMessage::success(
                        &msg.msg_type,
                        msg.id.clone(),
                        serde_json::json!({ "agents": agents, "count": agents.len() }),
                    )
                }
                Err(e) => {
                    tracing::error!("external_agents.list: failed to load registry: {}", e);
                    // Registry 不存在，返回空列表
                    ServerMessage::success(
                        &msg.msg_type,
                        msg.id.clone(),
                        serde_json::json!({ "agents": [], "count": 0 }),
                    )
                }
            }
        }
        Err(e) => {
            tracing::error!("external_agents.list: invalid params: {:?}", e);
            ServerMessage::error(
                &msg.msg_type,
                msg.id.clone(),
                ErrorCode::InvalidParams,
                "Invalid parameters. Required: task_id",
            )
        }
    }
}

/// external_agents.init - 初始化某个 task 的外部 agent session
/// 注意：实际 init 由 external_agent 工具执行（runner.sh init）
async fn handle_init(msg: &ClientMessage) -> ServerMessage {
    let params: Result<ExternalAgentsInitParams, _> = msg.parse_payload();

    match params {
        Ok(request) => {
            tracing::info!("external_agents.init: task_id={}, template_id={}, agent_id={}",
                request.task_id, request.template_id, request.agent_id);

            // TODO: 这个接口应该调用 external_agent 工具的 create action
            // 目前返回提示信息
            ServerMessage::error(
                &msg.msg_type,
                msg.id.clone(),
                ErrorCode::InternalError,
                "Use external_agent tool with action=create to initialize agent",
            )
        }
        Err(e) => {
            tracing::error!("external_agents.init: invalid params: {:?}", e);
            ServerMessage::error(
                &msg.msg_type,
                msg.id.clone(),
                ErrorCode::InvalidParams,
                "Invalid parameters. Required: task_id, template_id, agent_id",
            )
        }
    }
}

/// external_agents.status - 查询某个外部 agent 的当前状态
/// 调用 execute_status() 执行 runner.sh status
/// 使用 ExternalAgentQueue 基于 SESSION_ID 排队
async fn handle_status(msg: &ClientMessage) -> ServerMessage {
    let params: Result<ExternalAgentsStatusParams, _> = msg.parse_payload();

    match params {
        Ok(request) => {
            tracing::info!("external_agents.status: task_id={}, agent_id={}",
                request.task_id, request.agent_id);

            let workspace_root = get_workspace_root();

            // 加载 session.yaml
            let session_path = workspace_root
                .join("tasks")
                .join(&request.task_id)
                .join(".at")
                .join("external_agents")
                .join(format!("{}.yaml", request.agent_id));

            if !session_path.exists() {
                return ServerMessage::error(
                    &msg.msg_type,
                    msg.id.clone(),
                    ErrorCode::InternalError,
                    &format!("Agent session not found: {}", request.agent_id),
                );
            }

            let session = match SessionYaml::from_file(&session_path) {
                Ok(s) => s,
                Err(e) => {
                    return ServerMessage::error(
                        &msg.msg_type,
                        msg.id.clone(),
                        ErrorCode::InternalError,
                        &format!("Failed to load session: {}", e),
                    );
                }
            };

            // 获取 SESSION_ID 作为排队 key
            let session_id = get_session_id(&session, &request.agent_id);

            // 生成 status_id 格式: status_YYYYMMDD_HHMMSS_XXXX
            let random_hex = format!("{:04x}", rand::random::<u16>());
            let status_id = format!("status_{}_{}_{}",
                chrono::Utc::now().format("%Y%m%d"),
                chrono::Utc::now().format("%H%M%S"),
                random_hex
            );

            // 使用 ExternalAgentQueue 检查并排队
            let external_queue = get_external_agent_queue();
            let queue_params = serde_json::json!({});
            let queue_result = external_queue.try_start_or_enqueue(
                &session_id,
                &status_id,
                &request.agent_id,
                &request.task_id,
                "status",
                queue_params,
            ).await;

            match queue_result {
                ExecuteResult::Queued { queue_id, cancel_flag } => {
                    tracing::info!("External agent {} (session {}) busy, queued status request {}",
                        request.agent_id, session_id, queue_id);

                    return ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                        "queue_id": queue_id,
                        "status": "queued",
                        "session_id": session_id,
                        "message": "External agent is busy, status request enqueued"
                    }));
                }
                ExecuteResult::Started { run_id: started_run_id, cancel_flag } => {
                    // 立即执行 status
                    tracing::info!("External agent {} (session {}) idle, executing status {}",
                        request.agent_id, session_id, started_run_id);

                    let started_run_id_clone = started_run_id.clone();
                    let session_clone = session.clone();
                    let workspace_root_clone = workspace_root.clone();
                    let session_id_clone = session_id.clone();
                    let external_queue_clone = external_queue.clone();
                    let task_id_clone = request.task_id.clone();
                    let agent_id_clone = request.agent_id.clone();

                    tokio::spawn(async move {
                        let result = execute_status(
                            started_run_id_clone.clone(),
                            agent_id_clone.clone(),
                            task_id_clone.clone(),
                            workspace_root_clone.clone(),
                            session_clone,
                            None,
                            None,
                            Some(cancel_flag),
                        ).await;

                        match result {
                            Ok(r) => {
                                tracing::info!("external_agents.status: completed for {}, status={}",
                                    agent_id_clone, r.status);
                                // TODO: 推送结果到前端（通过 RawEvent）
                            }
                            Err(e) => {
                                tracing::error!("external_agents.status: failed for {}: {}", agent_id_clone, e);
                            }
                        }

                        // 标记完成，处理下一个请求
                        if let Some(next) = external_queue_clone.mark_completed(&session_id_clone).await {
                            tracing::info!("Session {} has queued request {}, triggering next",
                                session_id_clone, next.request_id);
                        }
                    });

                    return ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                        "status": "status_started",
                        "run_id": started_run_id,
                        "session_id": session_id,
                        "message": "Status query started"
                    }));
                }
            }
        }
        Err(e) => {
            tracing::error!("external_agents.status: invalid params: {:?}", e);
            ServerMessage::error(
                &msg.msg_type,
                msg.id.clone(),
                ErrorCode::InvalidParams,
                "Invalid parameters. Required: task_id, agent_id",
            )
        }
    }
}

/// external_agents.update_context - 更新某个外部 agent 的上下文
/// 调用 execute_update_context() 执行 runner.sh update-context
/// 使用 ExternalAgentQueue 基于 SESSION_ID 排队
async fn handle_update_context(msg: &ClientMessage) -> ServerMessage {
    let params: Result<ExternalAgentsUpdateContextParams, _> = msg.parse_payload();

    match params {
        Ok(request) => {
            tracing::info!("external_agents.update_context: task_id={}, agent_id={}",
                request.task_id, request.agent_id);

            let workspace_root = get_workspace_root();

            // 加载 session.yaml
            let session_path = workspace_root
                .join("tasks")
                .join(&request.task_id)
                .join(".at")
                .join("external_agents")
                .join(format!("{}.yaml", request.agent_id));

            if !session_path.exists() {
                return ServerMessage::error(
                    &msg.msg_type,
                    msg.id.clone(),
                    ErrorCode::InternalError,
                    &format!("Agent session not found: {}", request.agent_id),
                );
            }

            let session = match SessionYaml::from_file(&session_path) {
                Ok(s) => s,
                Err(e) => {
                    return ServerMessage::error(
                        &msg.msg_type,
                        msg.id.clone(),
                        ErrorCode::InternalError,
                        &format!("Failed to load session: {}", e),
                    );
                }
            };

            // 获取 SESSION_ID 作为排队 key
            let session_id = get_session_id(&session, &request.agent_id);

            // 先 clone params（用于队列触发时重新执行）
            let queue_params = serde_json::json!({
                "history_summary": request.history_summary.clone(),
                "recent_conversation": request.recent_conversation.clone(),
                "context_update": request.context_update.clone(),
            });

            // 拼接 context_update 内容
            let mut context_parts = Vec::new();

            if let Some(history) = request.history_summary {
                context_parts.push(format!("## History Summary\n\n{}", history));
            }

            if let Some(recent) = request.recent_conversation {
                context_parts.push(format!("## Recent Conversation\n\n{}", recent));
            }

            if let Some(update) = request.context_update {
                context_parts.push(format!("## Context Update\n\n{}", update));
            }

            let full_context = if context_parts.is_empty() {
                "".to_string()
            } else {
                context_parts.join("\n\n---\n\n")
            };

            // 生成 run_id 格式: run_YYYYMMDD_HHMMSS_XXXX
            let random_hex = format!("{:04x}", rand::random::<u16>());
            let run_id = format!("run_{}_{}_{}",
                chrono::Utc::now().format("%Y%m%d"),
                chrono::Utc::now().format("%H%M%S"),
                random_hex
            );

            // 使用 ExternalAgentQueue 检查并排队
            let external_queue = get_external_agent_queue();
            let queue_result = external_queue.try_start_or_enqueue(
                &session_id,
                &run_id,
                &request.agent_id,
                &request.task_id,
                "update_context",
                queue_params,
            ).await;

            match queue_result {
                ExecuteResult::Queued { queue_id, cancel_flag } => {
                    tracing::info!("External agent {} (session {}) busy, queued update_context request {}",
                        request.agent_id, session_id, queue_id);

                    // 发送 queued 事件
                    let run_registry = get_run_registry();
                    let queued_event = serde_json::json!({
                        "type": "external_agent_update_context_queued",
                        "task_id": request.task_id,
                        "agent_id": request.agent_id,
                        "queue_id": queue_id,
                        "session_id": session_id,
                    });
                    run_registry.publish_raw_to_task(&request.task_id, queued_event).await;

                    return ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                        "queue_id": queue_id,
                        "status": "queued",
                        "session_id": session_id,
                        "message": "External agent is busy, update_context request enqueued"
                    }));
                }
                ExecuteResult::Started { run_id: started_run_id, cancel_flag } => {
                    // 立即执行 update_context
                    tracing::info!("External agent {} (session {}) idle, executing update_context {}",
                        request.agent_id, session_id, started_run_id);

                    let started_run_id_clone = started_run_id.clone();
                    let session_clone = session.clone();
                    let workspace_root_clone = workspace_root.clone();
                    let session_id_clone = session_id.clone();
                    let external_queue_clone = external_queue.clone();
                    let task_id_clone = request.task_id.clone();
                    let agent_id_clone = request.agent_id.clone();
                    let full_context_clone = full_context.clone();

                    tokio::spawn(async move {
                        let result = execute_update_context(
                            started_run_id_clone.clone(),
                            agent_id_clone.clone(),
                            task_id_clone.clone(),
                            workspace_root_clone.clone(),
                            session_clone,
                            full_context_clone,
                            None,
                            None,
                            Some(cancel_flag),
                        ).await;

                        match result {
                            Ok(r) => {
                                tracing::info!("external_agents.update_context: completed for {}, status={}",
                                    agent_id_clone, r.status);

                                // 推送完成事件
                                let run_registry = get_run_registry();
                                let completed_event = serde_json::json!({
                                    "type": "external_agent_update_context_completed",
                                    "task_id": task_id_clone,
                                    "agent_id": agent_id_clone,
                                    "run_id": started_run_id_clone,
                                    "status": r.status,
                                    "message": r.message,
                                });
                                run_registry.publish_raw_to_task(&task_id_clone, completed_event).await;
                            }
                            Err(e) => {
                                tracing::error!("external_agents.update_context: failed for {}: {}", agent_id_clone, e);
                            }
                        }

                        // 标记完成，处理下一个请求
                        if let Some(next) = external_queue_clone.mark_completed(&session_id_clone).await {
                            tracing::info!("Session {} has queued request {}, triggering next",
                                session_id_clone, next.request_id);
                        }
                    });

                    return ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                        "status": "update_context_started",
                        "run_id": started_run_id,
                        "session_id": session_id,
                        "message": "Update context started"
                    }));
                }
            }
        }
        Err(e) => {
            tracing::error!("external_agents.update_context: invalid params: {:?}", e);
            ServerMessage::error(
                &msg.msg_type,
                msg.id.clone(),
                ErrorCode::InvalidParams,
                "Invalid parameters. Required: task_id, agent_id",
            )
        }
    }
}

/// external_agents.takeover - 接管某个外部 agent 的会话
/// 调用 execute_takeover() 执行 runner.sh takeover
/// 返回 takeover_url 或 takeover_command
/// 使用 ExternalAgentQueue 基于 SESSION_ID 排队
async fn handle_takeover(msg: &ClientMessage) -> ServerMessage {
    let params: Result<ExternalAgentsTakeoverParams, _> = msg.parse_payload();

    match params {
        Ok(request) => {
            tracing::info!("external_agents.takeover: task_id={}, agent_id={}",
                request.task_id, request.agent_id);

            let workspace_root = get_workspace_root();

            // 加载 session.yaml
            let session_path = workspace_root
                .join("tasks")
                .join(&request.task_id)
                .join(".at")
                .join("external_agents")
                .join(format!("{}.yaml", request.agent_id));

            if !session_path.exists() {
                return ServerMessage::error(
                    &msg.msg_type,
                    msg.id.clone(),
                    ErrorCode::InternalError,
                    &format!("Agent session not found: {}", request.agent_id),
                );
            }

            let session = match SessionYaml::from_file(&session_path) {
                Ok(s) => s,
                Err(e) => {
                    return ServerMessage::error(
                        &msg.msg_type,
                        msg.id.clone(),
                        ErrorCode::InternalError,
                        &format!("Failed to load session: {}", e),
                    );
                }
            };

            // 获取 SESSION_ID 作为排队 key
            let session_id = get_session_id(&session, &request.agent_id);

            // 生成 takeover_id 格式: takeover_YYYYMMDD_HHMMSS_XXXX
            let random_hex = format!("{:04x}", rand::random::<u16>());
            let takeover_id = format!("takeover_{}_{}_{}",
                chrono::Utc::now().format("%Y%m%d"),
                chrono::Utc::now().format("%H%M%S"),
                random_hex
            );

            // 使用 ExternalAgentQueue 检查并排队
            let external_queue = get_external_agent_queue();
            let queue_params = serde_json::json!({});
            let queue_result = external_queue.try_start_or_enqueue(
                &session_id,
                &takeover_id,
                &request.agent_id,
                &request.task_id,
                "takeover",
                queue_params,
            ).await;

            match queue_result {
                ExecuteResult::Queued { queue_id, cancel_flag } => {
                    tracing::info!("External agent {} (session {}) busy, queued takeover request {}",
                        request.agent_id, session_id, queue_id);

                    return ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                        "queue_id": queue_id,
                        "status": "queued",
                        "session_id": session_id,
                        "message": "External agent is busy, takeover request enqueued"
                    }));
                }
                ExecuteResult::Started { run_id: started_run_id, cancel_flag } => {
                    // 立即执行 takeover
                    tracing::info!("External agent {} (session {}) idle, executing takeover {}",
                        request.agent_id, session_id, started_run_id);

                    let started_run_id_clone = started_run_id.clone();
                    let session_clone = session.clone();
                    let workspace_root_clone = workspace_root.clone();
                    let session_id_clone = session_id.clone();
                    let external_queue_clone = external_queue.clone();
                    let task_id_clone = request.task_id.clone();
                    let agent_id_clone = request.agent_id.clone();

                    tokio::spawn(async move {
                        let result = execute_takeover(
                            started_run_id_clone.clone(),
                            agent_id_clone.clone(),
                            task_id_clone.clone(),
                            workspace_root_clone.clone(),
                            session_clone,
                            None,
                            None,
                            Some(cancel_flag),
                        ).await;

                        match result {
                            Ok(r) => {
                                tracing::info!("external_agents.takeover: completed for {}, takeover_type={}",
                                    agent_id_clone, r.takeover_type.as_ref().unwrap_or(&"none".to_string()));

                                // 推送完成事件
                                let run_registry = get_run_registry();
                                let completed_event = serde_json::json!({
                                    "type": "external_agent_takeover_completed",
                                    "task_id": task_id_clone,
                                    "agent_id": agent_id_clone,
                                    "run_id": started_run_id_clone,
                                    "status": r.status,
                                    "takeover_type": r.takeover_type,
                                    "takeover_url": r.takeover_url,
                                    "takeover_command": r.takeover_command,
                                });
                                run_registry.publish_raw_to_task(&task_id_clone, completed_event).await;
                            }
                            Err(e) => {
                                tracing::error!("external_agents.takeover: failed for {}: {}", agent_id_clone, e);
                            }
                        }

                        // 标记完成，处理下一个请求
                        if let Some(next) = external_queue_clone.mark_completed(&session_id_clone).await {
                            tracing::info!("Session {} has queued request {}, triggering next",
                                session_id_clone, next.request_id);
                        }
                    });

                    return ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                        "status": "takeover_started",
                        "run_id": started_run_id,
                        "session_id": session_id,
                        "message": "Takeover started"
                    }));
                }
            }
        }
        Err(e) => {
            tracing::error!("external_agents.takeover: invalid params: {:?}", e);
            ServerMessage::error(
                &msg.msg_type,
                msg.id.clone(),
                ErrorCode::InvalidParams,
                "Invalid parameters. Required: task_id, agent_id",
            )
        }
    }
}

/// external_agents.delete - 删除外部 agent 实例
///
/// 删除 session.yaml 文件和对应的 agent 目录
#[derive(Debug, serde::Deserialize)]
struct ExternalAgentsDeleteParams {
    task_id: String,
    agent_id: String,
}

async fn handle_delete(msg: &ClientMessage) -> ServerMessage {
    let params: Result<ExternalAgentsDeleteParams, _> = msg.parse_payload();

    match params {
        Ok(request) => {
            tracing::info!("external_agents.delete: task_id={}, agent_id={}",
                request.task_id, request.agent_id);

            let workspace_root = get_workspace_root();
            let agents_dir = workspace_root
                .join("tasks")
                .join(&request.task_id)
                .join(".at")
                .join("external_agents");

            // 删除 session.yaml 文件
            let session_yaml_path = agents_dir.join(format!("{}.yaml", request.agent_id));
            if session_yaml_path.exists() {
                if let Err(e) = std::fs::remove_file(&session_yaml_path) {
                    tracing::error!("external_agents.delete: failed to remove session.yaml: {}", e);
                    return ServerMessage::error(
                        &msg.msg_type,
                        msg.id.clone(),
                        ErrorCode::InternalError,
                        &format!("Failed to delete session.yaml: {}", e),
                    );
                }
                tracing::info!("external_agents.delete: removed {}", session_yaml_path.display());
            } else {
                tracing::warn!("external_agents.delete: session.yaml not found: {}", session_yaml_path.display());
            }

            // 删除 agent 目录（包含 init/status/takeover 等运行记录）
            let agent_dir = agents_dir.join(&request.agent_id);
            if agent_dir.exists() {
                if let Err(e) = std::fs::remove_dir_all(&agent_dir) {
                    tracing::error!("external_agents.delete: failed to remove agent dir: {}", e);
                    return ServerMessage::error(
                        &msg.msg_type,
                        msg.id.clone(),
                        ErrorCode::InternalError,
                        &format!("Failed to delete agent directory: {}", e),
                    );
                }
                tracing::info!("external_agents.delete: removed agent dir {}", agent_dir.display());
            }

            // 推送 deleted 事件给前端，附带最新的 agents 列表
            let run_registry = get_run_registry();

            // 获取最新的 agents 列表
            let agents_dir = workspace_root
                .join("tasks")
                .join(&request.task_id)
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

            let deleted_event = serde_json::json!({
                "type": "external_agent_deleted",
                "task_id": request.task_id,
                "agent_id": request.agent_id,
                "agents": agents,
                "count": agents.len(),
            });
            run_registry.publish_raw_to_task(&request.task_id, deleted_event).await;

            ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                "deleted": true,
                "agent_id": request.agent_id,
                "message": format!("Agent {} deleted", request.agent_id)
            }))
        }
        Err(e) => {
            tracing::error!("external_agents.delete: invalid params: {:?}", e);
            ServerMessage::error(
                &msg.msg_type,
                msg.id.clone(),
                ErrorCode::InvalidParams,
                "Invalid parameters. Required: task_id, agent_id",
            )
        }
    }
}