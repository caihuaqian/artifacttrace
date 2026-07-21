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

use serde::{Deserialize, Serialize};
use crate::config::get_workspace_root;
use crate::ws::message::*;
use artifacttrace_executor::ExternalAgentRegistry;
use artifacttrace_core::SessionYaml;
use artifacttrace_executor::get_external_agent_queue;
use artifacttrace_executor::{build_external_terminal_context, spawn_interactive_pty, get_tool_context_registry};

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

/// Request params for scan_local（扫描本地 claude/codex session 并造实例）
#[derive(Debug, Deserialize)]
struct ExternalAgentsScanLocalParams {
    task_id: String,
}

/// Request params for open_terminal（为 external agent 起内嵌交互终端）
#[derive(Debug, Deserialize)]
struct ExternalAgentsOpenTerminalParams {
    task_id: String,
    agent_id: String,
}

/// Request params for close_terminal
#[derive(Debug, Deserialize)]
struct ExternalAgentsCloseTerminalParams {
    tool_context_id: String,
}

/// Request params for get_env_vars
#[derive(Debug, Deserialize)]
struct ExternalAgentsGetEnvVarsParams {
    task_id: String,
    agent_id: String,
}

/// Request params for set_env_vars
#[derive(Debug, Deserialize)]
struct ExternalAgentsSetEnvVarsParams {
    task_id: String,
    agent_id: String,
    env_vars: std::collections::HashMap<String, String>,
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
        "external_agents.scan_local" => handle_scan_local(msg).await,
        "external_agents.open_terminal" => handle_open_terminal(msg).await,
        "external_agents.close_terminal" => handle_close_terminal(msg).await,
        "external_agents.get_env_vars" => handle_get_env_vars(msg).await,
        "external_agents.set_env_vars" => handle_set_env_vars(msg).await,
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
                Ok(_reg) => {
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

/// 本地 claude home（CLAUDE_HOME 优先，否则 ~/.claude）
fn claude_home() -> std::path::PathBuf {
    if let Ok(h) = std::env::var("CLAUDE_HOME") {
        return std::path::PathBuf::from(h);
    }
    home_dir().join(".claude")
}

/// 本地 codex home（CODEX_HOME 优先，否则 ~/.codex）
fn codex_home() -> std::path::PathBuf {
    if let Ok(h) = std::env::var("CODEX_HOME") {
        return std::path::PathBuf::from(h);
    }
    home_dir().join(".codex")
}

fn home_dir() -> std::path::PathBuf {
    std::env::var("HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| std::path::PathBuf::from("/"))
}

/// external_agents.scan_local - 扫描本地 claude/codex session，按 cwd 归属本 task，
/// 直接造成 external_agent 实例（status: Ready, custom_env_vars.SESSION_ID = 本地 sid）。
/// 复用 external_agent 体系：send 自动是 resume（claude --resume <sid>），takeover 自动给命令。
async fn handle_scan_local(msg: &ClientMessage) -> ServerMessage {
    let params: Result<ExternalAgentsScanLocalParams, _> = msg.parse_payload();
    let request = match params {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("external_agents.scan_local: invalid params: {:?}", e);
            return ServerMessage::error(
                &msg.msg_type,
                msg.id.clone(),
                ErrorCode::InvalidParams,
                "Invalid parameters. Required: task_id",
            );
        }
    };

    let workspace_root = get_workspace_root();
    let task_dir_abs = workspace_root.join("tasks").join(&request.task_id);

    // registry 取 claude_code_local / codex_local 模板（缺哪个就跳过哪个 source）
    let registry_path = workspace_root.join("external_agents").join("registry.yaml");
    let registry = match artifacttrace_core::RegistryYaml::from_file(&registry_path) {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("external_agents.scan_local: failed to read registry.yaml: {}", e);
            return ServerMessage::error(
                &msg.msg_type,
                msg.id.clone(),
                ErrorCode::InternalError,
                &format!("Failed to read registry.yaml: {}", e),
            );
        }
    };
    let claude_template = registry.templates.iter().find(|t| t.template_id == "claude_code_local");
    let codex_template = registry.templates.iter().find(|t| t.template_id == "codex_local");

    // 扫描 claude + codex
    let mut sessions = artifacttrace_core::local_sessions::scan_claude(&claude_home());
    sessions.extend(artifacttrace_core::local_sessions::scan_codex(&codex_home()));
    let matched = artifacttrace_core::local_sessions::filter_for_task(&sessions, &task_dir_abs);

    let agents_dir = task_dir_abs.join(".at").join("external_agents");
    if let Err(e) = std::fs::create_dir_all(&agents_dir) {
        return ServerMessage::error(
            &msg.msg_type,
            msg.id.clone(),
            ErrorCode::InternalError,
            &format!("Failed to create agents dir: {}", e),
        );
    }

    let mut created = Vec::new();
    let mut skipped = Vec::new();

    // 预扫现有实例的 SESSION_ID，按 sid 去重（不管 agent_id，避免改命名/重复扫描造重复实例）
    let mut existing_sids: std::collections::HashSet<String> = std::collections::HashSet::new();
    if let Ok(entries) = std::fs::read_dir(&agents_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().map(|e| e == "yaml").unwrap_or(false) {
                if let Ok(s) = SessionYaml::from_file(&p) {
                    if let Some(sid) = s
                        .custom_env_vars
                        .as_ref()
                        .and_then(|v| v.get("SESSION_ID"))
                        .cloned()
                    {
                        existing_sids.insert(sid);
                    }
                }
            }
        }
    }

