//! ModelCall event factory methods

use super::super::super::{DpmlDataRef, DpmlHead, DpmlTail, TraceEvent, TraceEventType};

impl TraceEvent {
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
}