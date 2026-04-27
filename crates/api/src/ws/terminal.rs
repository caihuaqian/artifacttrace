//! Terminal WebSocket handler for PTY streaming.
//!
//! Endpoint: /ws/terminal/{tool_context_id}
//!
//! Messages:
//! - Server → Client: `pty_output` {data: base64 ANSI data}
//! - Client → Server: `pty_input` {data: base64 stdin}
//! - Client → Server: `pty_resize` {cols, rows}
//! - Server → Client: `pty_closed` {exit_code}

use actix_ws::{Message, Session};
use actix_web::{web, HttpRequest, HttpResponse};
use futures_util::StreamExt;
use std::time::{Duration, Instant};
use tokio::time::interval;
use tokio::sync::mpsc;
use std::sync::Arc;

use artifacttrace_executor::get_tool_context_registry;

/// Heartbeat timeout (seconds)
const HEARTBEAT_TIMEOUT_SECS: u64 = 120;
/// Heartbeat interval (seconds)
const HEARTBEAT_INTERVAL_SECS: u64 = 30;

/// Check if data ends with incomplete CSI sequence.
/// CSI format: \x1b[ + params (digits and semicolons) + final byte (0x40-0x7E)
/// Returns safe cut point index (position that won't truncate ANSI codes)
fn find_safe_cut_point(data: &[u8]) -> usize {
    // Search backwards for last \x1b[
    for i in (0..data.len().saturating_sub(1)).rev() {
        if data[i] == 0x1b && i + 1 < data.len() && data[i + 1] == b'[' {
            // Found CSI start, check if there's a final byte
            // Final byte range: 0x40-0x7E (@A-Z[\]^_`a-z{|}~)
            for j in (i + 2)..data.len() {
                if data[j] >= 0x40 && data[j] <= 0x7E {
                    // Has final byte, CSI is complete
                    return data.len();
                }
            }
            // No final byte, CSI is incomplete
            // Return position before CSI start
            return i;
        }
    }
    // No CSI found, all safe
    data.len()
}

/// Terminal WebSocket entry point
pub async fn terminal_ws_index(
    req: HttpRequest,
    body: web::Payload,
    tool_context_id: web::Path<String>,
) -> Result<HttpResponse, actix_web::Error> {
    let tool_context_id = tool_context_id.into_inner();
    tracing::info!("[TerminalWS] Connection request for tool_context_id={}", tool_context_id);
    tracing::info!("[TerminalWS] Request path: {}", req.path());
    tracing::info!("[TerminalWS] Request headers: {:?}", req.headers().get("host"));

    // Check if tool_context exists and has PTY handles
    let registry = get_tool_context_registry();
    tracing::info!("[TerminalWS] Registry exists: {}", registry.is_some());

    match registry {
        Some(reg) => {
            tracing::info!("[TerminalWS] Checking status for tool_context_id={}", tool_context_id);
            let status_info = reg.get_status_info(&tool_context_id);
            tracing::info!("[TerminalWS] Status info: {:?}", status_info);

            // Try to get PTY handles
            let pty_handles = reg.get_pty_handles(&tool_context_id);
            tracing::info!("[TerminalWS] PTY handles exist: {}", pty_handles.is_some());

            match status_info {
                Some(info) => {
                    tracing::info!("[TerminalWS] Tool status: {}", info.status);
                    if info.status != "running" {
                        tracing::warn!("[TerminalWS] Tool context {} is not running (status={})", tool_context_id, info.status);
                        // Return the final output and exit status
                        return Ok(HttpResponse::Ok().json(serde_json::json!({
                            "error": "Tool not running",
                            "status": info.status,
                            "tool_context_id": tool_context_id,
                            "output_tail": info.output_tail,
                        })));
                    }
                    tracing::info!("[TerminalWS] Tool is running, proceeding with WebSocket upgrade");
                }
                None => {
                    tracing::warn!("[TerminalWS] Tool context {} not found in registry", tool_context_id);
                    // List all running tools for debugging
                    let all_running = reg.list_running();
                    tracing::info!("[TerminalWS] All running tools: {:?}", all_running);
                    return Ok(HttpResponse::NotFound().json(serde_json::json!({
                        "error": "Tool context not found",
                        "tool_context_id": tool_context_id,
                    })));
                }
            }
        }
        None => {
            tracing::error!("ToolContextRegistry not initialized");
            return Ok(HttpResponse::InternalServerError().json(serde_json::json!({
                "error": "Registry not initialized",
            })));
        }
    }

    // Upgrade HTTP to WebSocket
    let (response, session, msg_stream) = actix_ws::handle(&req, body)?;

    // Switch to async/background mode when Terminal WebSocket connects
    // This prevents ShellTool's 60s timeout from killing the PTY process
    let registry = get_tool_context_registry();
    if let Some(reg) = registry {
        reg.switch_async_mode(&tool_context_id);
        tracing::info!("Terminal WebSocket: switched {} to async mode", tool_context_id);
    }

    // Start WebSocket handler
    actix_web::rt::spawn(terminal_ws_handler(session, msg_stream, tool_context_id));

    Ok(response)
}