    for info in matched {
        // 按 source 选模板/前缀；模板缺失则跳过该 source
        let (template_id, prefix, template_opt) = match info.source {
            artifacttrace_core::local_sessions::LocalSessionSource::Claude => {
                ("claude_code_local", "claude", claude_template)
            }
            artifacttrace_core::local_sessions::LocalSessionSource::Codex => {
                ("codex_local", "codex", codex_template)
            }
        };
        let template = match template_opt {
            Some(t) => t,
            None => continue,
        };

        // 同 sid 跳过：该 task 下已有任意实例（不管 agent_id）的 SESSION_ID 等于此 sid
        if existing_sids.contains(&info.session_id) {
            skipped.push(serde_json::json!({
                "session_id": info.session_id,
            }));
            continue;
        }

        let suffix = artifacttrace_core::local_sessions::sid_suffix(&info.session_id, 4);
        let agent_id = format!("{}_{}", prefix, suffix);
        let yaml_path = agents_dir.join(format!("{}.yaml", agent_id));

        existing_sids.insert(info.session_id.clone());

        let mut custom_env = std::collections::HashMap::new();
        custom_env.insert("SESSION_ID".to_string(), info.session_id.clone());

        let session = SessionYaml {
            agent_id: agent_id.clone(),
            template_id: template_id.to_string(),
            status: artifacttrace_core::SessionStatus::Ready,
            created_at: Some(chrono::Utc::now()),
            created_by: Some("local_session_scan".to_string()),
            task_dir: Some(format!("tasks/{}", request.task_id)),
            agent_type: template.agent_type.clone(),
            runner_path: template.runner_path.clone(),
            workspace_dir: Some(workspace_root.clone()),
            default_timeout_secs: template.default_timeout_secs,
            required_env_vars: template.required_env_vars.clone(),
            custom_env_vars: Some(custom_env),
            init_result: Some(serde_json::json!({
                "sessionId": info.session_id,
                "title": info.title,
                "source": "local_scan",
            })),
            last_run_id: None,
            last_run_summary: None,
            last_run_at: None,
        };

        match session.to_file(&yaml_path) {
            Ok(_) => {
                created.push(serde_json::json!({
                    "agent_id": agent_id,
                    "session_id": info.session_id,
                    "title": info.title,
                    "cwd": info.cwd,
                }));
            }
            Err(e) => {
                tracing::error!(
                    "external_agents.scan_local: write {} failed: {}",
                    yaml_path.display(),
                    e
                );
            }
        }
    }

    tracing::info!(
        "external_agents.scan_local: task={} scanned={} created={} skipped={}",
        request.task_id,
        sessions.len(),
        created.len(),
        skipped.len()
    );

    // 有新增时推送 external_agent_created 事件，前端 AgentStatusBar 自动刷新
    // （AgentStatusBar 自己 subscribe created/initialized/deleted 事件，不读父组件 state）
    if !created.is_empty() {
        let agents = crate::callagent_handler::build_external_agents_list(
            &request.task_id,
            &workspace_root,
        )
        .await;
        let event = serde_json::json!({
            "type": "external_agent_created",
            "task_id": request.task_id,
            "agents": agents,
        });
        crate::run_registry::get_run_registry()
            .publish_raw_to_task(&request.task_id, event)
            .await;
    }

    ServerMessage::success(
        &msg.msg_type,
        msg.id.clone(),
        serde_json::json!({
            "created": created,
            "created_count": created.len(),
            "skipped": skipped,
            "scanned_total": sessions.len(),
        }),
    )
}

