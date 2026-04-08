//! WebSocket 消息定义
//!
//! JSON-RPC 风格的消息协议:
//! - 请求: { type: "tasks.list", id: "uuid", payload: {...} }
//! - 响应: { type: "tasks.list", id: "uuid", success: true, payload: {...} }
//! - 事件: { type: "run.started", payload: {...} }  // 无 id，主动推送

use serde::{Deserialize, Serialize};

// ============================================================================
// 消息类型常量
// ============================================================================

/// Task 相关方法
pub const MSG_TASKS_LIST: &str = "tasks.list";
pub const MSG_TASKS_CREATE: &str = "tasks.create";
pub const MSG_TASKS_GET: &str = "tasks.get";
pub const MSG_TASKS_BROWSE: &str = "tasks.browse";
pub const MSG_TASKS_DELETE_FILE: &str = "tasks.delete_file";
pub const MSG_TASKS_SUBSCRIBE: &str = "tasks.subscribe";
pub const MSG_TASKS_UPDATE: &str = "tasks.update";
pub const MSG_TASKS_DELETE: &str = "tasks.delete";
pub const MSG_TASKS_EXPORT_PROMPT: &str = "tasks.export_prompt";

/// Agent 相关方法
pub const MSG_AGENTS_LIST: &str = "agents.list";
pub const MSG_AGENTS_GET: &str = "agents.get";
pub const MSG_AGENTS_CREATE: &str = "agents.create";
pub const MSG_AGENTS_UPDATE: &str = "agents.update";
pub const MSG_AGENTS_DELETE: &str = "agents.delete";
pub const MSG_AGENTS_HISTORY: &str = "agents.history";

/// Settings 相关方法
pub const MSG_SETTINGS_GET: &str = "settings.get";
pub const MSG_SETTINGS_UPDATE: &str = "settings.update";

/// Tools 相关方法
pub const MSG_TOOLS_LIST: &str = "tools.list";

/// Run 相关方法
pub const MSG_RUNS_LIST: &str = "runs.list";
pub const MSG_RUNS_GET: &str = "runs.get";
pub const MSG_RUNS_START: &str = "runs.start";
pub const MSG_RUNS_STOP: &str = "runs.stop";
pub const MSG_RUNS_DELETE: &str = "runs.delete";
pub const MSG_RUNS_HISTORY: &str = "runs.history";
pub const MSG_RUNS_SUBSCRIBE: &str = "runs.subscribe";
pub const MSG_RUNS_UNSUBSCRIBE: &str = "runs.unsubscribe";
pub const MSG_RUNS_TOKEN_STATS: &str = "runs.token_stats";
pub const MSG_RUNS_ESTIMATE: &str = "runs.estimate";
pub const MSG_RUNS_GET_QUEUE: &str = "runs.get_queue";
pub const MSG_RUNS_CANCEL_QUEUED: &str = "runs.cancel_queued";
pub const MSG_RUNS_CLEAR_QUEUE: &str = "runs.clear_queue";

/// History 相关方法
pub const MSG_HISTORY_COMPACT: &str = "history.compact";

/// Trace 相关方法
pub const MSG_TRACE_GET: &str = "trace.get";
pub const MSG_TRACE_GET_RELATIONS: &str = "trace.get_relations";

/// Artifact 相关方法
pub const MSG_ARTIFACTS_LIST: &str = "artifacts.list";
pub const MSG_ARTIFACTS_MARK: &str = "artifacts.mark";
pub const MSG_ARTIFACTS_UNMARK: &str = "artifacts.unmark";
pub const MSG_ARTIFACTS_GLOBAL_LIST: &str = "artifacts.global_list";
pub const MSG_ARTIFACTS_SEARCH: &str = "artifacts.search";
pub const MSG_ARTIFACTS_GET: &str = "artifacts.get";
pub const MSG_ARTIFACTS_TRACE: &str = "artifacts.trace";
pub const MSG_ARTIFACTS_REINDEX: &str = "artifacts.reindex";
pub const MSG_ARTIFACTS_FILTERS: &str = "artifacts.filters";
pub const MSG_ARTIFACTS_INIT_INDEX: &str = "artifacts.init_index";
pub const MSG_ARTIFACTS_INDEX_STATUS: &str = "artifacts.index_status";

/// 系统消息
pub const MSG_HELLO: &str = "hello";
pub const MSG_PING: &str = "ping";
pub const MSG_CONNECTED: &str = "connected";

