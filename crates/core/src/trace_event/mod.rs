//! TraceEvent - DPML 语用链接的实例化表示
//!
//! 基于 DPML（Data Pragmatic Markup Language）思想，追踪 Agent 执行过程中
//! 文件、工具调用、大模型调用之间的语用关系。
//!
//! ## 设计原则
//! - Executor 只做两件事：ModelCall 和 ToolCall
//! - 用户输入 = ModelCallStarted 的 tail.inputs[UserInput]
//! - 助手响应 = ModelCallCompleted 的 head.outputs[Text]
//! - Artifact 变更 = ToolCallCompleted 的 head.side_effects
//! - 所有语义信息都在 tail/head 中体现

mod dpml;
mod factories;
mod types;

pub use dpml::*;
pub use types::*;

use serde::{Deserialize, Serialize};

/// 工具调用信息（用于 LlmComplete 事件）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCallInfo {
    pub id: String,
    pub name: String,
    pub arguments: serde_json::Value,
}

/// TraceEvent - DPML 语用链接的实例化表示
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TraceEvent {
    /// 事件唯一标识
    pub event_id: String,
    /// 事件类型
    pub event_type: TraceEventType,
    /// 时间戳（毫秒级 Unix 时间戳）
    pub timestamp: i64,
    /// 所属 Run ID
    pub run_id: String,
    /// 所属 Step ID
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step_id: Option<String>,
    /// 执行者 Agent ID
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    /// 关联的 Task ID (for run_started)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
    /// 简单内容（用于 LlmChunk、LlmComplete 等简单事件）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    /// 工具调用列表（用于 LlmComplete 包含工具调用时）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_calls: Option<Vec<ToolCallInfo>>,
    /// DPML 语用链接 - 尾集（输入侧）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tail: Option<DpmlTail>,
    /// DPML 语用链接 - 头集（输出侧）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub head: Option<DpmlHead>,
    /// DPML 语用链接 - 属性
    #[serde(skip_serializing_if = "Option::is_none")]
    pub properties: Option<DpmlProperties>,
    /// 父事件 ID（用于子 Agent 派生）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_event_id: Option<String>,
    /// 关联的 ToolCall ID
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
    /// 关联的 ModelCall ID
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_call_id: Option<String>,
    /// 关联的 BackgroundTool ID（用于后台工具事件）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_tool_id: Option<String>,
}