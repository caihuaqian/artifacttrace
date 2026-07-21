//! External Agent Session event factory methods
//!
//! session_initialized / session_destroyed events

use chrono::Utc;
use super::super::{DpmlTail, TraceEvent, TraceEventType, AlgorithmRef};

impl TraceEvent {
    /// 创建 session_initialized 事件（外部智能体加入群聊）
    ///
    /// 表示一个外部智能体成功初始化会话，加入群聊协作。
    pub fn session_initialized(
        run_id: impl Into<String>,
        agent_id: impl Into<String>,
        session_id: impl Into<String>,
        template_id: impl Into<String>,
    ) -> Self {
        let session_id = session_id.into();
        let template_id = template_id.into();

        Self {
            event_id: uuid::Uuid::new_v4().to_string(),
            event_type: TraceEventType::SessionInitialized,
            timestamp: Utc::now().timestamp_millis(),
            run_id: run_id.into(),
            step_id: None,
            agent_id: Some(agent_id.into()),
            task_id: None,
            content: Some(serde_json::json!({
                "session_id": session_id.clone(),
                "template_id": template_id.clone(),
            }).to_string()),
            tool_calls: None,
            tail: Some(DpmlTail::new(AlgorithmRef::external_call(template_id.clone()))
                .add_config("session_id", serde_json::json!(session_id))),
            head: None,
            properties: None,
            parent_event_id: None,
            tool_call_id: None,
            model_call_id: None,
            tool_context_id: None,
        }
    }

    /// 创建带 task_id 的 session_initialized 事件
    pub fn session_initialized_with_task(
        run_id: impl Into<String>,
        agent_id: impl Into<String>,
        task_id: impl Into<String>,
        session_id: impl Into<String>,
        template_id: impl Into<String>,
    ) -> Self {
        Self::session_initialized(run_id, agent_id, session_id, template_id)
            .with_task_id(task_id)
    }

    /// 创建 session_destroyed 事件（外部智能体退出群聊）
    ///
    /// 表示一个外部智能体会话结束。
    pub fn session_destroyed(
        agent_id: impl Into<String>,
        session_id: impl Into<String>,
    ) -> Self {
        let agent_id_str = agent_id.into();
        let session_id_str = session_id.into();

        Self {
            event_id: uuid::Uuid::new_v4().to_string(),
            event_type: TraceEventType::SessionDestroyed,
            timestamp: Utc::now().timestamp_millis(),
            run_id: String::new(),
            step_id: None,
            agent_id: Some(agent_id_str.clone()),
            task_id: None,
            content: Some(serde_json::json!({
                "session_id": session_id_str.clone(),
            }).to_string()),
            tool_calls: None,
            tail: Some(DpmlTail::new(AlgorithmRef::external_call(agent_id_str))
                .add_config("session_id", serde_json::json!(session_id_str))),
            head: None,
            properties: None,
            parent_event_id: None,
            tool_call_id: None,
            model_call_id: None,
            tool_context_id: None,
        }
    }
}