/// 事件推送类型
pub const EVT_RUN_STARTED: &str = "run.started";
pub const EVT_RUN_COMPLETED: &str = "run.completed";
pub const EVT_RUN_FAILED: &str = "run.failed";
pub const EVT_RUN_STOPPED: &str = "run.stopped";
pub const EVT_RUN_DELETED: &str = "run.deleted";
pub const EVT_STEP_STARTED: &str = "step.started";
pub const EVT_STEP_COMPLETED: &str = "step.completed";
pub const EVT_STEP_FAILED: &str = "step.failed";
pub const EVT_TRACE_EVENT: &str = "trace.event";
pub const EVT_RUN_EVENT: &str = "run.event";
pub const EVT_TASK_HISTORY_STATS_UPDATED: &str = "task.history_stats_updated";
pub const EVT_HISTORY_COMPACTED: &str = "history.compacted";

// ============================================================================
// 错误码常量
// ============================================================================

/// 错误码枚举
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ErrorCode {
    // 通用错误
    #[serde(rename = "INVALID_MESSAGE")]
    InvalidMessage,
    #[serde(rename = "INVALID_PARAMS")]
    InvalidParams,
    #[serde(rename = "METHOD_NOT_FOUND")]
    MethodNotFound,
    #[serde(rename = "INTERNAL_ERROR")]
    InternalError,

    // Task 相关
    #[serde(rename = "TASK_NOT_FOUND")]
    TaskNotFound,
    #[serde(rename = "TASK_ALREADY_EXISTS")]
    TaskAlreadyExists,

    // Agent 相关
    #[serde(rename = "AGENT_NOT_FOUND")]
    AgentNotFound,
    #[serde(rename = "AGENT_ALREADY_EXISTS")]
    AgentAlreadyExists,

    // Run 相关
    #[serde(rename = "RUN_NOT_FOUND")]
    RunNotFound,
    #[serde(rename = "RUN_ALREADY_RUNNING")]
    RunAlreadyRunning,
    #[serde(rename = "RUN_NOT_RUNNING")]
    RunNotRunning,
    #[serde(rename = "QUEUE_ITEM_NOT_FOUND")]
    QueueItemNotFound,

    // Workspace 相关
    #[serde(rename = "WORKSPACE_NOT_INITIALIZED")]
    WorkspaceNotInitialized,
    #[serde(rename = "WORKSPACE_ERROR")]
    WorkspaceError,
}

impl ErrorCode {
    pub fn as_str(&self) -> &'static str {
        match self {
            ErrorCode::InvalidMessage => "INVALID_MESSAGE",
            ErrorCode::InvalidParams => "INVALID_PARAMS",
            ErrorCode::MethodNotFound => "METHOD_NOT_FOUND",
            ErrorCode::InternalError => "INTERNAL_ERROR",
            ErrorCode::TaskNotFound => "TASK_NOT_FOUND",
            ErrorCode::TaskAlreadyExists => "TASK_ALREADY_EXISTS",
            ErrorCode::AgentNotFound => "AGENT_NOT_FOUND",
            ErrorCode::AgentAlreadyExists => "AGENT_ALREADY_EXISTS",
            ErrorCode::RunNotFound => "RUN_NOT_FOUND",
            ErrorCode::RunAlreadyRunning => "RUN_ALREADY_RUNNING",
            ErrorCode::RunNotRunning => "RUN_NOT_RUNNING",
            ErrorCode::QueueItemNotFound => "QUEUE_ITEM_NOT_FOUND",
            ErrorCode::WorkspaceNotInitialized => "WORKSPACE_NOT_INITIALIZED",
            ErrorCode::WorkspaceError => "WORKSPACE_ERROR",
        }
    }
}

// ============================================================================
// 消息结构
// ============================================================================

/// 客户端请求消息
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientMessage {
    /// 消息类型 / 方法名
    #[serde(rename = "type")]
    pub msg_type: String,
    /// 请求 ID，用于匹配响应
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// 参数
    #[serde(default)]
    pub payload: serde_json::Value,
}

impl ClientMessage {
    /// 创建新请求
    pub fn new(msg_type: &str, id: Option<String>, payload: serde_json::Value) -> Self {
        Self {
            msg_type: msg_type.to_string(),
            id,
            payload,
        }
    }

    /// 解析 payload 为具体类型
    pub fn parse_payload<T: DeserializeOwned>(&self) -> Result<T, ErrorCode> {
        serde_json::from_value(self.payload.clone())
            .map_err(|_| ErrorCode::InvalidParams)
    }
}

