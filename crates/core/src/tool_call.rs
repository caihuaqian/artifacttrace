//! ToolCall 对象定义

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

// ============================================================================
// Execution Mode
// ============================================================================

/// Execution mode - distinguishes sync vs background.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExecutionMode {
    /// Synchronous execution - wait for result, tied to Run lifecycle.
    Sync,
    /// Background execution - async streaming, independent lifecycle.
    Background,
}

// ============================================================================
// Tool Type
// ============================================================================

/// 工具类型
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum ToolType {
    /// 执行 CLI 命令
    #[serde(rename = "cli.exec")]
    CliExec,
    /// 读取文件
    #[serde(rename = "file.read")]
    FileRead,
    /// 写入文件
    #[serde(rename = "file.write")]
    FileWrite,
    /// 列出目录
    #[serde(rename = "file.list")]
    FileList,
    /// 网页搜索
    #[serde(rename = "browser.search")]
    BrowserSearch,
    /// 打开网页
    #[serde(rename = "browser.open")]
    BrowserOpen,
    /// 网页截图
    #[serde(rename = "browser.screenshot")]
    BrowserScreenshot,
    /// 运行 Skill
    #[serde(rename = "skill.run")]
    SkillRun,
    /// 派生 Agent
    #[serde(rename = "spawn_agent")]
    SpawnAgent,
    /// 自定义工具
    #[serde(untagged)]
    Custom(String),
}

/// ToolCall - 工具调用对象
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCall {
    /// 唯一标识符
    pub id: String,
    /// 所属 Run ID
    pub run_id: String,
    /// 所属迭代轮次（每次 LLM 调用 + 1）
    pub iter: u32,
    /// 执行 Agent ID
    pub agent_id: String,
    /// 工具类型
    pub tool_type: ToolType,
    /// 调用名称
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// 调用描述
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// 输入参数
    #[serde(default)]
    pub inputs: serde_json::Value,
    /// 输入文件列表
    #[serde(default)]
    pub input_files: Vec<String>,
    /// 执行状态
    pub status: ToolCallStatus,
    /// 执行结果
    #[serde(default)]
    pub result: ToolCallResult,
    /// 副作用记录
    #[serde(default)]
    pub side_effects: SideEffects,
    /// 执行元数据
    #[serde(default)]
    pub execution: ToolCallExecution,
    /// 资源消耗
    #[serde(default)]
    pub resources: ToolCallResources,
    /// 元数据
    #[serde(default)]
    pub metadata: ToolCallMetadata,
}

/// ToolCall 状态
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ToolCallStatus {
    Pending,
    Running,
    Completed,
    Failed,
    /// Phase 2: 等待用户审批
    #[serde(rename = "awaiting_approval")]
    AwaitingApproval,
    /// Phase 2: 用户拒绝
    #[serde(rename = "rejected")]
    Rejected,
    Skipped,
    /// Background tool cancelled by user
    Cancelled,
}

/// ToolCall 执行结果
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ToolCallResult {
    /// 是否成功
    #[serde(default)]
    pub success: bool,
    /// 输出数据
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<serde_json::Value>,
    /// 错误信息
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<ToolCallError>,
    /// 输出文件列表
    #[serde(default)]
    pub output_files: Vec<String>,
    /// 输出产物 ID 列表
    #[serde(default)]
    pub output_artifacts: Vec<String>,
}

/// ToolCall 错误
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCallError {
    pub code: String,
    pub message: String,
    #[serde(default)]
    pub details: serde_json::Value,
}

/// 副作用记录
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SideEffects {
    #[serde(default)]
    pub files_read: Vec<String>,
    #[serde(default)]
    pub files_written: Vec<String>,
    #[serde(default)]
    pub files_deleted: Vec<String>,
    #[serde(default)]
    pub agents_spawned: Vec<String>,
    #[serde(default)]
    pub external_calls: Vec<String>,
}

/// ToolCall 执行信息
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ToolCallExecution {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub started_at: Option<DateTime<Utc>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub completed_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub duration_ms: u64,
    #[serde(default)]
    pub retry_count: u32,
}