/// Terminal WebSocket handler
async fn terminal_ws_handler(
    mut session: Session,
    mut msg_stream: actix_ws::MessageStream,
    tool_context_id: String,
) {
    tracing::info!("Terminal WebSocket session started for {}", tool_context_id);

    // 记录已发送的 total_output_bytes 位置（初始为 0，等待前端发送 resize 后设置）
    let mut sent_total_offset: usize = 0;
    // 标记是否已发送初始 history
    let mut history_sent: bool = false;

    // Heartbeat timer
    let mut heartbeat = interval(Duration::from_secs(HEARTBEAT_INTERVAL_SECS));
    let mut last_pong = Instant::now();

    // Status check interval
    let mut status_check = interval(Duration::from_millis(100));

    loop {
        tokio::select! {
            biased;

            // Heartbeat
            _ = heartbeat.tick() => {
                let elapsed = last_pong.elapsed();
                if elapsed > Duration::from_secs(HEARTBEAT_TIMEOUT_SECS) {
                    tracing::warn!("Terminal WebSocket heartbeat timeout for {}", tool_context_id);
                    break;
                }
                if session.ping(b"").await.is_err() {
                    tracing::error!("Failed to send ping for {}", tool_context_id);
                    break;
                }
            }

            // Status check - poll for new output
            _ = status_check.tick() => {
                // Check if tool is still running
                let registry = get_tool_context_registry();
                if let Some(reg) = registry {
                    // 直接从 ToolContext 获取数据（使用 get_output_from）
                    let ctx = reg.get(&tool_context_id);
                    match ctx {
                        Some(ctx) => {
                            // Use recover from poisoned mutex (another thread may have panicked)
                            let status = ctx.status.lock().unwrap_or_else(|e| e.into_inner());
                            let status_str = match *status {
                                artifacttrace_core::ToolCallStatus::Running => "running",
                                artifacttrace_core::ToolCallStatus::Completed => "completed",
                                artifacttrace_core::ToolCallStatus::Failed => "failed",
                                artifacttrace_core::ToolCallStatus::Cancelled => "cancelled",
                                _ => "other",
                            };

                            let total = *ctx.total_output_bytes.lock().unwrap_or_else(|e| e.into_inner());

                            if status_str != "running" {
                                // Tool completed/failed/cancelled - send close message
                                tracing::info!("Tool {} exited with status {}", tool_context_id, status_str);
                                let exit_code = ctx.command.as_ref()
                                    .and_then(|c| c.parse::<i32>().ok())
                                    .unwrap_or(-1);

                                let close_msg = serde_json::json!({
                                    "type": "pty_closed",
                                    "tool_context_id": tool_context_id,
                                    "exit_code": exit_code,
                                    "status": status_str,
                                });

                                if let Ok(json) = serde_json::to_string(&close_msg) {
                                    if session.text(json).await.is_err() {
                                        tracing::error!("Failed to send pty_closed");
                                    }
                                }
                                break;
                            }

                            // 使用 get_output_from 获取增量，并应用安全切分避免截断 ANSI codes
                            if total > sent_total_offset {
                                if let Some(delta) = ctx.get_output_from(sent_total_offset) {
                                    let safe_point = find_safe_cut_point(delta.as_bytes());
                                    if safe_point > 0 {
                                        let safe_delta = &delta[..safe_point];
                                        let base64_data = base64_encode(safe_delta.as_bytes());
                                        let msg = serde_json::json!({
                                            "type": "pty_output",
                                            "tool_context_id": tool_context_id,
                                            "data": base64_data,
                                            "encoding": "base64",
                                        });

                                        if let Ok(json) = serde_json::to_string(&msg) {
                                            if session.text(json).await.is_err() {
                                                tracing::error!("Failed to send pty_output");
                                                break;
                                            }
                                            tracing::debug!("Sent {} bytes (safe cut at {}), remaining {} bytes for next poll",
                                                           safe_point, safe_point, delta.len() - safe_point);
                                        }
                                        sent_total_offset += safe_point;
                                    }
                                    // If safe_point == 0, entire delta starts with incomplete CSI, wait for next poll
                                }
                            }
                        }
                        None => {
                            // Tool context not found - close connection
                            tracing::warn!("Tool context {} not found during status check", tool_context_id);
                            break;
                        }
                    }
                }
            }

            // Handle client messages
            msg = msg_stream.next() => {
                match msg {
                    Some(Ok(msg)) => {
                        if !handle_terminal_message(&mut session, msg, &tool_context_id, &mut last_pong, &mut sent_total_offset, &mut history_sent).await {
                            break;
                        }
                    }
                    Some(Err(e)) => {
                        tracing::error!("Terminal WebSocket error: {}", e);
                        break;
                    }
                    None => break,
                }
            }
        }
    }

    // Close connection
    let _ = session.close(None).await;
    tracing::info!("Terminal WebSocket session closed for {}", tool_context_id);
}

