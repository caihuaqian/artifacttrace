//! Run event factory methods

use chrono::Utc;
use super::super::super::{DpmlHead, TraceEvent, TraceEventType};

impl TraceEvent {
    /// 创建 Run 开始事件
    pub fn run_started(run_id: impl Into<String>, agent_id: impl Into<String>) -> Self {
        Self::new(TraceEventType::RunStarted, run_id, agent_id)
    }

    /// 创建 Run 完成事件
    pub fn run_completed(run_id: impl Into<String>, agent_id: impl Into<String>) -> Self {
        Self::new(TraceEventType::RunCompleted, run_id, agent_id)
    }

    /// 创建 Run 失败事件
    pub fn run_failed(run_id: impl Into<String>, agent_id: impl Into<String>, error: impl Into<String>) -> Self {
        let head = DpmlHead::failed(error);
        Self::new(TraceEventType::RunFailed, run_id, agent_id)
            .with_head(head)
    }

    /// 创建 Run 入队事件（不持久化，只推送）
    pub fn run_queued(
        queue_id: impl Into<String>,
        task_id: impl Into<String>,
        agent_id: impl Into<String>,
        prompt_summary: impl Into<String>,
    ) -> Self {
        Self {
            event_id: uuid::Uuid::new_v4().to_string(),
            event_type: TraceEventType::RunQueued,
            timestamp: Utc::now().timestamp_millis(),
            run_id: queue_id.into(), // 复用 run_id 字段存储 queue_id
            step_id: None,
            agent_id: Some(agent_id.into()),
            task_id: Some(task_id.into()),
            content: Some(prompt_summary.into()),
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

    /// 创建 Run 出队事件（不持久化，只推送）
    /// content 包含 queue_id，请求参数通过 extra 字段传递
    pub fn run_dequeued(
        queue_id: impl Into<String>,
        run_id: impl Into<String>,
        task_id: impl Into<String>,
        agent_id: impl Into<String>,
    ) -> Self {
        Self {
            event_id: uuid::Uuid::new_v4().to_string(),
            event_type: TraceEventType::RunDequeued,
            timestamp: Utc::now().timestamp_millis(),
            run_id: run_id.into(),
            step_id: None,
            agent_id: Some(agent_id.into()),
            task_id: Some(task_id.into()),
            content: Some(queue_id.into()), // 复用 content 存储被出队的 queue_id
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

    /// 创建 Run 出队事件（带请求参数，用于自动启动下一个 run）
    /// request_json 是 RunsStartParams 的 JSON 字符串
    pub fn run_dequeued_with_request(
        queue_id: impl Into<String>,
        task_id: impl Into<String>,
        agent_id: impl Into<String>,
        request_json: &str,
    ) -> Self {
        Self {
            event_id: uuid::Uuid::new_v4().to_string(),
            event_type: TraceEventType::RunDequeued,
            timestamp: Utc::now().timestamp_millis(),
            run_id: queue_id.into(), // 复用 run_id 存储 queue_id
            step_id: None,
            agent_id: Some(agent_id.into()),
            task_id: Some(task_id.into()),
            content: Some(request_json.to_string()), // 存储完整的请求参数 JSON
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