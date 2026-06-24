//! External agent tool - manage external agent instances
//!
//! This tool enables 阿排 to manage external agent instances:
//! - list: List existing external agent instances for current task
//! - list_template: List available templates to create
//! - create: Create a new external agent instance (快速返回，后台执行 init)
//!
//! init 传递的层级：
//! - Layer 1: 身份（从 template）
//! - Layer 2: history_summary（从 HistoryProvider）
//! - Layer 3: recent_conversation（从 HistoryProvider）
//! - Layer 4: TASK.md + SKILLS.md（从 task_dir）
//! - Layer 5: 环境（workspace_dir, cwd）
//! - Layer 6: injection_plan（可选）

use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::tool::{Tool, require_str};
use crate::tool_context::ToolContext;
use crate::external_loop::{ExternalAgentRegistry, execute_init};
#[allow(unused_imports)]
use crate::tools::call_agent::{get_external_agent_event_handler, ExternalAgentEventHandler,
    get_external_agent_history_provider};

// ==================== 数据结构 ====================

/// Custom environment variable definition
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomEnvVar {
    pub name: String,
    pub description: String,
    #[serde(default)]
    pub default: Option<String>,
    #[serde(default = "default_required")]
    pub required: bool,
}

fn default_required() -> bool { false }

/// Template info from registry.yaml
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TemplateInfo {
    pub template_id: String,
    pub name: String,
    pub description: String,
    #[serde(default = "default_agent_type_str")]
    pub agent_type: String,
    pub runner_path: String,
    #[serde(default = "default_timeout")]
    pub default_timeout_secs: u32,
    #[serde(default)]
    pub custom_env_vars: Vec<CustomEnvVar>,
    #[serde(default)]
    pub capabilities: Vec<String>,
}

fn default_agent_type_str() -> String { "cli".to_string() }
fn default_timeout() -> u32 { 300 }

/// Registry.yaml structure
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegistryYaml {
    pub templates: Vec<TemplateInfo>,
}

// ==================== ExternalAgentTool ====================

pub struct ExternalAgentTool;

impl ExternalAgentTool {
    pub fn new() -> Self { Self }
}

impl Default for ExternalAgentTool {
    fn default() -> Self { Self::new() }
}

#[async_trait]
impl Tool for ExternalAgentTool {
    fn name(&self) -> &str { "external_agent" }

    fn description(&self) -> &str {
        "Manage external agent instances. Use 'list' to see existing instances, 'list_template' to see available templates, and 'create' to create a new instance that can be referenced with @agentId."
    }

    fn parameters_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "action": {
                    "type": "string",
                    "description": "Action: 'list', 'list_template', or 'create'",
                    "enum": ["list", "list_template", "create"]
                },
                "template_id": { "type": "string", "description": "Template ID for create" },
                "agent_id": { "type": "string", "description": "Agent ID for create" },
                "env_vars": { "type": "object", "description": "Custom env vars" }
            },
            "required": ["action"]
        })
    }

    async fn execute(&self, params: serde_json::Value, ctx: Arc<ToolContext>) {
        tracing::info!("ExternalAgentTool::execute params={:?}", params);

        let action = match require_str(&params, "action") {
            Ok(a) => a,
            Err(e) => {
                ctx.fail(e.to_string());
                return;
            }
        };

        match action {
            "list" => self.execute_list(ctx),
            "list_template" => self.execute_list_template(ctx),
            "create" => self.execute_create(&params, ctx).await,
            _ => ctx.fail(format!("Unknown action: {}", action)),
        }
    }
}

impl ExternalAgentTool {
    fn execute_list(&self, ctx: Arc<ToolContext>) {
        let task_dir = ctx.task_dir.as_ref().ok_or_else(|| {
            ctx.fail("task_dir not set".to_string());
        });

        if task_dir.is_err() { return; }
        let task_dir = task_dir.unwrap();

        let agents_dir = task_dir.join(".at").join("external_agents");

        if !agents_dir.exists() {
            ctx.complete(serde_json::json!({ "agents": [], "count": 0 }));
            return;
        }

        let mut agents = Vec::new();
        if let Ok(entries) = std::fs::read_dir(&agents_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().map(|e| e == "yaml").unwrap_or(false) {
                    if let Some(_agent_id) = path.file_stem().and_then(|s| s.to_str()) {
                        if let Ok(session) = read_session_yaml_core(&path) {
                            agents.push(serde_json::json!({
                                "agent_id": session.agent_id,
                                "template_id": session.template_id,
                                "status": format!("{:?}", session.status),
                                "created_at": session.created_at,
                                "last_run_summary": session.last_run_summary
                            }));
                        }
                    }
                }
            }
        }