/// external_agents.open_terminal - 为 external agent 起一个内嵌交互式 PTY 终端（resume）。
/// 读 session.yaml 拿 SESSION_ID + user_env_vars → 构造 resume 命令 → 创建 tool_context +
/// spawn PTY（cwd=task_dir，env 注入 user_env_vars）→ 返回 tool_context_id，前端 TerminalTab 连 /ws/terminal。
async fn handle_open_terminal(msg: &ClientMessage) -> ServerMessage {
    let params: Result<ExternalAgentsOpenTerminalParams, _> = msg.parse_payload();
    let request = match params {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("external_agents.open_terminal: invalid params: {:?}", e);
            return ServerMessage::error(
                &msg.msg_type,
                msg.id.clone(),
                ErrorCode::InvalidParams,
                "Invalid parameters. Required: task_id, agent_id",
            );
        }
    };

    let workspace_root = get_workspace_root();

    // 幂等：该 agent 已有活跃 external terminal 则复用（切回复用，不重开 PTY）
    if let Some(reg) = get_tool_context_registry() {
        for info in reg.list_running_filtered(Some(&request.task_id), false) {
            if info.tool_name == "external_agent_terminal"
                && info.agent_id == request.agent_id
            {
                tracing::info!(
                    "external_agents.open_terminal: reuse existing tool_context_id={} for agent={}",
                    info.tool_context_id, request.agent_id
                );
                return ServerMessage::success(
                    &msg.msg_type,
                    msg.id.clone(),
                    serde_json::json!({
                        "tool_context_id": info.tool_context_id,
                        "command": info.command.unwrap_or_default(),
                        "reused": true,
                    }),
                );
            }
        }
    }

    let yaml_path = workspace_root
        .join("tasks")
        .join(&request.task_id)
        .join(".at")
        .join("external_agents")
        .join(format!("{}.yaml", request.agent_id));
    let session = match SessionYaml::from_file(&yaml_path) {
        Ok(s) => s,
        Err(e) => {
            return ServerMessage::error(
                &msg.msg_type,
                msg.id.clone(),
                ErrorCode::InternalError,
                &format!("Failed to read session.yaml: {}", e),
            );
        }
    };

    let session_id = session
        .custom_env_vars
        .as_ref()
        .and_then(|v| v.get("SESSION_ID"))
        .cloned();

    // 按 template 构造交互式 resume 命令
    let command = match session.template_id.as_str() {
        "claude_code_local" => match &session_id {
            Some(sid) => format!("claude --resume {}", sid),
            None => "claude".to_string(),
        },
        "codex_local" => match &session_id {
            Some(sid) => format!("codex resume {}", sid),
            None => "codex".to_string(),
        },
        other => {
            return ServerMessage::error(
                &msg.msg_type,
                msg.id.clone(),
                ErrorCode::InternalError,
                &format!("open_terminal not supported for template: {}", other),
            );
        }
    };

    let extra_env = session.custom_env_vars.unwrap_or_default();
    let task_dir = workspace_root.join("tasks").join(&request.task_id);

    let ctx = build_external_terminal_context(
        request.agent_id.clone(),
        request.task_id.clone(),
        workspace_root.clone(),
        task_dir.clone(),
        command.clone(),
    );

    let registry = match get_tool_context_registry() {
        Some(r) => r,
        None => {
            return ServerMessage::error(
                &msg.msg_type,
                msg.id.clone(),
                ErrorCode::InternalError,
                "tool_context_registry not initialized",
            );
        }
    };
    let ctx_arc = registry.register_sync(ctx);

    if let Err(e) = spawn_interactive_pty(ctx_arc.clone(), &command, &task_dir, &extra_env) {
        registry.remove(&ctx_arc.id);
        return ServerMessage::error(
            &msg.msg_type,
            msg.id.clone(),
            ErrorCode::InternalError,
            &format!("Failed to spawn terminal: {}", e),
        );
    }

    tracing::info!(
        "external_agents.open_terminal: agent={} tool_context_id={} command='{}'",
        request.agent_id, ctx_arc.id, command
    );

    ServerMessage::success(
        &msg.msg_type,
        msg.id.clone(),
        serde_json::json!({
            "tool_context_id": ctx_arc.id,
            "command": command,
        }),
    )
}

