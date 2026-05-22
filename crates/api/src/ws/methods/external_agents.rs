//! External Agents WebSocket methods
//!
//! 接口：
//! - external_agents.list_templates: 列出可用的外部 agent 模板（workspace 级别）
//! - external_agents.list: 列出某个 task 已初始化的外部 agent（用于 AgentStatusBar）
//! - external_agents.init: 初始化外部 agent（通过 external_agent 工具）
//! - external_agents.status: 查询某个外部 agent 的当前状态
//! - external_agents.update_context: 更新某个外部 agent 的上下文
//! - external_agents.takeover: 接管某个外部 agent 的会话
//! - external_agents.delete: 删除外部 agent 实例
//!
//! 队列管理：
//! - 所有操作使用 ExternalAgentQueue，基于 SESSION_ID 排队
//! - init 不入队（优先执行）

use std::path::PathBuf;
use serde::{Deserialize, Serialize};
use crate::config::get_workspace_root;
use crate::ws::message::*;
use artifacttrace_executor::ExternalAgentRegistry;
use artifacttrace_core::SessionYaml;
use artifacttrace_executor::get_external_agent_queue;

// Sub-modules for large handlers (sibling files in ws/methods/)
#[path = "external_status.rs"]
mod external_status;
#[path = "external_update.rs"]
mod external_update;
#[path = "external_takeover.rs"]
mod external_takeover;
#[path = "external_delete.rs"]
mod external_delete;

// Re-export params types from message/params.rs
pub use crate::ws::message::ExternalAgentsStatusParams;
pub use crate::ws::message::ExternalAgentsUpdateContextParams;
pub use crate::ws::message::ExternalAgentsTakeoverParams;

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
pub fn get_session_id(session: &SessionYaml, agent_id: &str) -> String {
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
        "external_agents.status" => external_status::handle_status(msg).await,
        "external_agents.update_context" => external_update::handle_update_context(msg).await,
        "external_agents.takeover" => external_takeover::handle_takeover(msg).await,
        "external_agents.delete" => external_delete::handle_delete(msg).await,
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