        ctx.complete(serde_json::json!({ "agents": agents, "count": agents.len() }));
    }

    fn execute_list_template(&self, ctx: Arc<ToolContext>) {
        let workspace_root = &ctx.workspace_root;
        let registry_path = workspace_root.join("external_agents").join("registry.yaml");

        if !registry_path.exists() {
            ctx.complete(serde_json::json!({
                "templates": [], "count": 0,
                "message": "registry.yaml not found"
            }));
            return;
        }

        let registry = match read_registry_yaml(&registry_path) {
            Ok(r) => r,
            Err(e) => { ctx.fail(e); return; }
        };

        let templates: Vec<serde_json::Value> = registry.templates.iter()
            .map(|t| serde_json::json!({
                "template_id": t.template_id,
                "name": t.name,
                "description": t.description,
                "runner_path": t.runner_path,
                "default_timeout_secs": t.default_timeout_secs,
                "custom_env_vars": t.custom_env_vars.iter().map(|v| serde_json::json!({
                    "name": v.name, "description": v.description,
                    "default": v.default, "required": v.required
                })).collect::<Vec<_>>(),
                "capabilities": t.capabilities
            }))
            .collect();

        ctx.complete(serde_json::json!({ "templates": templates, "count": templates.len() }));
    }

    /// Create agent - 快速返回，后台执行 init
    async fn execute_create(&self, params: &serde_json::Value, ctx: Arc<ToolContext>) {
        let template_id = match require_str(params, "template_id") {
            Ok(id) => id.to_string(),
            Err(e) => { ctx.fail(format!("template_id required: {}", e)); return; }
        };
        let agent_id = match require_str(params, "agent_id") {
            Ok(id) => id.to_string(),
            Err(e) => { ctx.fail(format!("agent_id required: {}", e)); return; }
        };

        let task_dir = ctx.task_dir.clone().unwrap_or_else(|| {
            ctx.fail("task_dir not set".to_string());
            PathBuf::new()
        });
        if task_dir.as_os_str().is_empty() { return; }

        let workspace_root = ctx.workspace_root.clone();
        let agents_dir = task_dir.join(".at").join("external_agents");

        // 创建目录
        if let Err(e) = std::fs::create_dir_all(&agents_dir) {
            ctx.fail(format!("创建目录失败: {}", e));
            return;
        }

        // 检查是否已存在
        let agent_yaml_path = agents_dir.join(format!("{}.yaml", agent_id));
        if agent_yaml_path.exists() {
            ctx.fail(format!("agent_id 已存在: {}", agent_id));
            return;
        }

        // 读取 registry
        let registry_path = workspace_root.join("external_agents").join("registry.yaml");
        let registry = match read_registry_yaml(&registry_path) {
            Ok(r) => r,
            Err(e) => { ctx.fail(e); return; }
        };

        let template = registry.templates.iter()
            .find(|t| t.template_id == template_id)
            .cloned();

        let template = match template {
            Some(t) => t,
            None => { ctx.fail(format!("template not found: {}", template_id)); return; }
        };

        // 解析 env_vars
        let user_env_vars: std::collections::HashMap<String, String> = params.get("env_vars")
            .and_then(|v| v.as_object())
            .map(|obj| obj.iter()
                .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                .collect())
            .unwrap_or_default();

        // 验证并合并 env_vars
        let mut final_env_vars = std::collections::HashMap::new();
        for var_def in &template.custom_env_vars {
            if var_def.required && user_env_vars.get(&var_def.name).is_none() && var_def.default.is_none() {
                ctx.fail(format!("Missing required env_var: {}", var_def.name));
                return;
            }
            let value = user_env_vars.get(&var_def.name)
                .cloned()
                .or_else(|| var_def.default.clone())
                .unwrap_or_default();
            if !value.is_empty() {
                final_env_vars.insert(var_def.name.clone(), value);
            }
        }

        // task_id (convert to owned String for spawn)
        let task_id = task_dir.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("unknown")
            .to_string();

        // 创建 session（状态 uninitialized）
        let agent_type = match template.agent_type.as_str() {
            "cli" => artifacttrace_core::ExternalAgentType::Cli,
            "web" => artifacttrace_core::ExternalAgentType::Web,
            _ => artifacttrace_core::ExternalAgentType::Cli,
        };

        let session = artifacttrace_core::SessionYaml {
            agent_id: agent_id.clone(),
            template_id: template_id.clone(),
            status: artifacttrace_core::SessionStatus::Uninitialized,
            created_at: Some(chrono::Utc::now()),
            created_by: Some("阿排".to_string()),
            task_dir: None,
            agent_type,
            runner_path: template.runner_path.clone(),
            workspace_dir: Some(workspace_root.clone()),
            default_timeout_secs: template.default_timeout_secs,
            required_env_vars: Vec::new(),
            custom_env_vars: Some(final_env_vars.clone()),
            init_result: None,
            last_run_id: None,
            last_run_summary: None,
            last_run_at: None,
        };

        // 写入 session.yaml
        if let Err(e) = write_session_yaml_core(&agent_yaml_path, &session) {
            ctx.fail(e);
            return;
        }

        // 推送 created 事件给前端
        let task_id_for_event = task_id.clone();
        let agent_id_for_event = agent_id.clone();
        let template_id_for_event = template_id.clone();
        if let Some(handler) = get_external_agent_event_handler() {
            tokio::spawn(async move {
                handler.handle_created(&task_id_for_event, &agent_id_for_event, &template_id_for_event, "uninitialized").await;
            });
        }

        // 快速返回 - agent 已创建（状态 uninitialized）
        ctx.complete(serde_json::json!({
            "agent_id": agent_id,
            "template_id": template_id,
            "status": "created",
            "init_status": "pending",
            "summary": format!("实例已创建，后台正在初始化。可通过 @{} 引用", agent_id)
        }));

        // 获取 Layer 2/3 数据（history）
        let history_provider = get_external_agent_history_provider();
        let history_summary = if let Some(provider) = &history_provider {
            provider.get_history_summary(&task_id).await
        } else {
            None
        };
        let recent_conversation = if let Some(provider) = &history_provider {
            provider.get_recent_conversation(&task_id, ctx.agent_id.as_str(), 10).await
        } else {
            None
        };

        // 构建 Layer 4（TASK.md + SKILLS.md）
        let context_update = build_layer4_context(&task_dir);

        // 后台执行 init（spawn，不阻塞）
        tokio::spawn(async move {
            // 生成 run_id 格式: run_YYYYMMDD_HHMMSS_XXXX (四位随机 hex，和 send 一样)
            let random_hex = format!("{:04x}", rand::random::<u16>());
            let init_run_id = format!("run_{}_{}_{}", chrono::Utc::now().format("%Y%m%d"), chrono::Utc::now().format("%H%M%S"), random_hex);
            tracing::info!("external_agent: background init for {} with run_id={}", agent_id, init_run_id);

            let result = execute_init(
                init_run_id.clone(),
                agent_id.clone(),
                task_id.to_string(),
                workspace_root.clone(),
                session.clone(),
                context_update,  // Layer 4
                history_summary,  // Layer 2
                recent_conversation,  // Layer 3
                None, None, None
            ).await;

            match result {
                Ok(r) if r.status == "completed" || r.status == "success" => {
                    // 成功：更新 session
                    // init 放到 .at/run/run_xxx/ 目录下（和 send 一样的结构）
                    let runs_dir = workspace_root.join("tasks").join(&task_id).join(".at").join("run");
                    let vars_file = runs_dir.join(&init_run_id).join("output").join("custom_env_vars.sh");

                    let new_vars = if vars_file.exists() {
                        parse_custom_env_vars_content(&std::fs::read_to_string(&vars_file).unwrap_or_default())
                    } else {
                        std::collections::HashMap::new()
                    };

                    if let Ok(reg) = ExternalAgentRegistry::load(&task_id, &workspace_root) {
                        let _ = reg.update_session_with_custom_env_vars(&agent_id, &init_run_id, new_vars);
                    }
                    tracing::info!("external_agent: init completed for {}, vars_file={}", agent_id, vars_file.display());

                    // 推送 initialized 事件给前端
                    if let Some(handler) = get_external_agent_event_handler() {
                        handler.handle_initialized(&task_id, &agent_id, &init_run_id, true).await;
                    }
                }
                Ok(r) => {
                    tracing::warn!("external_agent: init failed for {}: {:?}", r.status, r.message);

                    // 失败：更新 session 状态为 InitFailed
                    if let Ok(reg) = ExternalAgentRegistry::load(&task_id, &workspace_root) {
                        let _ = reg.update_session_status(&agent_id, artifacttrace_core::SessionStatus::InitFailed);
                    }

                    // 推送 initialized 事件给前端（失败）
                    if let Some(handler) = get_external_agent_event_handler() {
                        handler.handle_initialized(&task_id, &agent_id, &init_run_id, false).await;
                    }
                }
                Err(e) => {
                    tracing::error!("external_agent: init error for {}: {}", agent_id, e);

                    // 失败：更新 session 状态为 InitFailed
                    if let Ok(reg) = ExternalAgentRegistry::load(&task_id, &workspace_root) {
                        let _ = reg.update_session_status(&agent_id, artifacttrace_core::SessionStatus::InitFailed);
                    }

                    // 推送 initialized 事件给前端（失败）
                    if let Some(handler) = get_external_agent_event_handler() {
                        handler.handle_initialized(&task_id, &agent_id, &init_run_id, false).await;
                    }
                }
            }
        });
    }
}

