//! Run 对象定义

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Run 状态
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RunStatus {
    /// 待启动
    Pending,
    /// 执行中
    Running,
    /// 暂停（等待用户确认）- Phase 2
    #[serde(rename = "awaiting_approval")]
    AwaitingApproval,
    /// 暂停
    Paused,
    /// 已完成
    Completed,
    /// 执行失败
    Failed,
}

/// Run - Task 的一次实际执行实例（运行边界和文件组织单元）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Run {
    /// 唯一标识符
    pub id: String,
    /// 所属 Task ID
    pub task_id: String,
    /// 执行 Agent ID
    pub agent_id: String,
    /// 本次运行的输入参数
    #[serde(default)]
    pub inputs: serde_json::Value,
    /// 工作目录配置
    pub workspace: RunWorkspace,
    /// 运行状态
    pub status: RunStatus,
    /// 执行统计
    #[serde(default)]
    pub stats: RunStats,
    /// 当前执行的 Step ID
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_step_id: Option<String>,
    /// 元数据
    #[serde(default)]
    pub metadata: RunMetadata,
}

/// Run 工作目录配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunWorkspace {
    /// 根目录
    pub root: String,
    /// TODO 文件路径
    #[serde(default = "default_todo_file")]
    pub todo_file: String,
    /// Steps 目录
    #[serde(default = "default_steps_dir")]
    pub steps_dir: String,
    /// Calls 目录
    #[serde(default = "default_calls_dir")]
    pub calls_dir: String,
    /// Artifacts 目录
    #[serde(default = "default_artifacts_dir")]
    pub artifacts_dir: String,
    /// Outputs 目录
    #[serde(default = "default_outputs_dir")]
    pub outputs_dir: String,
    /// Trace 文件
    #[serde(default = "default_trace_file")]
    pub trace_file: String,
}

fn default_todo_file() -> String { "TODO.md".to_string() }
fn default_steps_dir() -> String { "steps/".to_string() }
fn default_calls_dir() -> String { "calls/".to_string() }
fn default_artifacts_dir() -> String { "artifacts/".to_string() }
fn default_outputs_dir() -> String { "outputs/".to_string() }
fn default_trace_file() -> String { "trace.jsonl".to_string() }

impl Default for RunWorkspace {
    fn default() -> Self {
        Self {
            root: String::new(),
            todo_file: default_todo_file(),
            steps_dir: default_steps_dir(),
            calls_dir: default_calls_dir(),
            artifacts_dir: default_artifacts_dir(),
            outputs_dir: default_outputs_dir(),
            trace_file: default_trace_file(),
        }
    }
}

/// Run 执行统计
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RunStats {
    /// 开始时间
    #[serde(skip_serializing_if = "Option::is_none")]
    pub started_at: Option<DateTime<Utc>>,
    /// 完成时间
    #[serde(skip_serializing_if = "Option::is_none")]
    pub completed_at: Option<DateTime<Utc>>,
    /// 执行时长（秒）
    #[serde(default)]
    pub duration_seconds: u64,
    /// 总迭代次数
    #[serde(default)]
    pub total_iters: u32,
    /// 总步骤数
    #[serde(default)]
    pub total_steps: u32,
    /// 已完成步骤数
    #[serde(default)]
    pub completed_steps: u32,
    /// ToolCall 总数
    #[serde(default)]
    pub total_tool_calls: u32,
    /// ModelCall 总数
    #[serde(default)]
    pub total_model_calls: u32,
    /// Artifact 总数
    #[serde(default)]
    pub total_artifacts: u32,
}

/// Run 元数据
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RunMetadata {
    /// 创建时间
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created_at: Option<DateTime<Utc>>,
    /// 重试次数
    #[serde(default)]
    pub retry_count: u32,
    /// 父 Run ID（用于重试或子 Agent 场景）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_run_id: Option<String>,
}

impl Run {
    /// 创建新的 Run
    pub fn new(id: impl Into<String>, task_id: impl Into<String>, agent_id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            task_id: task_id.into(),
            agent_id: agent_id.into(),
            inputs: serde_json::Value::Null,
            workspace: RunWorkspace::default(),
            status: RunStatus::Pending,
            stats: RunStats::default(),
            current_step_id: None,
            metadata: RunMetadata {
                created_at: Some(Utc::now()),
                ..Default::default()
            },
        }
    }
}