/// ToolCall 资源消耗
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ToolCallResources {
    #[serde(default)]
    pub cpu_time_ms: u64,
    #[serde(default)]
    pub memory_mb: u64,
    #[serde(default)]
    pub network_requests: u32,
    #[serde(default)]
    pub cost_usd: f64,
}

/// ToolCall 元数据
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ToolCallMetadata {
    #[serde(default = "default_tool_version")]
    pub tool_version: String,
    #[serde(default)]
    pub tool_provider: String,
}

fn default_tool_version() -> String { "1.0.0".to_string() }

impl ToolCall {
    pub fn new(
        id: impl Into<String>,
        run_id: impl Into<String>,
        iter: u32,
        agent_id: impl Into<String>,
        tool_type: ToolType,
    ) -> Self {
        Self {
            id: id.into(),
            run_id: run_id.into(),
            iter,
            agent_id: agent_id.into(),
            tool_type,
            name: None,
            description: None,
            inputs: serde_json::Value::Null,
            input_files: Vec::new(),
            status: ToolCallStatus::Pending,
            result: ToolCallResult::default(),
            side_effects: SideEffects::default(),
            execution: ToolCallExecution::default(),
            resources: ToolCallResources::default(),
            metadata: ToolCallMetadata::default(),
        }
    }
}

// ============================================================================
// ToolCallInfo - Lightweight info for API/events
// ============================================================================

/// Tool call info - lightweight structure for API response and event pushing.
/// Used by both sync ToolCall and background BackgroundTool.
#[derive(Debug, Clone, Serialize)]
pub struct ToolCallInfo {
    /// Tool call ID from LLM request.
    pub tool_call_id: String,
    /// Background tool ID (only for background mode, same as tool_call_id for sync).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_context_id: Option<String>,
    /// Tool name (shell, read_file, write_file, etc).
    pub tool_name: String,
    /// Run ID that started this tool.
    pub run_id: String,
    /// Task ID.
    pub task_id: String,
    /// Agent ID.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    /// Current status.
    pub status: ToolCallStatus,
    /// Execution mode (sync or background).
    pub execution_mode: ExecutionMode,
    /// Start timestamp in UTC milliseconds.
    pub start_time_ms: u64,
    /// Process PID (only for shell background).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    /// Error message (if failed).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Command that was executed (only for shell).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
}

impl ToolCallInfo {
    /// Create for sync execution.
    pub fn sync(
        tool_call_id: String,
        tool_name: String,
        run_id: String,
        task_id: String,
        agent_id: Option<String>,
        start_time_ms: u64,
    ) -> Self {
        Self {
            tool_call_id,
            tool_context_id: None,
            tool_name,
            run_id,
            task_id,
            agent_id,
            status: ToolCallStatus::Running,
            execution_mode: ExecutionMode::Sync,
            start_time_ms,
            pid: None,
            error: None,
            command: None,
        }
    }

    /// Create for background execution.
    pub fn background(
        tool_call_id: String,
        tool_context_id: String,
        tool_name: String,
        run_id: String,
        task_id: String,
        agent_id: Option<String>,
        start_time_ms: u64,
        pid: Option<u32>,
        command: Option<String>,
    ) -> Self {
        Self {
            tool_call_id,
            tool_context_id: Some(tool_context_id),
            tool_name,
            run_id,
            task_id,
            agent_id,
            status: ToolCallStatus::Running,
            execution_mode: ExecutionMode::Background,
            start_time_ms,
            pid,
            error: None,
            command,
        }
    }

    /// Mark as completed.
    pub fn completed(&mut self) {
        self.status = ToolCallStatus::Completed;
    }

    /// Mark as failed.
    pub fn failed(&mut self, error: String) {
        self.status = ToolCallStatus::Failed;
        self.error = Some(error);
    }

    /// Mark as cancelled (only for background).
    pub fn cancelled(&mut self) {
        self.status = ToolCallStatus::Cancelled;
    }

    /// Check if running.
    pub fn is_running(&self) -> bool {
        self.status == ToolCallStatus::Running
    }

    /// Check if background mode.
    pub fn is_background(&self) -> bool {
        self.execution_mode == ExecutionMode::Background
    }
}