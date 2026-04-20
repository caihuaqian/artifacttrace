//! TraceEvent factory methods for creating specific event types

use chrono::Utc;
use super::{DpmlDataRef, DpmlHead, DpmlProperties, DpmlTail, SideEffect, TraceEvent, TraceEventType};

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

    // ========================================================================
    // ToolCall 事件工厂方法
    // ========================================================================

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

    // ========================================================================
    // ModelCall 事件工厂方法
    // ========================================================================

    /// 创建 ModelCall 开始事件
    pub fn model_call_started(
        run_id: impl Into<String>,
        agent_id: impl Into<String>,
        model_call_id: impl Into<String>,
        model_name: impl Into<String>,
        inputs: Vec<DpmlDataRef>,
    ) -> Self {
        let tail = DpmlTail::model(model_name);
        // Add all inputs (files, tool outputs, context)
        let tail = inputs.iter().fold(tail, |t, i| t.add_input(i.clone()));

        Self::new(TraceEventType::ModelCallStarted, run_id, agent_id)
            .with_model_call_id(model_call_id)
            .with_tail(tail)
    }

    /// 创建 ModelCall 完成事件
    pub fn model_call_completed(
        run_id: impl Into<String>,
        agent_id: impl Into<String>,
        model_call_id: impl Into<String>,
        model_name: impl Into<String>,
        response_content: Option<String>,
        token_usage: Option<(u32, u32)>,
        duration_ms: u64,
    ) -> Self {
        // 从 settings 读取 text 响应截断大小，默认 200KB
        let max_content_trunc = crate::config::Settings::global_clone()
            .map(|s| s.trace.text_trunc)
            .unwrap_or(200_000);
        let model_call_id = model_call_id.into();
        let mut head = DpmlHead::success()
            .with_duration(duration_ms);

        // 添加 token 使用量
        if let Some((input, output)) = token_usage {
            head = head.with_token_usage(input, output);
        }

        // Add response output if available
        let head = if let Some(content) = response_content {
            head.add_output(DpmlDataRef::text(&model_call_id).with_content(&content, max_content_trunc))
        } else {
            head
        };

        let tail = DpmlTail::model(model_name);

        Self::new(TraceEventType::ModelCallCompleted, run_id, agent_id)
            .with_model_call_id(&model_call_id)
            .with_tail(tail)
            .with_head(head)
    }

    /// 创建 ModelCall 完成事件（带工具调用）
    pub fn model_call_completed_with_tools(
        run_id: impl Into<String>,
        agent_id: impl Into<String>,
        model_call_id: impl Into<String>,
        model_name: impl Into<String>,
        response_content: Option<String>,
        tool_calls: &[(String, String, serde_json::Value)], // (id, name, arguments)
        token_usage: Option<(u32, u32)>,
        duration_ms: u64,
    ) -> Self {
        // 从 settings 读取 tool 响应截断大小，默认 100KB
        let max_content_trunc = crate::config::Settings::global_clone()
            .map(|s| s.trace.tool_trunc)
            .unwrap_or(100_000);
        let model_call_id = model_call_id.into();
        let mut head = DpmlHead::success()
            .with_duration(duration_ms);

        // 添加 token 使用量
        if let Some((input, output)) = token_usage {
            head = head.with_token_usage(input, output);
        }

        // Add text response if available
        if let Some(content) = &response_content {
            if !content.is_empty() {
                head = head.add_output(DpmlDataRef::text(&model_call_id).with_content(content, max_content_trunc));
            }
        }

        // Add tool call requests as outputs
        for (id, name, arguments) in tool_calls {
            head = head.add_output(DpmlDataRef::tool_call_request(id, name, arguments));
        }

        let tail = DpmlTail::model(model_name);

        Self::new(TraceEventType::ModelCallCompleted, run_id, agent_id)
            .with_model_call_id(&model_call_id)
            .with_tail(tail)
            .with_head(head)
    }

    /// 创建 ModelCall 失败事件
    pub fn model_call_failed(
        run_id: impl Into<String>,
        agent_id: impl Into<String>,
        model_call_id: impl Into<String>,
        model_name: impl Into<String>,
        error: impl Into<String>,
    ) -> Self {
        let tail = DpmlTail::model(model_name);
        let head = DpmlHead::failed(error);

        Self::new(TraceEventType::ModelCallFailed, run_id, agent_id)
            .with_model_call_id(model_call_id)
            .with_tail(tail)
            .with_head(head)
    }

    // ========================================================================
    // Run 事件工厂方法
    // ========================================================================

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
        }
    }

    // ========================================================================
    // 流式事件工厂方法
    // ========================================================================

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
        }
    }

    // ========================================================================
    // 文件变化事件
    // ========================================================================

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
        }
    }

    // ========================================================================
    // 简化版 Tool 事件（用于 WebSocket）
    // ========================================================================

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
        }
    }

    /// 获取 run_id
    pub fn run_id(&self) -> &str {
        &self.run_id
    }

    // ========================================================================
    // Compact 事件工厂方法（特殊 Run）
    // ========================================================================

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
        }
    }
}