/// 服务端响应消息
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerMessage {
    /// 消息类型 / 方法名
    #[serde(rename = "type")]
    pub msg_type: String,
    /// 请求 ID（如果是响应）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// 是否成功 (响应才有)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub success: Option<bool>,
    /// 结果数据
    #[serde(skip_serializing_if = "Option::is_none")]
    pub payload: Option<serde_json::Value>,
    /// 错误信息
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<ErrorInfo>,
    /// 时间戳 (毫秒)
    pub timestamp: i64,
}

impl ServerMessage {
    /// 创建成功响应
    pub fn success(msg_type: &str, id: Option<String>, payload: serde_json::Value) -> Self {
        Self {
            msg_type: msg_type.to_string(),
            id,
            success: Some(true),
            payload: Some(payload),
            error: None,
            timestamp: chrono::Utc::now().timestamp_millis(),
        }
    }

    /// 创建成功响应（无 payload）
    pub fn success_empty(msg_type: &str, id: Option<String>) -> Self {
        Self {
            msg_type: msg_type.to_string(),
            id,
            success: Some(true),
            payload: None,
            error: None,
            timestamp: chrono::Utc::now().timestamp_millis(),
        }
    }

    /// 创建错误响应
    pub fn error(msg_type: &str, id: Option<String>, code: ErrorCode, message: &str) -> Self {
        Self {
            msg_type: msg_type.to_string(),
            id,
            success: Some(false),
            payload: None,
            error: Some(ErrorInfo {
                code: code.as_str().to_string(),
                message: message.to_string(),
            }),
            timestamp: chrono::Utc::now().timestamp_millis(),
        }
    }

    /// 创建错误响应 (使用字符串错误码)
    pub fn error_str(msg_type: &str, id: Option<String>, code: &str, message: &str) -> Self {
        Self {
            msg_type: msg_type.to_string(),
            id,
            success: Some(false),
            payload: None,
            error: Some(ErrorInfo {
                code: code.to_string(),
                message: message.to_string(),
            }),
            timestamp: chrono::Utc::now().timestamp_millis(),
        }
    }

    /// 创建事件推送（无请求 ID）
    pub fn event(msg_type: &str, payload: serde_json::Value) -> Self {
        Self {
            msg_type: msg_type.to_string(),
            id: None,
            success: None,
            payload: Some(payload),
            error: None,
            timestamp: chrono::Utc::now().timestamp_millis(),
        }
    }

    /// 创建连接确认消息
    pub fn connected(session_id: &str) -> Self {
        Self {
            msg_type: MSG_CONNECTED.to_string(),
            id: None,
            success: None,
            payload: Some(serde_json::json!({
                "sessionId": session_id,
                "serverVersion": env!("CARGO_PKG_VERSION")
            })),
            error: None,
            timestamp: chrono::Utc::now().timestamp_millis(),
        }
    }

    /// 转换为 JSON 字符串
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(self)
    }
}

/// 错误信息
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErrorInfo {
    /// 错误码
    pub code: String,
    /// 错误消息
    pub message: String,
}

// ============================================================================
// 请求 Payload 类型定义
// ============================================================================

/// tasks.list 参数
#[derive(Debug, Clone, Deserialize)]
pub struct TasksListParams {
    #[serde(default)]
    pub filter: Option<String>,
}

/// tasks.create 参数
#[derive(Debug, Clone, Deserialize)]
pub struct TasksCreateParams {
    pub title: String,
}

/// tasks.update 参数 - 更新任务属性
#[derive(Debug, Clone, Deserialize)]
pub struct TasksUpdateParams {
    pub task_id: String,
    /// 用户标注状态 ("completed" | "in_progress" | null 清除)
    #[serde(default)]
    pub marked_status: Option<String>,
    /// 任务标题（可选，未来扩展）
    #[serde(default)]
    pub title: Option<String>,
}

/// tasks.get 参数
#[derive(Debug, Clone, Deserialize)]
pub struct TasksGetParams {
    pub task_id: String,
}

/// tasks.browse 参数 - 浏览 Task 目录结构
#[derive(Debug, Clone, Deserialize)]
pub struct TasksBrowseParams {
    /// Task ID
    pub task_id: String,
    /// 子路径（相对于 task 目录），默认为空（浏览根目录）
    #[serde(default)]
    pub path: Option<String>,
}

