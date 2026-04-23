//! Compact event factory methods

use chrono::Utc;
use super::super::super::{DpmlDataRef, DpmlHead, TraceEvent, TraceEventType};

impl TraceEvent {
    /// 创建 Compact 开始事件
    pub fn compact_started(
        compact_id: impl Into<String>,
        task_id: impl Into<String>,
        keep_recent: usize,
    ) -> Self {
        Self {
            event_id: uuid::Uuid::new_v4().to_string(),
            event_type: TraceEventType::CompactStarted,
            timestamp: Utc::now().timestamp_millis(),
            run_id: compact_id.into(),
            step_id: None,
            agent_id: Some("compact".to_string()),
            task_id: Some(task_id.into()),
            content: Some(serde_json::json!({
                "keep_recent": keep_recent,
                "trigger": "manual",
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

    /// 创建 Compact 进度事件（不持久化，只推送）
    pub fn compact_progress(
        compact_id: impl Into<String>,
        task_id: impl Into<String>,
        progress: u8,
        message: Option<&str>,
    ) -> Self {
        Self {
            event_id: uuid::Uuid::new_v4().to_string(),
            event_type: TraceEventType::CompactProgress,
            timestamp: Utc::now().timestamp_millis(),
            run_id: compact_id.into(),
            step_id: None,
            agent_id: Some("compact".to_string()),
            task_id: Some(task_id.into()),
            content: Some(serde_json::json!({
                "progress": progress,
                "message": message,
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

    /// 创建 Compact 完成事件
    pub fn compact_completed(
        compact_id: impl Into<String>,
        task_id: impl Into<String>,
        summary_id: &str,
        compacted_runs: usize,
        saved_tokens: usize,
    ) -> Self {
        let result_json = serde_json::json!({
            "summary_id": summary_id,
            "compacted_runs": compacted_runs,
            "saved_tokens": saved_tokens,
        }).to_string();

        Self {
            event_id: uuid::Uuid::new_v4().to_string(),
            event_type: TraceEventType::CompactCompleted,
            timestamp: Utc::now().timestamp_millis(),
            run_id: compact_id.into(),
            step_id: None,
            agent_id: Some("compact".to_string()),
            task_id: Some(task_id.into()),
            content: None,
            tool_calls: None,
            tail: None,
            head: Some(DpmlHead::success()
                .add_output(DpmlDataRef::text(summary_id).with_content(
                    &result_json,
                    10_000  // 不截断
                ))),
            properties: None,
            parent_event_id: None,
            tool_call_id: None,
            model_call_id: None,
            background_tool_id: None,
        }
    }

    /// 创建 Compact 失败事件
    pub fn compact_failed(
        compact_id: impl Into<String>,
        task_id: impl Into<String>,
        error: impl Into<String>,
    ) -> Self {
        Self {
            event_id: uuid::Uuid::new_v4().to_string(),
            event_type: TraceEventType::CompactFailed,
            timestamp: Utc::now().timestamp_millis(),
            run_id: compact_id.into(),
            step_id: None,
            agent_id: Some("compact".to_string()),
            task_id: Some(task_id.into()),
            content: None,
            tool_calls: None,
            tail: None,
            head: Some(DpmlHead::failed(error)),
            properties: None,
            parent_event_id: None,
            tool_call_id: None,
            model_call_id: None,
            background_tool_id: None,
        }
    }
}