/// Send history buffer on WebSocket connect/reconnect
/// Returns the number of bytes sent (to initialize delta streaming offset)
/// Handle terminal WebSocket message
async fn handle_terminal_message(
    session: &mut Session,
    msg: Message,
    tool_context_id: &str,
    last_pong: &mut Instant,
    sent_total_offset: &mut usize,
    history_sent: &mut bool,
) -> bool {
    match msg {
        Message::Text(text) => {
            tracing::info!("Terminal received text message: {} bytes", text.len());

            // Parse message
            match serde_json::from_str::<TerminalClientMessage>(&text) {
                Ok(client_msg) => {
                    tracing::info!("Parsed terminal message: type={}", client_msg.type_);
                    match client_msg.type_.as_str() {
                        "pty_input" => {
                            // Write stdin to PTY
                            if let Some(data) = &client_msg.data {
                                handle_pty_input(tool_context_id, data);
                            }
                        }
                        "pty_resize" => {
                            // Resize PTY + 发送 history（首次或刷新）
                            let cols = client_msg.cols.unwrap_or(80);
                            let rows = client_msg.rows.unwrap_or(24);

                            // 1. Resize PTY
                            let registry = get_tool_context_registry();
                            if let Some(reg) = registry {
                                match reg.pty_resize(tool_context_id, rows, cols) {
                                    Ok(_) => tracing::info!("Resized PTY {} to cols={}, rows={}", tool_context_id, cols, rows),
                                    Err(e) => tracing::warn!("Failed to resize PTY: {}", e),
                                }
                            }

                            // 2. 发送 history（首次 resize 时发送初始 history，后续 resize 刷新）
                            if let Some(reg) = registry {
                                if let Some(ctx) = reg.get(tool_context_id) {
                                    let output_tail = ctx.get_output_tail();
                                    if !output_tail.is_empty() {
                                        // 清空 xterm 并发送 history
                                        let clear_msg = serde_json::json!({
                                            "type": "pty_clear",
                                            "tool_context_id": tool_context_id,
                                        });
                                        if let Ok(json) = serde_json::to_string(&clear_msg) {
                                            if session.text(json).await.is_err() {
                                                tracing::error!("Failed to send pty_clear");
                                                return false;
                                            }
                                        }

                                        let base64_data = base64_encode(output_tail.as_bytes());
                                        let history_msg = serde_json::json!({
                                            "type": "pty_history",
                                            "tool_context_id": tool_context_id,
                                            "data": base64_data,
                                            "encoding": "base64",
                                        });
                                        if let Ok(json) = serde_json::to_string(&history_msg) {
                                            if session.text(json).await.is_err() {
                                                tracing::error!("Failed to send pty_history");
                                                return false;
                                            }
                                            tracing::info!("Sent pty_history {} bytes (cols={}, rows={})", output_tail.len(), cols, rows);
                                        }

                                        // 更新 sent_total_offset
                                        *sent_total_offset = *ctx.total_output_bytes.lock().unwrap_or_else(|e| e.into_inner());
                                        *history_sent = true;
                                    }
                                }
                            }
                        }
                        _ => {
                            tracing::warn!("Unknown terminal message type: {}", client_msg.type_);
                        }
                    }
                }
                Err(e) => {
                    tracing::warn!("Failed to parse terminal message: {} - raw text: {}", e, text);
                }
            }
            true
        }

        Message::Ping(bytes) => {
            let _ = session.pong(&bytes).await;
            true
        }

        Message::Pong(_) => {
            *last_pong = Instant::now();
            true
        }

        Message::Close(reason) => {
            tracing::info!("Terminal client requested close: {:?}", reason);
            false
        }

        Message::Binary(data) => {
            // Binary data could be stdin directly
            tracing::debug!("Terminal received binary: {} bytes", data.len());
            // Write to PTY directly
            handle_pty_input_raw(tool_context_id, &data);
            true
        }

        Message::Continuation(_) => {
            tracing::warn!("Terminal continuation messages not supported");
            true
        }

        Message::Nop => true,
    }
}

