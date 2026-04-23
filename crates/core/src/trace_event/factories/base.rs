//! Base TraceEvent constructors and builder methods

use chrono::Utc;
use super::super::{DpmlHead, DpmlProperties, DpmlTail, TraceEvent, TraceEventType};

impl TraceEvent {
    /// 创建新的 TraceEvent
    pub fn new(event_type: TraceEventType, run_id: impl Into<String>, agent_id: impl Into<String>) -> Self {
        Self {
            event_id: uuid::Uuid::new_v4().to_string(),
            event_type,
            timestamp: Utc::now().timestamp_millis(),
            run_id: run_id.into(),
            step_id: None,
            agent_id: Some(agent_id.into()),
            task_id: None,
            content: None,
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

    /// 设置 Step ID
    pub fn with_step(mut self, step_id: impl Into<String>) -> Self {
        self.step_id = Some(step_id.into());
        self
    }

    /// 设置 Task ID
    pub fn with_task_id(mut self, task_id: impl Into<String>) -> Self {
        self.task_id = Some(task_id.into());
        self
    }

    /// 设置 DPML Tail
    pub fn with_tail(mut self, tail: DpmlTail) -> Self {
        self.tail = Some(tail);
        self
    }

    /// 设置 DPML Head
    pub fn with_head(mut self, head: DpmlHead) -> Self {
        self.head = Some(head);
        self
    }

    /// 设置 DPML Properties
    pub fn with_properties(mut self, properties: DpmlProperties) -> Self {
        self.properties = Some(properties);
        self
    }

    /// 设置父事件 ID
    pub fn with_parent(mut self, parent_id: impl Into<String>) -> Self {
        self.parent_event_id = Some(parent_id.into());
        self
    }

    /// 设置 ToolCall ID
    pub fn with_tool_call_id(mut self, id: impl Into<String>) -> Self {
        self.tool_call_id = Some(id.into());
        self
    }

    /// 设置 ModelCall ID
    pub fn with_model_call_id(mut self, id: impl Into<String>) -> Self {
        self.model_call_id = Some(id.into());
        self
    }

    /// 设置 BackgroundTool ID
    pub fn with_background_tool_id(mut self, id: impl Into<String>) -> Self {
        self.background_tool_id = Some(id.into());
        self
    }

    /// 获取 run_id
    pub fn run_id(&self) -> &str {
        &self.run_id
    }
}