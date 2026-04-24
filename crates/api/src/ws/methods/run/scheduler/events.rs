//! Event parsing from executor callbacks.

use artifacttrace_core::{TraceEvent, DpmlHead, DpmlTail, DpmlDataRef, TraceEventType};
use artifacttrace_executor::EventCallback;
use tokio::sync::mpsc::Sender;

/// Create event callback for forwarding events to a channel.
///
/// This pattern is reused in worker.rs and retry.rs.
pub fn create_event_forwarding_callback(
    event_tx: Sender<TraceEvent>,
    run_id: &str,
    agent_id: &str,
    task_id: &str,
) -> EventCallback {
    let run_id_cb = run_id.to_string();
    let agent_id_cb = agent_id.to_string();
    let task_id_cb = task_id.to_string();

    Box::new(move |event_type: &str, data: &str| {
        if let Ok(json) = serde_json::from_str::<serde_json::Value>(data) {
            if let Some(evt) = parse_executor_event(event_type, &json, &run_id_cb, &agent_id_cb, &task_id_cb) {
                let _ = event_tx.try_send(evt);
            }
        }
    })
}

/// 解析 executor 发送的事件
pub fn parse_executor_event(
    event_type: &str,
    json: &serde_json::Value,
    run_id: &str,
    agent_id: &str,
    task_id: &str,
) -> Option<TraceEvent> {
    match event_type {
        "model_call_started" => {
            let step_id = json.get("step_id").and_then(|v| v.as_str());
            let model_call_id = json.get("model_call_id").and_then(|v| v.as_str()).unwrap_or_default();
            let model_name = json.get("model_name").and_then(|v| v.as_str()).unwrap_or_default();

            // 解析 inputs 数组 - executor 发送的是对象数组，尝试直接反序列化为 DpmlDataRef
            let inputs: Vec<DpmlDataRef> = json.get("inputs")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter().filter_map(|i| {
                        // 尝试直接反序列化
                        serde_json::from_value(i.clone()).ok()
                    }).collect()
                })
                .unwrap_or_default();

            let mut evt = TraceEvent::model_call_started(run_id, agent_id, model_call_id, model_name, inputs);
            if let Some(id) = step_id {
                evt = evt.with_step(id);
            }
            Some(evt.with_task_id(task_id))
        }
        "model_call_completed" => {
            let step_id = json.get("step_id").and_then(|v| v.as_str());
            let model_call_id = json.get("model_call_id").and_then(|v| v.as_str()).unwrap_or_default();
            let model_name = json.get("model_name").and_then(|v| v.as_str()).unwrap_or_default();
            let response_content = json.get("content").and_then(|v| v.as_str()).map(|s| s.to_string());
            let response_type = json.get("response_type").and_then(|v| v.as_str()).unwrap_or("text");
            let duration_ms = json.get("duration_ms").and_then(|v| v.as_u64()).unwrap_or(0);

            // 解析 tool_calls（如果存在）
            let tool_calls: Vec<serde_json::Value> = json.get("tool_calls")
                .and_then(|v| v.as_array())
                .map(|arr| arr.clone())
                .unwrap_or_default();

            // 解析 token_usage 对象
            let (input_tokens, output_tokens) = json.get("token_usage")
                .map(|tu| {
                    let input = tu.get("input").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                    let output = tu.get("output").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                    (input, output)
                })
                .unwrap_or((0, 0));

            // Build outputs including tool_call_requests
            let mut head = DpmlHead::success()
                .with_duration(duration_ms)
                .with_token_usage(input_tokens, output_tokens);

            // Add text output if present
            if let Some(ref content) = response_content {
                if response_type == "text" && !content.is_empty() {
                    head = head.add_output(DpmlDataRef::text(model_call_id).with_content(content, 0));
                }
            }

            // Add tool_call_requests
            for tc in &tool_calls {
                let tc_id = tc.get("id").and_then(|v| v.as_str()).unwrap_or_default();
                let tc_name = tc.get("name").and_then(|v| v.as_str()).unwrap_or_default();
                let tc_args = tc.get("arguments").cloned().unwrap_or(serde_json::Value::Null);
                head = head.add_output(DpmlDataRef::tool_call_request(tc_id, tc_name, &tc_args));
            }

            let mut evt = TraceEvent::new(TraceEventType::ModelCallCompleted, run_id, agent_id)
                .with_task_id(task_id)
                .with_tail(DpmlTail::model(model_name))
                .with_head(head);
            if let Some(id) = step_id {
                evt = evt.with_step(id);
            }
            evt = evt.with_model_call_id(model_call_id);
            Some(evt)
        }
        "model_call_failed" => {
            let step_id = json.get("step_id").and_then(|v| v.as_str());
            let model_call_id = json.get("model_call_id").and_then(|v| v.as_str()).unwrap_or_default();
            let model_name = json.get("model_name").and_then(|v| v.as_str()).unwrap_or_default();
            let error = json.get("error").and_then(|v| v.as_str()).unwrap_or_default();

            let mut evt = TraceEvent::model_call_failed(run_id, agent_id, model_call_id, model_name, error);
            if let Some(id) = step_id {
                evt = evt.with_step(id);
            }
            Some(evt.with_task_id(task_id))
        }
        "model_call_chunk" => {
            let content = json.get("content").and_then(|v| v.as_str()).unwrap_or_default();
            Some(TraceEvent::model_call_chunk_with_context(run_id, agent_id, task_id, content))
        }
        "tool_call_chunk" => {
            // Tool call streaming progress - not persisted, only pushed to frontend
            let tool_call_id = json.get("tool_call_id").and_then(|v| v.as_str()).unwrap_or_default();
            let tool_name = json.get("tool_name").and_then(|v| v.as_str()).unwrap_or_default();
            let arguments_delta = json.get("arguments_delta").and_then(|v| v.as_str()).unwrap_or_default();
            let arguments_length = json.get("arguments_length").and_then(|v| v.as_u64()).unwrap_or(0) as usize;

            Some(TraceEvent::tool_call_chunk(run_id, tool_call_id, tool_name, arguments_delta, arguments_length))
        }
        "tool_call_started" => {
            let step_id = json.get("step_id").and_then(|v| v.as_str());
            let tool_call_id = json.get("tool_call_id").and_then(|v| v.as_str());
            let tool_name = json.get("tool_name").and_then(|v| v.as_str()).unwrap_or_default();
            let arguments = json.get("arguments").cloned().unwrap_or(serde_json::Value::Null);
            let input_files: Vec<String> = json.get("input_files")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(|i| i.as_str().map(|s| s.to_string())).collect())
                .unwrap_or_default();

            let mut tail = DpmlTail::tool(tool_name).add_config("arguments", arguments);
            for f in &input_files {
                tail = tail.add_input(DpmlDataRef::file_read(f));
            }

            let mut evt = TraceEvent::new(TraceEventType::ToolCallStarted, run_id, agent_id)
                .with_task_id(task_id)
                .with_tail(tail);
            if let Some(id) = step_id {
                evt = evt.with_step(id);
            }
            if let Some(id) = tool_call_id {
                evt = evt.with_tool_call_id(id);
            }
            Some(evt)
        }
        "tool_call_completed" => {
            let step_id = json.get("step_id").and_then(|v| v.as_str());
            let tool_call_id = json.get("tool_call_id").and_then(|v| v.as_str());
            let tool_name = json.get("tool_name").and_then(|v| v.as_str()).unwrap_or_default();
            let duration_ms = json.get("duration_ms").and_then(|v| v.as_u64()).unwrap_or(0);

            // Status: success, cancelled, switched_to_background
            let status = json.get("status").and_then(|v| v.as_str()).unwrap_or("success");
            let tool_context_id = json.get("tool_context_id").and_then(|v| v.as_str());

            // Tool 返回结果 (serde_json::Value，可能是字符串或对象)
            let result_value = json.get("result");
            let result_str = result_value.and_then(|v| {
                // 尝试直接作为字符串
                v.as_str().map(|s| s.to_string())
                    .or_else(|| {
                        // 如果是 JSON 对象，序列化为字符串
                        serde_json::to_string(v).ok()
                    })
            }).unwrap_or_default();

            // 读取的文件（input_files）- 作为输出记录
            let input_files: Vec<String> = json.get("input_files")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(|i| i.as_str().map(|s| s.to_string())).collect())
                .unwrap_or_default();

            // 写入的文件（output_files）
            let output_files: Vec<String> = json.get("output_files")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(|i| i.as_str().map(|s| s.to_string())).collect())
                .unwrap_or_default();

            // 修改的文件（modified_files）
            let modified_files: Vec<String> = json.get("modified_files")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(|i| i.as_str().map(|s| s.to_string())).collect())
                .unwrap_or_default();

            // Build head based on status
            let mut head = match status {
                "cancelled" => DpmlHead::cancelled().with_duration(duration_ms),
                _ => DpmlHead::success().with_duration(duration_ms),
            };

            // Tool output (返回内容)
            if !result_str.is_empty() {
                head = head.add_output(DpmlDataRef::tool_output(tool_call_id.unwrap_or_default()).with_content(&result_str, 0));
            }

            // For background, add tool_context_id output
            if let Some(bg_id) = tool_context_id {
                head = head.add_output(DpmlDataRef::tool_output(bg_id));
            }

            // 读取的文件用 Read ref_type
            for f in &input_files {
                head = head.add_output(DpmlDataRef::file_read(f));
            }

            // 写入的文件用 Write ref_type
            for f in &output_files {
                head = head.add_output(DpmlDataRef::file_write(f));
            }

            // 修改的文件用 Modify ref_type
            for f in &modified_files {
                head = head.add_output(DpmlDataRef::file_modify(f));
            }

            let mut evt = TraceEvent::new(TraceEventType::ToolCallCompleted, run_id, agent_id)
                .with_task_id(task_id)
                .with_tail(DpmlTail::tool(tool_name))
                .with_head(head);
            if let Some(id) = step_id {
                evt = evt.with_step(id);
            }
            if let Some(id) = tool_call_id {
                evt = evt.with_tool_call_id(id);
            }
            if let Some(bg_id) = tool_context_id {
                evt = evt.with_tool_context_id(bg_id);
            }
            Some(evt)
        }
        "tool_call_failed" => {
            let step_id = json.get("step_id").and_then(|v| v.as_str());
            let tool_call_id = json.get("tool_call_id").and_then(|v| v.as_str());
            let tool_name = json.get("tool_name").and_then(|v| v.as_str()).unwrap_or_default();
            let error = json.get("error").and_then(|v| v.as_str()).unwrap_or_default();

            let mut evt = TraceEvent::new(TraceEventType::ToolCallFailed, run_id, agent_id)
                .with_task_id(task_id)
                .with_tail(DpmlTail::tool(tool_name))
                .with_head(DpmlHead::failed(error));
            if let Some(id) = step_id {
                evt = evt.with_step(id);
            }
            if let Some(id) = tool_call_id {
                evt = evt.with_tool_call_id(id);
            }
            Some(evt)
        }
        "run_cancelled" => {
            let step_id = json.get("step_id").and_then(|v| v.as_str());
            let mut evt = TraceEvent::new(TraceEventType::RunCancelled, run_id, agent_id)
                .with_head(DpmlHead::failed("Cancelled by user".to_string()));
            if let Some(id) = step_id {
                evt = evt.with_step(id);
            }
            Some(evt.with_task_id(task_id))
        }
        "tool_output_chunk" => {
            // Tool output streaming - not persisted, only pushed to frontend
            let tool_call_id = json.get("tool_call_id").and_then(|v| v.as_str()).unwrap_or_default();
            let tool_context_id = json.get("tool_context_id").and_then(|v| v.as_str()).map(|s| s.to_string());
            let tool_name = json.get("tool_name").and_then(|v| v.as_str()).unwrap_or_default();
            let stream = json.get("stream").and_then(|v| v.as_str()).unwrap_or("stdout");
            let data = json.get("data").and_then(|v| v.as_str()).unwrap_or_default();

            Some(TraceEvent::tool_output_chunk(run_id, agent_id, task_id, tool_call_id, tool_context_id, tool_name, stream, data))
        }
        _ => None,
    }
}