//! Tool output chunk event factory method

use chrono::Utc;
use super::super::super::{TraceEvent, TraceEventType};

impl TraceEvent {
    /// 创建 Tool 输出片段事件（不持久化，实时推送）
    /// 用于实时推送工具执行过程中的 stdout/stderr/progress 等
    pub fn tool_output_chunk(
        run_id: impl Into<String>,
        agent_id: impl Into<String>,
        task_id: impl Into<String>,
        tool_call_id: impl Into<String>,
        tool_name: impl Into<String>,
        stream: impl Into<String>,  // "stdout", "stderr", "progress", "log" 等
        data: impl Into<String>,
    ) -> Self {
        let tool_call_id_str = tool_call_id.into();
        Self {
            event_id: uuid::Uuid::new_v4().to_string(),
            event_type: TraceEventType::ToolOutputChunk,
            timestamp: Utc::now().timestamp_millis(),
            run_id: run_id.into(),
            step_id: None,
            agent_id: Some(agent_id.into()),
            task_id: Some(task_id.into()),
            content: Some(serde_json::json!({
                "tool_name": tool_name.into(),
                "stream": stream.into(),
                "data": data.into(),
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
}