/// Handle PTY stdin input (base64 encoded)
fn handle_pty_input(tool_context_id: &str, base64_data: &str) {
    tracing::info!("handle_pty_input: tool_context_id={}, base64_data_len={}", tool_context_id, base64_data.len());

    // Decode base64
    let data = match base64_decode(base64_data) {
        Ok(d) => {
            tracing::info!("handle_pty_input: decoded {} bytes", d.len());
            d
        }
        Err(e) => {
            tracing::warn!("Failed to decode base64 stdin: {}", e);
            return;
        }
    };

    handle_pty_input_raw(tool_context_id, &data);
}

/// Handle PTY stdin input (raw bytes)
fn handle_pty_input_raw(tool_context_id: &str, data: &[u8]) {
    tracing::info!("handle_pty_input_raw: tool_context_id={}, data_len={}", tool_context_id, data.len());

    let registry = get_tool_context_registry();
    if let Some(reg) = registry {
        // Check if PTY handles exist before writing
        let handles_exist = reg.get_pty_handles(tool_context_id).is_some();
        tracing::info!("handle_pty_input_raw: PTY handles exist={}", handles_exist);

        match reg.pty_write_stdin(tool_context_id, data) {
            Ok(n) => {
                tracing::info!("Wrote {} bytes stdin to PTY {}", n, tool_context_id);
            }
            Err(e) => {
                tracing::warn!("Failed to write stdin to PTY: {}", e);
            }
        }
    } else {
        tracing::warn!("handle_pty_input_raw: ToolContextRegistry not found");
    }
}

