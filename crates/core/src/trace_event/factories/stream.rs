//! Stream chunk event factory methods (for real-time display)

use chrono::Utc;
use super::super::super::{TraceEvent, TraceEventType};

impl TraceEvent {
    /// 创建 ModelCall 流式 chunk 事件（不持久化，只推送）
    pub fn model_call_chunk(run_id: impl Into<String>, content: impl Into<String>) -> Self {
        Self {
            event_id: uuid::Uuid::new_v4().to_string(),
            event_type: TraceEventType::ModelCallChunk,
            timestamp: Utc::now().timestamp_millis(),
            run_id: run_id.into(),
            step_id: None,
            agent_id: None,
            task_id: None,
            content: Some(content.into()),
            tool_calls: None,
            tail: None,
            head: None,
            properties: None,
            parent_event_id: None,
            tool_call_id: None,
            model_call_id: None,
            background_tool_id: None,
        }
    }

    /// 创建 ModelCall 流式 chunk 事件（带 agent_id 和 task_id）
    pub fn model_call_chunk_with_context(
        run_id: impl Into<String>,
        agent_id: impl Into<String>,
        task_id: impl Into<String>,
        content: impl Into<String>,
    ) -> Self {
        Self {
            event_id: uuid::Uuid::new_v4().to_string(),
            event_type: TraceEventType::ModelCallChunk,
            timestamp: Utc::now().timestamp_millis(),
            run_id: run_id.into(),
            step_id: None,
            agent_id: Some(agent_id.into()),
            task_id: Some(task_id.into()),
            content: Some(content.into()),
            tool_calls: None,
            tail: None,
            head: None,
            properties: None,
            parent_event_id: None,
            tool_call_id: None,
            model_call_id: None,
            background_tool_id: None,
        }
    }

    /// 创建 ToolCall 流式 chunk 事件（不持久化，只推送）
    /// 用于实时显示 tool call 参数的接收进度
    pub fn tool_call_chunk(
        run_id: impl Into<String>,
        tool_call_id: impl Into<String>,
        tool_name: impl Into<String>,
        arguments_delta: impl Into<String>,
        arguments_length: usize,
    ) -> Self {
        let tool_call_id_str = tool_call_id.into();
        Self {
            event_id: uuid::Uuid::new_v4().to_string(),
            event_type: TraceEventType::ToolCallChunk,
            timestamp: Utc::now().timestamp_millis(),
            run_id: run_id.into(),
            step_id: None,
            agent_id: None,
            task_id: None,
            content: Some(serde_json::json!({
                "tool_call_id": tool_call_id_str.clone(),
                "tool_name": tool_name.into(),
                "arguments_delta": arguments_delta.into(),
                "arguments_length": arguments_length,
            }).to_string()),
            tool_calls: None,
            tail: None,
            head: None,
            properties: None,
            parent_event_id: None,
            tool_call_id: Some(tool_call_id_str),
            model_call_id: None,
            background_tool_id: None,
        }
    }

    /// 创建文件变化事件（不持久化，用于前端刷新）
    pub fn file_changed(task_id: &str, path: &str, change_type: &str) -> Self {
        Self {
            event_id: uuid::Uuid::new_v4().to_string(),
            event_type: TraceEventType::FileChanged,
            timestamp: Utc::now().timestamp_millis(),
            run_id: String::new(),
            step_id: None,
            agent_id: None,
            task_id: Some(task_id.to_string()),
            content: Some(serde_json::json!({
                "path": path,
                "change_type": change_type,
            }).to_string()),
            tool_calls: None,
            tail: None,
            head: None,
            properties: None,
            parent_event_id: None,
            tool_call_id: None,
            model_call_id: None,
            background_tool_id: None,
        }
    }
}