/// tasks.delete_file 参数 - 删除 Task 目录中的文件
#[derive(Debug, Clone, Deserialize)]
pub struct TasksDeleteFileParams {
    /// Task ID
    pub task_id: String,
    /// 文件路径（相对于 task 目录）
    pub path: String,
}

/// tasks.subscribe 参数 - 订阅 Task 下所有 Agent 的事件
#[derive(Debug, Clone, Deserialize)]
pub struct TasksSubscribeParams {
    /// Task ID
    pub task_id: String,
}

/// tasks.export_prompt 参数 - 导出提示词
#[derive(Debug, Clone, Deserialize)]
pub struct TasksExportPromptParams {
    /// Task ID
    pub task_id: String,
    /// Agent ID (用于获取历史)
    pub agent_id: Option<String>,
    /// 当前聚焦的文件路径
    pub focused_file: Option<String>,
    /// 选中的文本
    pub selection: Option<artifacttrace_core::TextSelection>,
    /// 历史消息限制
    #[serde(default = "default_history_limit")]
    pub history_limit: usize,
}

fn default_history_limit() -> usize {
    20
}

/// runs.list 参数
#[derive(Debug, Clone, Deserialize)]
pub struct RunsListParams {
    #[serde(default)]
    pub task_id: Option<String>,
}

/// runs.get 参数
#[derive(Debug, Clone, Deserialize)]
pub struct RunsGetParams {
    pub run_id: String,
}

/// runs.delete 参数 - 删除 Run
#[derive(Debug, Clone, Deserialize)]
pub struct RunsDeleteParams {
    pub run_id: String,
}

/// runs.stop 参数 - 停止 Run
#[derive(Debug, Clone, Deserialize)]
pub struct RunsStopParams {
    pub run_id: String,
}

/// runs.start 参数 - 支持三种模式
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct RunsStartParams {
    /// 启动已有 run（与 task_id/agent_id 二选一）
    #[serde(default)]
    pub run_id: Option<String>,

    /// 创建新 run 的 task_id（与 agent_id 单独使用二选一）
    #[serde(default)]
    pub task_id: Option<String>,

    /// 创建新 run 的 agent_id
    #[serde(default)]
    pub agent_id: Option<String>,

    /// 运行模式: "task" 或 "agent"
    /// - "task": 默认模式，需要 task_id + agent_id
    /// - "agent": agent 模式，只需要 agent_id，working dir 是 agents/{agent_id}
    #[serde(default)]
    pub mode: Option<String>,

    /// 历史消息加载模式 (task 模式下生效)
    /// - "one_on_one": 默认，只加载当前 agent 的对话历史
    /// - "workgroup": 加载整个 task 下所有 agent 的对话历史（群体记忆）
    #[serde(default)]
    pub history_mode: Option<String>,

    /// 创建新 run 时的输入参数
    #[serde(default)]
    pub inputs: Option<serde_json::Value>,

    /// UI 上下文信息（文件焦点、选中文本等）
    #[serde(default)]
    pub context: Option<RunStartContext>,

    // ========== 多智能体调度扩展字段 ==========

    /// 调用发起方
    /// - "user": 用户直接发起
    /// - agent_id: 由某个 agent 发起
    #[serde(default)]
    pub call_from: Option<String>,

    /// 父 run ID（用于委托链路）
    #[serde(default)]
    pub parent_run_id: Option<String>,

    /// 根 run ID（整个任务链的根）
    #[serde(default)]
    pub root_run_id: Option<String>,

    /// 委托深度（0 = 用户直接发起，1 = 协调者委托，2+ = 更深层）
    #[serde(default)]
    pub depth: u32,

    /// run 模式
    /// - "user_reply": 直接回复用户
    /// - "delegate": 委托给子 agent
    /// - "return": 子 agent 返回结果
    #[serde(default)]
    pub run_mode: Option<String>,

    /// 父 agent ID（用于 return run 创建）
    /// 当 run_mode 为 "delegate" 时，记录发起委托的 agent
    #[serde(default)]
    pub parent_agent_id: Option<String>,
}

impl Default for RunsStartParams {
    fn default() -> Self {
        Self {
            run_id: None,
            task_id: None,
            agent_id: None,
            mode: None,
            history_mode: None,
            inputs: None,
            context: None,
            call_from: None,
            parent_run_id: None,
            root_run_id: None,
            depth: 0,
            run_mode: None,
            parent_agent_id: None,
        }
    }
}

