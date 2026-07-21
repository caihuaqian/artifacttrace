//! Trace Watcher - 监控 trace.jsonl 并推送事件

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, RecvTimeoutError};
use std::io::{Read, Seek, SeekFrom};
use std::time::Duration;

use artifacttrace_core::{TraceEvent, TraceEventType, DpmlHead};

use super::types::TraceEventCallback;

/// Spawn a trace watcher that monitors trace.jsonl increments and pushes events
///
/// 使用 channel 进行双向同步：
/// - done_rx: 接收 execute 发来的退出通知（使用 recv_timeout，可立即响应）
/// - complete_tx: 发送完成确认给 execute
pub fn spawn_trace_watcher(
    trace_path: PathBuf,
    run_id: String,
    _task_id: String,
    _agent_id: String,
    event_callback: TraceEventCallback,
    cancel_flag: Arc<AtomicBool>,
    done_rx: Receiver<bool>,
    complete_tx: Sender<bool>,
) {
    std::thread::spawn(move || {
        tracing::info!("[TraceWatcher] ====== STARTED for run_id={}, trace_path={} ======", run_id, trace_path.display());
        let mut last_read_pos: u64 = 0;
        let mut buffer: Vec<u8> = Vec::new();
        let check_interval = Duration::from_millis(100);
        let mut loop_count = 0;

        loop {
            loop_count += 1;

            // Check cancel flag
            if cancel_flag.load(Ordering::SeqCst) {
                tracing::info!("[TraceWatcher] loop#{} Cancel flag detected, writing failed events", loop_count);
                write_cancelled_events(&trace_path, &run_id, &_agent_id, &event_callback);
                break;
            }

            // Use recv_timeout instead of sleep - can immediately respond to done notification
            match done_rx.recv_timeout(check_interval) {
                Ok(_) => {
                    // Received done notification - do final check and exit
                    tracing::info!("[TraceWatcher] loop#{} Received done notification, doing final check", loop_count);

                    // Final read - ensure all events are captured
                    if trace_path.exists() {
                        if let Ok(file) = std::fs::File::open(&trace_path) {
                            let final_size = file.metadata().map(|m| m.len()).unwrap_or(0);
                            if final_size > last_read_pos {
                                if let Ok(mut file) = std::fs::File::open(&trace_path) {
                                    if file.seek(SeekFrom::Start(last_read_pos)).is_ok() {
                                        let bytes_to_read = (final_size - last_read_pos) as usize;
                                        let mut read_buf = vec![0u8; bytes_to_read];
                                        if let Ok(n) = file.read(&mut read_buf) {
                                            buffer.extend_from_slice(&read_buf[..n]);
                                        }
                                    }
                                }
                            }
                        }
                    }

                    // Process all remaining lines in buffer
                    while let Some(newline_pos) = buffer.iter().position(|&b| b == b'\n') {
                        let line_bytes: Vec<u8> = buffer.drain(..newline_pos + 1).collect();
                        let line = String::from_utf8_lossy(&line_bytes[..newline_pos]);
                        if !line.trim().is_empty() {
                            if let Ok(event) = serde_json::from_str::<TraceEvent>(&line) {
                                match event.event_type {
                                    TraceEventType::ModelCallStarted
                                    | TraceEventType::ModelCallCompleted
                                    | TraceEventType::ModelCallFailed
                                    | TraceEventType::ToolCallStarted
                                    | TraceEventType::ToolCallCompleted
                                    | TraceEventType::ToolCallFailed
                                    | TraceEventType::SessionInitialized
                                    | TraceEventType::SessionDestroyed => {
                                        tracing::info!("[TraceWatcher] Final: Pushing event {:?}", event.event_type);
                                        event_callback(&event);
                                    }
                                    _ => {}
                                }
                            }
                        }
                    }

                    // Send completion confirmation to execute
                    complete_tx.send(true).ok();
                    tracing::info!("[TraceWatcher] ====== EXITED for run_id={} ======", run_id);
                    break;
                }
                Err(RecvTimeoutError::Timeout) => {
                    // Timeout - continue to check file
                }
                Err(RecvTimeoutError::Disconnected) => {
                    // Channel disconnected - exit immediately
                    tracing::info!("[TraceWatcher] loop#{} Channel disconnected, exiting", loop_count);
                    break;
                }
            }

            // Check file exists
            if !trace_path.exists() {
                if loop_count % 10 == 0 {
                    tracing::debug!("[TraceWatcher] loop#{} File does not exist yet: {}", loop_count, trace_path.display());
                }
                continue;
            }

            // Check file size and read new content
            if let Ok(file) = std::fs::File::open(&trace_path) {
                let current_size = file.metadata().map(|m| m.len()).unwrap_or(0);

                if current_size > last_read_pos {
                    tracing::info!("[TraceWatcher] loop#{} File grew from {} to {} bytes", loop_count, last_read_pos, current_size);

                    if let Ok(mut file) = std::fs::File::open(&trace_path) {
                        if file.seek(SeekFrom::Start(last_read_pos)).is_ok() {
                            let bytes_to_read = (current_size - last_read_pos) as usize;
                            let mut read_buf = vec![0u8; bytes_to_read];
                            if let Ok(n) = file.read(&mut read_buf) {
                                tracing::info!("[TraceWatcher] loop#{} Read {} new bytes into buffer", loop_count, n);
                                buffer.extend_from_slice(&read_buf[..n]);
                                last_read_pos += n as u64;
                            }
                        }
                    }

                    // Process complete lines from buffer
                    while let Some(newline_pos) = buffer.iter().position(|&b| b == b'\n') {
                        let line_bytes: Vec<u8> = buffer.drain(..newline_pos + 1).collect();
                        let line = String::from_utf8_lossy(&line_bytes[..newline_pos]);

                        tracing::info!("[TraceWatcher] loop#{} Found complete line ({} bytes): {}",
                            loop_count, line.len(), if line.len() > 100 { &line[..100] } else { &line });

                        if line.trim().is_empty() {
                            continue;
                        }

                        if let Ok(event) = serde_json::from_str::<TraceEvent>(&line) {
                            tracing::info!("[TraceWatcher] loop#{} Parsed event type: {:?}", loop_count, event.event_type);
                            match event.event_type {
                                TraceEventType::ModelCallStarted
                                | TraceEventType::ModelCallCompleted
                                | TraceEventType::ModelCallFailed
                                | TraceEventType::ToolCallStarted
                                | TraceEventType::ToolCallCompleted
                                | TraceEventType::ToolCallFailed
                                | TraceEventType::SessionInitialized
                                | TraceEventType::SessionDestroyed => {
                                    tracing::info!("[TraceWatcher] loop#{} >>> CALLING event_callback for {:?}", loop_count, event.event_type);
                                    event_callback(&event);
                                }
                                _ => {}
                            }
                        } else {
                            tracing::warn!("[TraceWatcher] loop#{} Failed to parse line as TraceEvent: {}", loop_count, &line);
                        }
                    }
                }
            }
        }
    });
}

