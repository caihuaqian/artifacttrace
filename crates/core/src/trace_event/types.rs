//! TraceEvent types - enum definitions

use serde::{Deserialize, Serialize};

/// TraceEvent 类型
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TraceEventType {
    // Run 生命周期
    RunStarted,
    RunCompleted,
    RunFailed,
    RunCancelled,
    RunQueued,
    RunDequeued,

    // 核心执行事件
    ModelCallStarted,
    ModelCallCompleted,
    ModelCallFailed,

    ToolCallStarted,
    ToolCallCompleted,
    ToolCallFailed,

    /// Tool 输出片段（不持久化，实时推送，适用于 shell/http/mcp 等长时工具）
    ToolOutputChunk,

    /// External Agent 输出片段（不持久化，实时推送）
    ExternalCallOutputChunk,

    // 流式事件（不持久化，只推送）
    ModelCallChunk,
    /// Tool call 参数流式接收进度
    ToolCallChunk,

    // 文件变化事件（不持久化，用于前端刷新）
    FileChanged,

    // Compact 事件（特殊 Run）
    CompactStarted,
    CompactProgress,
    CompactCompleted,
    CompactFailed,

    // BackgroundTool 事件（后台工具，独立生命周期）
    /// 后台工具启动（不持久化，实时推送）
    ToolContextStarted,
    /// 后台工具进度更新（不持久化）
    ToolContextProgress,
    /// 后台工具完成（不持久化）
    ToolContextCompleted,
    /// 后台工具失败（不持久化）
    ToolContextFailed,
    /// 后台工具取消（不持久化）
    ToolContextCancelled,

    // External Agent Session 事件
    /// 外部智能体会话初始化（加入群聊）
    SessionInitialized,
    /// 外部智能体会话销毁（退出群聊）
    SessionDestroyed,
}

impl TraceEventType {
    /// 判断是否应该持久化到 trace.jsonl
    pub fn should_persist(&self) -> bool {
        !matches!(self,
            TraceEventType::ModelCallChunk |
            TraceEventType::ToolCallChunk |
            TraceEventType::ToolOutputChunk |  // Tool output 不持久化，实时推送
            TraceEventType::ExternalCallOutputChunk |  // External Agent output 不持久化，实时推送

            TraceEventType::FileChanged |
            TraceEventType::RunQueued |
            TraceEventType::RunDequeued |
            TraceEventType::CompactProgress |  // Progress 不持久化，只推送
            // BackgroundTool 事件不持久化到 trace.jsonl（但 Completed 写入 trace.background.jsonl）
            TraceEventType::ToolContextStarted |
            TraceEventType::ToolContextProgress |
            TraceEventType::ToolContextCompleted |  // Completed 写入单独文件
            TraceEventType::ToolContextFailed |
            TraceEventType::ToolContextCancelled
        )
    }

    /// 判断是否应该持久化到 trace.background.jsonl
    pub fn should_persist_to_background(&self) -> bool {
        matches!(self,
            TraceEventType::ToolContextStarted |
            TraceEventType::ToolContextCompleted |
            TraceEventType::ToolContextFailed |
            TraceEventType::ToolContextCancelled
        )
    }
}

/// 数据类型
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DataType {
    /// 文件
    File,
    /// Artifact 产物
    Artifact,
    /// 文本内容
    Text,
    /// 上下文/状态
    Context,
    /// 环境变量
    Environment,
    /// 工具输出（直接注入 prompt）
    ToolOutput,
    /// 用户输入
    UserInput,
    /// 工具调用请求（LLM 返回的 function call）
    ToolCallRequest,
    /// Agent 委托请求（来自其他 agent）
    AgentRequest,
    /// Agent 执行结果（返回给父 agent）
    AgentResult,
}

/// 引用方式
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RefType {
    /// 直接读取（如 cat、read）
    Read,
    /// 直接写入（如 write、truncate）
    Write,
    /// 追加写入
    Append,
    /// 引用但不读取（如作为路径参数）
    Reference,
    /// 作为 prompt 注入
    PromptInjection,
    /// 作为上下文传递
    ContextPass,
    /// 修改（先读后写）
    Modify,
}

/// 算法类型
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AlgorithmType {
    /// 工具调用
    ToolCall,
    /// 大模型调用
    ModelCall,
    /// 外部调用（如 Claude CLI）
    ExternalCall,
    /// 用户操作
    UserAction,
    /// 系统事件
    SystemEvent,
}

/// 副作用类型
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SideEffectType {
    /// 文件修改
    FileModified,
    /// 文件创建
    FileCreated,
    /// 文件删除
    FileDeleted,
    /// 状态变更
    StateChanged,
    /// 外部系统调用
    ExternalCall,
    /// 子 Agent 派生
    AgentSpawned,
}

/// 执行状态
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionStatus {
    /// 成功
    Success,
    /// 失败
    Failed,
    /// 部分成功
    PartialSuccess,
    /// 需要确认
    AwaitingConfirmation,
    /// 已取消
    Cancelled,
}