// Re-export from core for convenience
pub use artifacttrace_core::{RunStartContext, TextSelection};

/// runs.history 参数 - 获取历史 runs 列表（详情模式）
#[derive(Debug, Clone, Deserialize)]
pub struct RunsHistoryParams {
    /// Task ID（与 agent_id 一起确定一组 runs）
    #[serde(default)]
    pub task_id: Option<String>,
    /// Agent ID
    #[serde(default)]
    pub agent_id: Option<String>,
    /// 偏移量，用于分页（默认 0）
    #[serde(default)]
    pub offset: usize,
    /// 返回数量（默认 20）
    #[serde(default)]
    pub count: Option<usize>,
}

/// trace.get 参数
#[derive(Debug, Clone, Deserialize)]
pub struct TraceGetParams {
    pub run_id: String,
}

/// trace.get_relations 参数 - 获取 data_id 的上下游关系
#[derive(Debug, Clone, Deserialize)]
pub struct TraceGetRelationsParams {
    /// 数据 ID（文件路径、user_message 等）- 查询该数据相关的 runs
    #[serde(default)]
    pub data_id: Option<String>,
    /// Run ID - 查询该 run 相关的数据
    #[serde(default)]
    pub run_id: Option<String>,
    /// 可选的 task_id，用于限定范围
    #[serde(default)]
    pub task_id: Option<String>,
}

/// runs.subscribe 参数 - 订阅指定 runs目录的实时事件
#[derive(Debug, Clone, Deserialize)]
pub struct RunsSubscribeParams {
    /// Task ID（或 agent模式的 "agent:{agent_id}"）
    pub task_id: String,
    /// Agent ID
    pub agent_id: String,
}

/// runs.unsubscribe 参数
#[derive(Debug, Clone, Deserialize)]
pub struct RunsUnsubscribeParams {
    pub task_id: String,
    pub agent_id: String,
}

// ============================================================================
// Agent 请求 Payload 类型
// ============================================================================

/// agents.list 参数
#[derive(Debug, Clone, Deserialize)]
pub struct AgentsListParams {
    #[serde(default)]
    pub filter: Option<String>,
}

/// agents.get 参数
#[derive(Debug, Clone, Deserialize)]
pub struct AgentsGetParams {
    pub agent_id: String,
}

/// agents.create 参数
#[derive(Debug, Clone, Deserialize)]
pub struct AgentsCreateParams {
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub avatar: Option<String>,
    #[serde(default)]
    pub default_model: Option<String>,
    #[serde(default)]
    pub tool_permissions: Option<artifacttrace_core::ToolPermissions>,
}

/// agents.update 参数
#[derive(Debug, Clone, Deserialize)]
pub struct AgentsUpdateParams {
    pub agent_id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub avatar: Option<String>,
    #[serde(default)]
    pub default_model: Option<String>,
    #[serde(default)]
    pub tool_permissions: Option<artifacttrace_core::ToolPermissions>,
}

/// agents.delete 参数
#[derive(Debug, Clone, Deserialize)]
pub struct AgentsDeleteParams {
    pub agent_id: String,
}

/// agents.history 参数 - 获取 Agent 的历史 runs
#[derive(Debug, Clone, Deserialize)]
pub struct AgentsHistoryParams {
    pub agent_id: String,
    /// 可选的 run_id，如果指定则返回该 run 的详细消息
    #[serde(default)]
    pub run_id: Option<String>,
}

// ============================================================================
// Artifact 请求 Payload 类型
// ============================================================================

/// artifacts.list 参数
#[derive(Debug, Clone, Deserialize)]
pub struct ArtifactsListParams {
    pub task_id: String,
}

/// artifacts.mark 参数
#[derive(Debug, Clone, Deserialize)]
pub struct ArtifactsMarkParams {
    pub task_id: String,
    pub path: String,
}

/// artifacts.unmark 参数
#[derive(Debug, Clone, Deserialize)]
pub struct ArtifactsUnmarkParams {
    pub task_id: String,
    pub path: String,
}

/// artifacts.global_list 参数 - 跨 workspace 查询
#[derive(Debug, Clone, Deserialize)]
pub struct ArtifactsGlobalListParams {
    /// 筛选 task_id
    #[serde(default)]
    pub task_id: Option<String>,
    /// 筛选扩展名
    #[serde(default)]
    pub ext: Option<String>,
    /// 筛选角色
    #[serde(default)]
    pub role: Option<String>,
    /// 搜索关键词（名称/路径）
    #[serde(default)]
    pub search: Option<String>,
    /// 分页偏移
    #[serde(default)]
    pub offset: Option<usize>,
    /// 分页数量
    #[serde(default)]
    pub limit: Option<usize>,
}

