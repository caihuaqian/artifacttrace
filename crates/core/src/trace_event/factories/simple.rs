//! Simplified Tool event factory methods (for WebSocket)

use chrono::Utc;
use super::super::super::{DpmlTail, DpmlHead, TraceEvent, TraceEventType};

impl TraceEvent {
    /// 创建 Tool 开始事件（简化版，用于 WebSocket）
    pub fn tool_started_simple(
        run_id: impl Into<String>,
        tool_name: impl Into<String>,
        arguments: serde_json::Value,
    ) -> Self {
        Self {
            event_id: uuid::Uuid::new_v4().to_string(),
            event_type: TraceEventType::ToolCallStarted,
            timestamp: Utc::now().timestamp_millis(),
            run_id: run_id.into(),
            step_id: None,
            agent_id: None,
            task_id: None,
            content: None,
            tool_calls: None,
            tail: Some(DpmlTail::tool(tool_name).add_config("arguments", arguments)),
            head: None,
            properties: None,
            parent_event_id: None,
            tool_call_id: None,
            model_call_id: None,
            background_tool_id: None,
        }
    }

    /// 创建 Tool 开始事件（带 agent_id 和 task_id）
    pub fn tool_started_with_context(
        run_id: impl Into<String>,
        agent_id: impl Into<String>,
        task_id: impl Into<String>,
        tool_name: impl Into<String>,
        arguments: serde_json::Value,
    ) -> Self {
        Self {
            event_id: uuid::Uuid::new_v4().to_string(),
            event_type: TraceEventType::ToolCallStarted,
            timestamp: Utc::now().timestamp_millis(),
            run_id: run_id.into(),
            step_id: None,
            agent_id: Some(agent_id.into()),
            task_id: Some(task_id.into()),
            content: None,
            tool_calls: None,
            tail: Some(DpmlTail::tool(tool_name).add_config("arguments", arguments)),
            head: None,
            properties: None,
            parent_event_id: None,
            tool_call_id: None,
            model_call_id: None,
            background_tool_id: None,
        }
    }

    /// 创建 Tool 完成事件（简化版，用于 WebSocket）
    pub fn tool_completed_simple(
        run_id: impl Into<String>,
        tool_name: impl Into<String>,
        result: impl Into<String>,
    ) -> Self {
        Self {
            event_id: uuid::Uuid::new_v4().to_string(),
            event_type: TraceEventType::ToolCallCompleted,
            timestamp: Utc::now().timestamp_millis(),
            run_id: run_id.into(),
            step_id: None,
            agent_id: None,
            task_id: None,
            content: Some(result.into()),
            tool_calls: None,
            tail: Some(DpmlTail::tool(tool_name)),
            head: Some(DpmlHead::success()),
            properties: None,
            parent_event_id: None,
            tool_call_id: None,
            model_call_id: None,
            background_tool_id: None,
        }
    }

    /// 创建 Tool 完成事件（带 agent_id 和 task_id）
    pub fn tool_completed_with_context(
        run_id: impl Into<String>,
        agent_id: impl Into<String>,
        task_id: impl Into<String>,
        tool_name: impl Into<String>,
        result: impl Into<String>,
    ) -> Self {
        Self {
            event_id: uuid::Uuid::new_v4().to_string(),
            event_type: TraceEventType::ToolCallCompleted,
            timestamp: Utc::now().timestamp_millis(),
            run_id: run_id.into(),
            step_id: None,
            agent_id: Some(agent_id.into()),
            task_id: Some(task_id.into()),
            content: Some(result.into()),
            tool_calls: None,
            tail: Some(DpmlTail::tool(tool_name)),
            head: Some(DpmlHead::success()),
            properties: None,
            parent_event_id: None,
            tool_call_id: None,
            model_call_id: None,
            background_tool_id: None,
        }
    }

    /// 创建 Tool 失败事件（简化版，用于 WebSocket）
    pub fn tool_failed_simple(
        run_id: impl Into<String>,
        tool_name: impl Into<String>,
        error: impl Into<String>,
    ) -> Self {
        Self {
            event_id: uuid::Uuid::new_v4().to_string(),
            event_type: TraceEventType::ToolCallFailed,
            timestamp: Utc::now().timestamp_millis(),
            run_id: run_id.into(),
            step_id: None,
            agent_id: None,
            task_id: None,
            content: None,
            tool_calls: None,
            tail: Some(DpmlTail::tool(tool_name)),
            head: Some(DpmlHead::failed(error)),
            properties: None,
            parent_event_id: None,
            tool_call_id: None,
            model_call_id: None,
            background_tool_id: None,
        }
    }

    /// 创建 Tool 失败事件（带 agent_id 和 task_id）
    pub fn tool_failed_with_context(
        run_id: impl Into<String>,
        agent_id: impl Into<String>,
        task_id: impl Into<String>,
        tool_name: impl Into<String>,
        error: impl Into<String>,
    ) -> Self {
        Self {
            event_id: uuid::Uuid::new_v4().to_string(),
            event_type: TraceEventType::ToolCallFailed,
            timestamp: Utc::now().timestamp_millis(),
            run_id: run_id.into(),
            step_id: None,
            agent_id: Some(agent_id.into()),
            task_id: Some(task_id.into()),
            content: None,
            tool_calls: None,
            tail: Some(DpmlTail::tool(tool_name)),
            head: Some(DpmlHead::failed(error)),
            properties: None,
            parent_event_id: None,
            tool_call_id: None,
            model_call_id: None,
            background_tool_id: None,
        }
    }
}