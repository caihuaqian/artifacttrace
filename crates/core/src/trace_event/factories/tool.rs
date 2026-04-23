//! ToolCall event factory methods

use super::super::super::{DpmlDataRef, DpmlHead, DpmlTail, SideEffect, TraceEvent, TraceEventType};

impl TraceEvent {
    /// 创建 ToolCall 开始事件
    pub fn tool_call_started(
        run_id: impl Into<String>,
        agent_id: impl Into<String>,
        tool_call_id: impl Into<String>,
        tool_name: impl Into<String>,
        arguments: &serde_json::Value,
    ) -> Self {
        let tail = DpmlTail::tool(tool_name)
            .add_config("arguments", arguments.clone());

        Self::new(TraceEventType::ToolCallStarted, run_id, agent_id)
            .with_tool_call_id(tool_call_id)
            .with_tail(tail)
    }

    /// 创建 ToolCall 完成事件
    pub fn tool_call_completed(
        run_id: impl Into<String>,
        agent_id: impl Into<String>,
        tool_call_id: impl Into<String>,
        tool_name: impl Into<String>,
        _inputs: Vec<DpmlDataRef>,
        outputs: Vec<DpmlDataRef>,
        side_effects: Vec<SideEffect>,
        duration_ms: u64,
    ) -> Self {
        let tool_call_id = tool_call_id.into();
        let tail = DpmlTail::tool(tool_name)
            .add_config("arguments", serde_json::json!({}));

        let head = DpmlHead::success()
            .add_output(DpmlDataRef::tool_output(&tool_call_id))
            .with_duration(duration_ms);

        // Add all outputs and side effects
        let head = outputs.iter().fold(head, |h, o| h.add_output(o.clone()));
        let head = side_effects.iter().fold(head, |h, e| h.add_side_effect(e.clone()));

        Self::new(TraceEventType::ToolCallCompleted, run_id, agent_id)
            .with_tool_call_id(&tool_call_id)
            .with_tail(tail)
            .with_head(head)
    }

    /// 创建 ToolCall 失败事件
    pub fn tool_call_failed(
        run_id: impl Into<String>,
        agent_id: impl Into<String>,
        tool_call_id: impl Into<String>,
        tool_name: impl Into<String>,
        error: impl Into<String>,
    ) -> Self {
        let tail = DpmlTail::tool(tool_name);
        let head = DpmlHead::failed(error);

        Self::new(TraceEventType::ToolCallFailed, run_id, agent_id)
            .with_tool_call_id(tool_call_id)
            .with_tail(tail)
            .with_head(head)
    }
}