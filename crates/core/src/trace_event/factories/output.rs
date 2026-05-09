//! Tool output chunk event factory method

use chrono::Utc;
use super::super::super::{TraceEvent, TraceEventType, DpmlTail};

impl TraceEvent {
    /// 创建 External Agent 输出片段事件（不持久化，实时推送）
    /// 用于实时推送外部智能体执行过程中的 stdout/stderr 输出
    pub fn external_call_output_chunk(
        run_id: impl Into<String>,
        agent_id: impl Into<String>,
        task_id: impl Into<String>,
        call_id: impl Into<String>,
        content: impl Into<String>,
        content_type: impl Into<String>,  // "text" 或 "error"
    ) -> Self {
        Self {
            event_id: uuid::Uuid::new_v4().to_string(),
            event_type: TraceEventType::ExternalCallOutputChunk,
            timestamp: Utc::now().timestamp_millis(),
            run_id: run_id.into(),
            step_id: None,
            agent_id: Some(agent_id.into()),
            task_id: Some(task_id.into()),
            content: Some(serde_json::json!({
                "call_id": call_id.into(),
                "content": content.into(),
                "content_type": content_type.into(),  // "text" | "error"
            }).to_string()),
            tool_calls: None,
            tail: None,
            head: None,
            properties: None,
            parent_event_id: None,
            tool_call_id: None,
            model_call_id: None,
            tool_context_id: None,
        }
    }

    /// 创建 Tool 输出片段事件（不持久化，实时推送）
    /// 用于实时推送工具执行过程中的 stdout/stderr/progress 等
    pub fn tool_output_chunk(
        run_id: impl Into<String>,
        agent_id: impl Into<String>,
        task_id: impl Into<String>,
        tool_call_id: impl Into<String>,
        tool_context_id: Option<String>,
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
            tool_context_id,
        }
    }

    /// 创建 ToolContext Started 事件（持久化到 trace.background.jsonl）
    /// 当工具切换到后台模式时发送
    pub fn tool_context_started(
        run_id: impl Into<String>,
        agent_id: impl Into<String>,
        task_id: impl Into<String>,
        tool_call_id: impl Into<String>,
        tool_context_id: impl Into<String>,
        tool_name: impl Into<String>,
        arguments: serde_json::Value,
    ) -> Self {
        let tool_call_id_str = tool_call_id.into();
        let tool_context_id_str = tool_context_id.into();
        let tail = DpmlTail::tool(tool_name)
            .add_config("arguments", arguments);

        Self {
            event_id: uuid::Uuid::new_v4().to_string(),
            event_type: TraceEventType::ToolContextStarted,
            timestamp: Utc::now().timestamp_millis(),
            run_id: run_id.into(),
            step_id: None,
            agent_id: Some(agent_id.into()),
            task_id: Some(task_id.into()),
            content: None,
            tool_calls: None,
            tail: Some(tail),
            head: None,
            properties: None,
            parent_event_id: None,
            tool_call_id: Some(tool_call_id_str),
            model_call_id: None,
            tool_context_id: Some(tool_context_id_str),
        }
    }

    /// 创建 ToolContext Cancelled 事件（持久化到 trace.background.jsonl）
    /// 当后台工具被取消时发送
    pub fn tool_context_cancelled(
        run_id: impl Into<String>,
        agent_id: impl Into<String>,
        task_id: impl Into<String>,
        tool_call_id: impl Into<String>,
        tool_context_id: impl Into<String>,
        tool_name: impl Into<String>,
        duration_ms: u64,
    ) -> Self {
        use super::super::super::DpmlHead;

        let tool_call_id_str = tool_call_id.into();
        let tool_context_id_str = tool_context_id.into();
        let tail = DpmlTail::tool(tool_name);
        let head = DpmlHead::cancelled().with_duration(duration_ms);

        Self {
            event_id: uuid::Uuid::new_v4().to_string(),
            event_type: TraceEventType::ToolContextCancelled,
            timestamp: Utc::now().timestamp_millis(),
            run_id: run_id.into(),
            step_id: None,
            agent_id: Some(agent_id.into()),
            task_id: Some(task_id.into()),
            content: None,
            tool_calls: None,
            tail: Some(tail),
            head: Some(head),
            properties: None,
            parent_event_id: None,
            tool_call_id: Some(tool_call_id_str),
            model_call_id: None,
            tool_context_id: Some(tool_context_id_str),
        }
    }

    /// 创建 ToolContext Completed 事件（持久化到 trace.background.jsonl）
    /// 当后台工具正常完成时发送
    pub fn tool_context_completed(
        run_id: impl Into<String>,
        agent_id: impl Into<String>,
        task_id: impl Into<String>,
        tool_call_id: impl Into<String>,
        tool_context_id: impl Into<String>,
        tool_name: impl Into<String>,
        result: serde_json::Value,
        duration_ms: u64,
    ) -> Self {
        use super::super::super::DpmlHead;
        use super::super::super::DpmlDataRef;

        let tool_call_id_str = tool_call_id.into();
        let tool_context_id_str = tool_context_id.into();
        let tail = DpmlTail::tool(tool_name);
        let head = DpmlHead::success().with_duration(duration_ms)
            .add_output(DpmlDataRef::tool_output(
                &serde_json::to_string(&result).unwrap_or_default()
            ));

        Self {
            event_id: uuid::Uuid::new_v4().to_string(),
            event_type: TraceEventType::ToolContextCompleted,
            timestamp: Utc::now().timestamp_millis(),
            run_id: run_id.into(),
            step_id: None,
            agent_id: Some(agent_id.into()),
            task_id: Some(task_id.into()),
            content: None,
            tool_calls: None,
            tail: Some(tail),
            head: Some(head),
            properties: None,
            parent_event_id: None,
            tool_call_id: Some(tool_call_id_str),
            model_call_id: None,
            tool_context_id: Some(tool_context_id_str),
        }
    }

    /// 创建 ToolContext Failed 事件（持久化到 trace.background.jsonl）
    /// 当后台工具失败时发送
    pub fn tool_context_failed(
        run_id: impl Into<String>,
        agent_id: impl Into<String>,
        task_id: impl Into<String>,
        tool_call_id: impl Into<String>,
        tool_context_id: impl Into<String>,
        tool_name: impl Into<String>,
        error: impl Into<String>,
        duration_ms: u64,
    ) -> Self {
        use super::super::super::DpmlHead;

        let tool_call_id_str = tool_call_id.into();
        let tool_context_id_str = tool_context_id.into();
        let tail = DpmlTail::tool(tool_name);
        let head = DpmlHead::failed(error.into()).with_duration(duration_ms);

        Self {
            event_id: uuid::Uuid::new_v4().to_string(),
            event_type: TraceEventType::ToolContextFailed,
            timestamp: Utc::now().timestamp_millis(),
            run_id: run_id.into(),
            step_id: None,
            agent_id: Some(agent_id.into()),
            task_id: Some(task_id.into()),
            content: None,
            tool_calls: None,
            tail: Some(tail),
            head: Some(head),
            properties: None,
            parent_event_id: None,
            tool_call_id: Some(tool_call_id_str),
            model_call_id: None,
            tool_context_id: Some(tool_context_id_str),
        }
    }
}