/// Write failed events for incomplete model_call/tool_call when cancelled
fn write_cancelled_events(
    trace_path: &PathBuf,
    run_id: &str,
    agent_id: &str,
    event_callback: &TraceEventCallback,
) {
    use std::collections::HashSet;

    let content = std::fs::read_to_string(trace_path).unwrap_or_default();
    let events: Vec<serde_json::Value> = content.lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .collect();

    let mut incomplete_model_calls: HashSet<String> = HashSet::new();
    let mut incomplete_tool_calls: HashSet<String> = HashSet::new();

    for event in &events {
        let event_type = event["event_type"].as_str().unwrap_or("");
        match event_type {
            "model_call_started" => {
                let id = event["model_call_id"].as_str().unwrap_or("");
                incomplete_model_calls.insert(id.to_string());
            }
            "model_call_completed" | "model_call_failed" => {
                let id = event["model_call_id"].as_str().unwrap_or("");
                incomplete_model_calls.remove(id);
            }
            "tool_call_started" => {
                let id = event["tool_call_id"].as_str().unwrap_or("");
                incomplete_tool_calls.insert(id.to_string());
            }
            "tool_call_completed" | "tool_call_failed" => {
                let id = event["tool_call_id"].as_str().unwrap_or("");
                incomplete_tool_calls.remove(id);
            }
            _ => {}
        }
    }

    let _timestamp = chrono::Utc::now().timestamp_millis() as u64;

    for model_call_id in incomplete_model_calls {
        let failed_event = TraceEvent::new(TraceEventType::ModelCallFailed, run_id, agent_id)
            .with_model_call_id(&model_call_id)
            .with_head(DpmlHead::failed("用户取消".to_string()));

        if let Err(e) = append_to_trace(trace_path, &failed_event) {
            tracing::warn!("[TraceWatcher] Failed to write model_call_failed: {:?}", e);
        }
        event_callback(&failed_event);
    }

    for tool_call_id in incomplete_tool_calls {
        let failed_event = TraceEvent::new(TraceEventType::ToolCallFailed, run_id, agent_id)
            .with_tool_call_id(&tool_call_id)
            .with_head(DpmlHead::failed("用户取消".to_string()));

        if let Err(e) = append_to_trace(trace_path, &failed_event) {
            tracing::warn!("[TraceWatcher] Failed to write tool_call_failed: {:?}", e);
        }
        event_callback(&failed_event);
    }
}

/// Append a single event to trace.jsonl
fn append_to_trace(trace_path: &PathBuf, event: &TraceEvent) -> Result<(), std::io::Error> {
    use std::fs::OpenOptions;
    use std::io::Write;

    let line = serde_json::to_string(event).unwrap_or_default();
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(trace_path)?;
    writeln!(file, "{}", line)?;
    file.flush()?;
    Ok(())
}