// ==================== 辅助函数 ====================

/// 构建 Layer 4 上下文（TASK.md + SKILLS.md）
fn build_layer4_context(task_dir: &PathBuf) -> Option<String> {
    let task_md = task_dir.join("TASK.md");
    let skills_md = task_dir.join("SKILLS.md");

    let mut parts = Vec::new();

    // 读取 TASK.md
    if task_md.exists() {
        if let Ok(content) = std::fs::read_to_string(&task_md) {
            parts.push(format!("## TASK.md\n\n{}", content));
        }
    }

    // 读取 SKILLS.md
    if skills_md.exists() {
        if let Ok(content) = std::fs::read_to_string(&skills_md) {
            parts.push(format!("## SKILLS.md\n\n{}", content));
        }
    }

    if parts.is_empty() {
        None
    } else {
        Some(parts.join("\n\n---\n\n"))
    }
}

fn resolve_runner_path(path: &str, workspace_root: &PathBuf) -> String {
    if path.starts_with("workspace://") {
        workspace_root.join(path.trim_start_matches("workspace://")).to_string_lossy().to_string()
    } else if path.starts_with("/") {
        path.to_string()
    } else {
        workspace_root.join(path).to_string_lossy().to_string()
    }
}

fn read_registry_yaml(path: &PathBuf) -> Result<RegistryYaml, String> {
    let content = std::fs::read_to_string(path)
        .map_err(|e| format!("读取 registry.yaml 失败: {}", e))?;
    serde_yaml::from_str(&content)
        .map_err(|e| format!("解析 registry.yaml 失败: {}", e))
}

fn read_session_yaml_core(path: &PathBuf) -> Result<artifacttrace_core::SessionYaml, String> {
    let content = std::fs::read_to_string(path)
        .map_err(|e| format!("读取 session.yaml 失败: {}", e))?;
    serde_yaml::from_str(&content)
        .map_err(|e| format!("解析 session.yaml 失败: {}", e))
}

fn write_session_yaml_core(path: &PathBuf, session: &artifacttrace_core::SessionYaml) -> Result<(), String> {
    let content = serde_yaml::to_string(session)
        .map_err(|e| format!("序列化 session.yaml 失败: {}", e))?;
    std::fs::write(path, content)
        .map_err(|e| format!("写入 session.yaml 失败: {}", e))
}

fn parse_custom_env_vars_content(content: &str) -> std::collections::HashMap<String, String> {
    content.lines()
        .filter_map(|line| {
            if line.starts_with("export ") {
                let line = line.trim_start_matches("export ");
                line.split_once("=").map(|(k, v)| (k.to_string(), v.trim_matches('"').to_string()))
            } else { None }
        })
        .collect()
}