/// Handle PTY resize
fn handle_pty_resize(tool_context_id: &str, cols: Option<u16>, rows: Option<u16>) {
    let cols = cols.unwrap_or(80);
    let rows = rows.unwrap_or(24);

    let registry = get_tool_context_registry();
    if let Some(reg) = registry {
        match reg.pty_resize(tool_context_id, rows, cols) {
            Ok(_) => {
                tracing::info!("Resized PTY {} to cols={}, rows={}", tool_context_id, cols, rows);
            }
            Err(e) => {
                tracing::warn!("Failed to resize PTY: {}", e);
            }
        }
    }
}

/// Get output tail from ToolContextRegistry
fn ctx_output_tail(reg: &artifacttrace_executor::tool_context_registry::ToolContextRegistry, tool_context_id: &str) -> String {
    reg.get_status_info(tool_context_id)
        .map(|info| info.output_tail)
        .unwrap_or_default()
}

/// Get current total output bytes
fn get_current_total_output(tool_context_id: &str) -> usize {
    let registry = get_tool_context_registry();
    if let Some(reg) = registry {
        reg.get_status_info(tool_context_id)
            .map(|info| info.total_output_bytes)
            .unwrap_or(0)
    } else {
        0
    }
}

/// Terminal output event
struct TerminalOutputEvent {
    data: String,
    encoding: String,
}

/// Terminal client message
#[derive(Debug, serde::Deserialize)]
struct TerminalClientMessage {
    #[serde(rename = "type")]
    type_: String,
    /// Base64 encoded stdin data (for pty_input)
    data: Option<String>,
    /// Terminal columns (for pty_resize)
    cols: Option<u16>,
    /// Terminal rows (for pty_resize)
    rows: Option<u16>,
}

/// Base64 encode
fn base64_encode(data: &[u8]) -> String {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    STANDARD.encode(data)
}

/// Base64 decode
fn base64_decode(data: &str) -> Result<Vec<u8>, String> {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    STANDARD.decode(data).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_no_ansi_code() {
        let data = b"Hello World";
        assert_eq!(find_safe_cut_point(data), data.len());
    }

    #[test]
    fn test_complete_csi() {
        let data = b"Hello \x1b[10;20H World";
        assert_eq!(find_safe_cut_point(data), data.len());
    }

    #[test]
    fn test_incomplete_csi_no_final_byte() {
        // \x1b[10; missing final byte H
        let data = b"Hello \x1b[10;";
        assert_eq!(find_safe_cut_point(data), 6);  // "Hello " length
    }

    #[test]
    fn test_incomplete_csi_at_end() {
        let data = b"Hello World \x1b[";
        assert_eq!(find_safe_cut_point(data), 12);  // "Hello World " length
    }

    #[test]
    fn test_multiple_csi_last_incomplete() {
        // First CSI complete, second incomplete
        let data = b"\x1b[32m Color \x1b[10;";
        assert_eq!(find_safe_cut_point(data), 12);  // "\x1b[32m Color " length
    }

    #[test]
    fn test_rgb_color_complete() {
        // RGB color is longer CSI
        let data = b"Text \x1b[38;2;255;128;64m More";
        assert_eq!(find_safe_cut_point(data), data.len());
    }

    #[test]
    fn test_rgb_color_incomplete() {
        let data = b"Text \x1b[38;2;255;128;";
        assert_eq!(find_safe_cut_point(data), 5);  // "Text " length
    }

    #[test]
    fn test_empty_data() {
        let data = b"";
        assert_eq!(find_safe_cut_point(data), 0);
    }

    #[test]
    fn test_single_escape() {
        let data = b"\x1b";
        // Single ESC is not CSI (CSI requires \x1b[), so full data is safe
        assert_eq!(find_safe_cut_point(data), data.len());
    }
}