/// artifacts.search 参数 - 搜索 artifact
#[derive(Debug, Clone, Deserialize)]
pub struct ArtifactsSearchParams {
    /// 搜索关键词
    pub query: String,
    /// 筛选 task_id
    #[serde(default)]
    pub task_id: Option<String>,
    /// 分页偏移
    #[serde(default)]
    pub offset: Option<usize>,
    /// 分页数量
    #[serde(default)]
    pub limit: Option<usize>,
}

/// artifacts.get 参数 - 获取单个 artifact 详情
#[derive(Debug, Clone, Deserialize)]
pub struct ArtifactsGetParams {
    /// Artifact ID
    pub artifact_id: String,
}

/// artifacts.trace 参数 - 获取 artifact 上下游关系
#[derive(Debug, Clone, Deserialize)]
pub struct ArtifactsTraceParams {
    /// Artifact ID
    pub artifact_id: String,
}

/// artifacts.reindex 参数 - 重建索引
#[derive(Debug, Clone, Deserialize)]
pub struct ArtifactsReindexParams {
    /// 是否强制重建（清空现有索引）
    #[serde(default)]
    pub force: Option<bool>,
}

// ============================================================================
// 队列相关参数
// ============================================================================

/// runs.get_queue 参数 - 获取队列状态
#[derive(Debug, Clone, Deserialize)]
pub struct RunsGetQueueParams {
    /// Task ID
    pub task_id: String,
    /// Agent ID（可选，不指定则返回所有 agent 的队列）
    #[serde(default)]
    pub agent_id: Option<String>,
}

/// runs.cancel_queued 参数 - 取消排队中的请求
#[derive(Debug, Clone, Deserialize)]
pub struct RunsCancelQueuedParams {
    /// 队列项 ID
    pub queue_id: String,
}

/// runs.clear_queue 参数 - 清空队列
#[derive(Debug, Clone, Deserialize)]
pub struct RunsClearQueueParams {
    /// Task ID
    pub task_id: String,
    /// Agent ID（可选，不指定则清空所有 agent 的队列）
    #[serde(default)]
    pub agent_id: Option<String>,
}

/// 队列项信息
#[derive(Debug, Clone, Serialize)]
pub struct QueueItemInfo {
    /// 队列项 ID
    pub queue_id: String,
    /// Task ID
    pub task_id: String,
    /// Agent ID
    pub agent_id: String,
    /// 入队时间（Unix 时间戳毫秒）
    pub enqueued_at: i64,
    /// 请求内容摘要
    pub prompt_summary: String,
    /// 调用来源
    pub call_from: Option<String>,
    /// 委托深度
    pub depth: u32,
}

/// Task History Stats 更新事件 payload
#[derive(Debug, Clone, Serialize)]
pub struct TaskHistoryStatsPayload {
    /// Task ID
    pub task_id: String,
    /// History Summary token 数（精确）
    pub history_summary_tokens: usize,
    /// 历史消息 token 数（精确）
    pub history_messages_tokens: usize,
    /// 是否有 Compact Summary
    pub has_summary: bool,
    /// 最近消息数量
    pub recent_messages_count: usize,
}

/// history.compact 参数
#[derive(Debug, Clone, Deserialize)]
pub struct HistoryCompactParams {
    /// 任务 ID
    pub task_id: String,
    /// Agent ID（可选，workgroup 模式需要）
    #[serde(default)]
    pub agent_id: Option<String>,
    /// 保留最近的消息数量
    #[serde(default = "default_keep_recent")]
    pub keep_recent: usize,
}

fn default_keep_recent() -> usize { 5 }

/// history.compact 响应 payload
#[derive(Debug, Clone, Serialize)]
pub struct HistoryCompactResultPayload {
    /// 新生成的 summary ID
    pub summary_id: String,
    /// 被 compact 的 run 数量
    pub compacted_runs: usize,
    /// 原始消息的 token 数
    pub original_tokens: usize,
    /// 摘要的 token 数
    pub summary_tokens: usize,
    /// 节省的 token 数
    pub saved_tokens: usize,
}

// Re-export serde::de::DeserializeOwned for use in ClientMessage::parse_payload
use serde::de::DeserializeOwned;