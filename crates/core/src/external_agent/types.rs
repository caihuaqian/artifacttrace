//! External Agent Types
//!
//! 核心类型定义：AgentType, SessionStatus, RunnerEnv 等。

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::PathBuf;

/// 外部智能体类型
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum ExternalAgentType {
    Cli,
    Web,
}

impl fmt::Display for ExternalAgentType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ExternalAgentType::Cli => write!(f, "cli"),
            ExternalAgentType::Web => write!(f, "web"),
        }
    }
}

/// Session 状态
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum SessionStatus {
    Uninitialized,
    Initialized,
    InitFailed,
    Ready,
    Running,
    Failed,
    ContextFull,  // 上下文已满，需要创建新 session
}

impl fmt::Display for SessionStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SessionStatus::Uninitialized => write!(f, "uninitialized"),
            SessionStatus::Initialized => write!(f, "initialized"),
            SessionStatus::InitFailed => write!(f, "init_failed"),
            SessionStatus::Ready => write!(f, "ready"),
            SessionStatus::Running => write!(f, "running"),
            SessionStatus::Failed => write!(f, "failed"),
            SessionStatus::ContextFull => write!(f, "context_full"),
        }
    }
}

/// Runner 环境变量配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunnerEnv {
    // Layer 1: Identity
    pub run_id: String,
    pub agent_id: String,
    pub agent_type: ExternalAgentType,
    pub agent_template_id: String,

    // Layer 2/3: History (文件路径)
    pub history_summary_file: PathBuf,
    pub recent_conversation_file: PathBuf,

    // Layer 4: Task Context
    pub task_id: String,
    pub task_dir: PathBuf,
    pub task_file: PathBuf,
    pub skills_file: PathBuf,

    // Injection Plan (上下文注入计划)
    pub injection_plan_file: PathBuf,

    // Layer 5: Environment
    pub workspace_dir: PathBuf,
    pub cwd: PathBuf,

    // Layer 7: User Request
    pub msg_file: PathBuf,
    pub selected_content_file: PathBuf,

    // Session (跨执行)
    pub session_id: Option<String>,
    pub run_dir: PathBuf,
    pub timeout_secs: u32,

    /// Session yaml 文件路径（runner.sh 可直接更新状态）
    pub session_yaml_file: PathBuf,

    /// 自定义环境变量（从 session yaml 读取）
    #[serde(default)]
    pub custom_env_vars: Option<std::collections::HashMap<String, String>>,
}

impl RunnerEnv {
    /// 生成 env.sh 内容
    pub fn to_env_sh(&self) -> String {
        let session_id_str = self.session_id.as_deref().unwrap_or("");
        let mut content = format!(
            "# env.sh - 由框架生成\n\
             # Layer 1: Identity\n\
             export RUN_ID=\"{}\"\n\
             export AGENT_ID=\"{}\"\n\
             export AGENT_TYPE=\"{}\"\n\
             export AGENT_TEMPLATE_ID=\"{}\"\n\
             \n\
             # Layer 2/3: History\n\
             export HISTORY_SUMMARY_FILE=\"{}\"\n\
             export RECENT_CONVERSATION_FILE=\"{}\"\n\
             \n\
             # Layer 4: Task Context\n\
             export TASK_ID=\"{}\"\n\
             export TASK_DIR=\"{}\"\n\
             export TASK_FILE=\"{}\"\n\
             export SKILLS_FILE=\"{}\"\n\
             \n\
             # Injection Plan (上下文注入计划)\n\
             export INJECTION_PLAN_FILE=\"{}\"\n\
             \n\
             # Layer 5: Environment\n\
             export WORKSPACE_DIR=\"{}\"\n\
             export CWD=\"{}\"\n\
             \n\
             # Layer 7: User Request\n\
             export MSG_FILE=\"{}\"\n\
             export SELECTED_CONTENT_FILE=\"{}\"\n\
             \n\
             # Session & Run\n\
             export SESSION_ID=\"{}\"\n\
             export RUN_DIR=\"{}\"\n\
             export TIMEOUT_SECS=\"{}\"\n\
             export SESSION_YAML_FILE=\"{}\"\n",
            self.run_id,
            self.agent_id,
            serde_json::to_string(&self.agent_type).unwrap().replace("\"", ""),
            self.agent_template_id,
            self.history_summary_file.display(),
            self.recent_conversation_file.display(),
            self.task_id,
            self.task_dir.display(),
            self.task_file.display(),
            self.skills_file.display(),
            self.injection_plan_file.display(),
            self.workspace_dir.display(),
            self.cwd.display(),
            self.msg_file.display(),
            self.selected_content_file.display(),
            session_id_str,
            self.run_dir.display(),
            self.timeout_secs,
            self.session_yaml_file.display()
        );

        // 添加自定义环境变量
        if let Some(custom_vars) = &self.custom_env_vars {
            content.push_str("\n# Custom Environment Variables\n");
            for (key, value) in custom_vars {
                content.push_str(&format!("export {}=\"{}\"\n", key, value));
            }
        }

        content
    }
}

/// 外部调用结果（从 trace.jsonl 最后一行解析）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExternalCallResult {
    pub status: String,
    pub session_id: Option<String>,
    pub summary: String,
    pub duration_ms: u64,
}

/// Agent 状态信息（用于 status 查询）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentStatus {
    pub agent_id: String,
    pub status: SessionStatus,
    pub context_sync_at: Option<DateTime<Utc>>,
    pub last_run_summary: Option<String>,
}