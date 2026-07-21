//! External Agent Config
//!
//! YAML 配置解析：SessionYaml, TemplateInfo, RegistryYaml。

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::fs;
use crate::external_agent::{ExternalAgentType, SessionStatus};

use crate::error::CoreError;

/// Registry YAML - 模板列表（workspace/external_agents/registry.yaml）
/// 新格式：templates 字段
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegistryYaml {
    #[serde(default)]
    pub templates: Vec<TemplateInfo>,
}

/// 模板信息（workspace 级别）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TemplateInfo {
    pub template_id: String,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    /// 智能体类型：cli / web
    #[serde(default = "default_agent_type")]
    pub agent_type: ExternalAgentType,
    pub runner_path: String,
    #[serde(default = "default_timeout")]
    pub default_timeout_secs: u32,
    #[serde(default)]
    pub required_env_vars: Vec<String>,
    #[serde(default)]
    pub capabilities: Vec<String>,
}

fn default_agent_type() -> ExternalAgentType { ExternalAgentType::Cli }
fn default_timeout() -> u32 { 300 }

/// Session YAML - 每个 agent 实例的配置
/// 文件位置: tasks/{taskId}/.at/external_agents/{agentId}.yaml
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionYaml {
    // 基本信息
    pub agent_id: String,
    /// 模板 ID（如 kimi_chat, opl_chat, claude_local_coder）
    pub template_id: String,
    pub status: SessionStatus,
    pub created_at: Option<DateTime<Utc>>,
    pub created_by: Option<String>,

    // Task 关联
    pub task_dir: Option<String>,

    // 智体类型：cli / web
    #[serde(default = "default_agent_type_session")]
    pub agent_type: ExternalAgentType,

    // Runner 配置（从模板继承）
    pub runner_path: String,
    pub workspace_dir: Option<PathBuf>,
    #[serde(default = "default_timeout")]
    pub default_timeout_secs: u32,
    #[serde(default)]
    pub required_env_vars: Vec<String>,

    // 自定义环境变量（含框架管理的 SESSION_ID + 用户自定义如 HTTP_PROXY/HTTPS_PROXY）
    #[serde(default)]
    pub custom_env_vars: Option<std::collections::HashMap<String, String>>,

    // Init 结果（runner.sh init 返回的 JSON）
    #[serde(default)]
    pub init_result: Option<serde_json::Value>,

    // 执行历史
    pub last_run_id: Option<String>,
    pub last_run_summary: Option<String>,
    pub last_run_at: Option<DateTime<Utc>>,
}

fn default_agent_type_session() -> ExternalAgentType { ExternalAgentType::Cli }

impl SessionYaml {
    /// 从文件读取
    pub fn from_file(path: &Path) -> Result<Self, CoreError> {
        let content = fs::read_to_string(path)
            .map_err(|e| CoreError::IoError(format!("读取 session.yaml 失败: {}", e)))?;
        let session: Self = serde_yaml::from_str(&content)
            .map_err(|e| CoreError::ParseError(format!("解析 session.yaml 失败: {}", e)))?;
        Ok(session)
    }

    /// 写入文件
    pub fn to_file(&self, path: &Path) -> Result<(), CoreError> {
        let content = serde_yaml::to_string(self)
            .map_err(|e| CoreError::ParseError(format!("序列化 session.yaml 失败: {}", e)))?;
        fs::write(path, content)
            .map_err(|e| CoreError::IoError(format!("写入 session.yaml 失败: {}", e)))?;
        Ok(())
    }
}

impl Default for SessionYaml {
    fn default() -> Self {
        Self {
            agent_id: String::new(),
            template_id: String::new(),
            status: SessionStatus::Uninitialized,
            created_at: None,
            created_by: None,
            task_dir: None,
            agent_type: ExternalAgentType::Cli,
            runner_path: String::new(),
            workspace_dir: None,
            default_timeout_secs: 300,
            required_env_vars: Vec::new(),
            custom_env_vars: None,
            init_result: None,
            last_run_id: None,
            last_run_summary: None,
            last_run_at: None,
        }
    }
}

impl RegistryYaml {
    /// 从文件读取
    pub fn from_file(path: &Path) -> Result<Self, CoreError> {
        let content = fs::read_to_string(path)
            .map_err(|e| CoreError::IoError(format!("读取 registry.yaml 失败: {}", e)))?;
        let registry: Self = serde_yaml::from_str(&content)
            .map_err(|e| CoreError::ParseError(format!("解析 registry.yaml 失败: {}", e)))?;
        Ok(registry)
    }
}

/// 旧格式兼容（ExternalAgentConfig）
/// 用于旧代码兼容，新代码应使用 TemplateInfo
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExternalAgentConfig {
    pub id: String,
    pub name: Option<String>,
    pub runner_path: String,
    pub timeout_secs: Option<u32>,
    pub capabilities: Option<Vec<String>>,
}