/// external_agents.close_terminal - 关闭内嵌终端：cancel + kill 子进程 + 注销 tool_context。
async fn handle_close_terminal(msg: &ClientMessage) -> ServerMessage {
    let params: Result<ExternalAgentsCloseTerminalParams, _> = msg.parse_payload();
    let request = match params {
        Ok(r) => r,
        Err(_) => {
            return ServerMessage::error(
                &msg.msg_type,
                msg.id.clone(),
                ErrorCode::InvalidParams,
                "Invalid parameters. Required: tool_context_id",
            );
        }
    };
    let tcid = &request.tool_context_id;

    if let Some(reg) = get_tool_context_registry() {
        if let Some(ctx) = reg.get(tcid) {
            ctx.cancel_flag
                .store(true, std::sync::atomic::Ordering::SeqCst);
            // 用 pid kill 子进程（reader loop 阻塞读时 cancel_flag 不响应，靠 kill 触发 EOF）
            if let Ok(pid_lock) = ctx.pid.lock() {
                if let Some(pid) = *pid_lock {
                    #[cfg(unix)]
                    let _ = std::process::Command::new("kill")
                        .arg(pid.to_string())
                        .status();
                }
            }
        }
        reg.remove_pty_handles(tcid);
        reg.remove(tcid);
    }

    tracing::info!("external_agents.close_terminal: tool_context_id={}", tcid);

    ServerMessage::success(
        &msg.msg_type,
        msg.id.clone(),
        serde_json::json!({ "closed": true, "tool_context_id": tcid }),
    )
}

/// external_agents.get_env_vars - 读取 external agent 的用户自定义环境变量。
async fn handle_get_env_vars(msg: &ClientMessage) -> ServerMessage {
    let params: Result<ExternalAgentsGetEnvVarsParams, _> = msg.parse_payload();
    let request = match params {
        Ok(r) => r,
        Err(_) => {
            return ServerMessage::error(
                &msg.msg_type,
                msg.id.clone(),
                ErrorCode::InvalidParams,
                "Invalid parameters. Required: task_id, agent_id",
            );
        }
    };
    let workspace_root = get_workspace_root();
    let yaml_path = workspace_root
        .join("tasks")
        .join(&request.task_id)
        .join(".at")
        .join("external_agents")
        .join(format!("{}.yaml", request.agent_id));
    let env_vars = match SessionYaml::from_file(&yaml_path) {
        Ok(s) => s.custom_env_vars.unwrap_or_default()
            .into_iter()
            .filter(|(k, _)| k != "SESSION_ID")
            .collect(),
        Err(_) => std::collections::HashMap::new(),
    };
    ServerMessage::success(
        &msg.msg_type,
        msg.id.clone(),
        serde_json::json!({ "env_vars": env_vars }),
    )
}

/// external_agents.set_env_vars - 写回 external agent 的用户自定义环境变量（覆盖）。
async fn handle_set_env_vars(msg: &ClientMessage) -> ServerMessage {
    let params: Result<ExternalAgentsSetEnvVarsParams, _> = msg.parse_payload();
    let request = match params {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("external_agents.set_env_vars: invalid params: {:?}", e);
            return ServerMessage::error(
                &msg.msg_type,
                msg.id.clone(),
                ErrorCode::InvalidParams,
                "Invalid parameters. Required: task_id, agent_id, env_vars",
            );
        }
    };
    let workspace_root = get_workspace_root();
    let yaml_path = workspace_root
        .join("tasks")
        .join(&request.task_id)
        .join(".at")
        .join("external_agents")
        .join(format!("{}.yaml", request.agent_id));
    let mut session = match SessionYaml::from_file(&yaml_path) {
        Ok(s) => s,
        Err(e) => {
            return ServerMessage::error(
                &msg.msg_type,
                msg.id.clone(),
                ErrorCode::InternalError,
                &format!("Failed to read session.yaml: {}", e),
            );
        }
    };
    // 合并到 custom_env_vars：保留 SESSION_ID（框架管理），其余用用户传的覆盖
    let mut merged = std::collections::HashMap::new();
    if let Some(existing) = session.custom_env_vars.as_ref() {
        if let Some(sid) = existing.get("SESSION_ID") {
            merged.insert("SESSION_ID".to_string(), sid.clone());
        }
    }
    for (k, v) in request.env_vars {
        merged.insert(k, v);
    }
    session.custom_env_vars = Some(merged);
    if let Err(e) = session.to_file(&yaml_path) {
        return ServerMessage::error(
            &msg.msg_type,
            msg.id.clone(),
            ErrorCode::InternalError,
            &format!("Failed to write session.yaml: {}", e),
        );
    }
    ServerMessage::success(
        &msg.msg_type,
        msg.id.clone(),
        serde_json::json!({ "saved": true }),
    )
}