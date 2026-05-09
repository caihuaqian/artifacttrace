//! Trace Reader
//!
//! 从 trace.jsonl 最后一行解析执行结果。
//! 支持解析 model_call_completed/model_call_failed 事件（runner.sh 输出的 model_call 风格事件）

use std::path::Path;
use std::fs;
use serde_json::Value;
use artifacttrace_core::ExternalCallResult;
use crate::error::ExecutorError;

/// 从 trace.jsonl 最后一行读取结果
pub fn read_trace_result(trace_path: &Path) -> Result<ExternalCallResult, ExecutorError> {
    tracing::debug!("read_trace_result: reading from {}", trace_path.display());

    // 检查文件是否存在
    if !trace_path.exists() {
        tracing::error!("read_trace_result: trace.jsonl does not exist at {}", trace_path.display());
        return Err(ExecutorError::IoError(format!("trace.jsonl 不存在: {}", trace_path.display())));
    }

    let content = fs::read_to_string(trace_path)
        .map_err(|e| {
            tracing::error!("read_trace_result: failed to read trace.jsonl: {}", e);
            ExecutorError::IoError(format!("读取 trace.jsonl 失败: {}", e))
        })?;

    tracing::debug!("read_trace_result: trace.jsonl content length={} bytes", content.len());

    // 找最后一行
    let last_line = content
        .lines()
        .last()
        .ok_or_else(|| {
            tracing::error!("read_trace_result: trace.jsonl is empty");
            ExecutorError::ExecutionError("trace.jsonl 为空".to_string())
        })?;

    tracing::debug!("read_trace_result: last_line={}", last_line);

    let event: Value = serde_json::from_str(last_line)
        .map_err(|e| {
            tracing::error!("read_trace_result: failed to parse JSON: {}", e);
            ExecutorError::ParseError(format!("解析 trace.jsonl 失败: {}", e))
        })?;

    tracing::debug!("read_trace_result: parsed event type={}", event["event_type"]);

    // 检查事件类型（支持 model_call_completed 和 model_call_failed）
    let event_type = event["event_type"].as_str().unwrap_or("");
    if event_type != "model_call_completed" && event_type != "model_call_failed" && event_type != "external_call_completed" {
        tracing::error!("read_trace_result: last event is not a completion event, got {}",
            event_type);
        return Err(ExecutorError::ExecutionError(
            format!("trace.jsonl 最后一行不是 completion event，而是 {}", event_type)
        ));
    }

    // 解析结果
    let head = &event["head"];
    let status = if event_type == "model_call_failed" {
        "failed".to_string()
    } else {
        head["status"]
            .as_str()
            .unwrap_or("unknown")
            .to_string()
    };

    // session_id 可能从 tail.configuration 或 head.session_id 获取
    let session_id = head["session_id"]
        .as_str()
        .map(|s| s.to_string())
        .or_else(|| {
            event["tail"]["configuration"]["session_id"]
                .as_str()
                .map(|s| s.to_string())
        });

    // summary/error 从 head 获取
    let summary = head["summary"]
        .as_str()
        .or_else(|| head["error"].as_str())
        .unwrap_or("")
        .to_string();

    let duration_ms = head["duration_ms"]
        .as_u64()
        .unwrap_or(0);

    tracing::info!("read_trace_result: parsed result status={}, session_id={:?}, duration_ms={}",
        status, session_id, duration_ms);

    Ok(ExternalCallResult {
        status,
        session_id,
        summary,
        duration_ms,
    })
}