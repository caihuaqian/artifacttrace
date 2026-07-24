//! MCP transport trait and helper functions.
//!
//! Provides the [`McpTransport`] trait and utilities for newline-delimited
//! JSON-RPC communication over byte streams.

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::{oneshot, Mutex};
use tokio::task::JoinHandle;

use super::protocol::{McpRequest, McpResponse};
use crate::tool::ToolError;

/// Trait for sending JSON-RPC requests to an MCP server.
///
/// Implementations handle the underlying transport (HTTP, stdio, etc.).
#[async_trait]
pub trait McpTransport: Send + Sync {
    /// Send a request and wait for the response.
    ///
    /// `headers` are used by HTTP-based transports (e.g., `Mcp-Session-Id`);
    /// stream-based transports may ignore them.
    async fn send(
        &self,
        request: &McpRequest,
        headers: &HashMap<String, String>,
    ) -> Result<McpResponse, ToolError>;

    /// Shut down the transport, releasing resources.
    async fn shutdown(&self) -> Result<(), ToolError>;

    /// Cancel the current operation and reset the transport.
    /// For stdio transports, this kills the child process and re-spawns it.
    /// For HTTP transports, this is a no-op (HTTP requests are auto-cancelled by tokio).
    async fn cancel_and_reset(&self) -> Result<(), ToolError> {
        // Default: no-op
        Ok(())
    }

    /// Whether this transport supports HTTP-specific features.
    fn supports_http_features(&self) -> bool {
        false
    }

    /// Clear session state (for HTTP transports with session IDs).
    /// Default implementation does nothing.
    async fn clear_session(&self) {}

    /// Check if the transport has an active session.
    /// Default implementation returns true (no session management).
    async fn has_session(&self) -> bool {
        true
    }
}

/// Serialize an [`McpRequest`] as a JSON line and write to `writer`.
///
/// The line is terminated with `\n` and the writer is flushed.
pub async fn write_jsonrpc_line(
    writer: &mut (impl AsyncWrite + Unpin),
    request: &McpRequest,
) -> Result<(), ToolError> {
    let json = serde_json::to_string(request).map_err(|e| {
        ToolError::ExecutionFailed(format!("Failed to serialize JSON-RPC request: {}", e))
    })?;

    writer.write_all(json.as_bytes()).await.map_err(|e| {
        ToolError::ExecutionFailed(format!("Failed to write JSON-RPC request: {}", e))
    })?;

    writer
        .write_all(b"\n")
        .await
        .map_err(|e| ToolError::ExecutionFailed(format!("Failed to write newline: {}", e)))?;

    writer
        .flush()
        .await
        .map_err(|e| ToolError::ExecutionFailed(format!("Failed to flush writer: {}", e)))?;

    Ok(())
}

/// Spawn a background task that reads JSON-RPC messages from `reader`.
///
/// Handles both:
/// - Responses to our requests (id matching pending request)
/// - Requests from MCP server (e.g., roots/list)
///
/// For `roots/list` requests, responds with workspace root.
pub fn spawn_jsonrpc_reader<
    R: AsyncBufRead + Unpin + Send + 'static,
    W: AsyncWrite + Unpin + Send + 'static,
>(
    reader: R,
    pending: Arc<Mutex<HashMap<u64, oneshot::Sender<McpResponse>>>>,
    stdin: Arc<Mutex<W>>,
    server_name: String,
    workspace_root: Option<String>,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        tracing::info!("[{}] JSON-RPC reader task started", server_name);
        let mut lines = reader.lines();
        let mut line_count = 0u64;
        while let Ok(Some(line)) = lines.next_line().await {
            line_count += 1;
            tracing::info!(
                "[{}] Received line #{} ({} bytes): {}",
                server_name,
                line_count,
                line.len(),
                line.chars().take(500).collect::<String>()
            );

            // First, parse as generic JSON to check if it's a request from server
            let raw_json: serde_json::Value = match serde_json::from_str(&line) {
                Ok(v) => v,
                Err(e) => {
                    tracing::warn!("[{}] Failed to parse JSON: {}", server_name, e);
                    continue;
                }
            };

            // Check if this is a request FROM the MCP server (has "method" but not "result" or "error")
            if raw_json.get("method").is_some()
                && raw_json.get("result").is_none()
                && raw_json.get("error").is_none()
            {
                let method = raw_json
                    .get("method")
                    .and_then(|m| m.as_str())
                    .unwrap_or("unknown");
                let id = raw_json.get("id");

                tracing::info!(
                    "[{}] Received REQUEST from MCP server: method={}, id={:?}",
                    server_name,
                    method,
                    id
                );

                // Handle roots/list request - respond with workspace root
                if method == "roots/list" {
                    let response_id = id.and_then(|i| i.as_u64()).unwrap_or(0);

                    // Build roots response with workspace root
                    let roots = if let Some(root) = workspace_root.as_ref() {
                        serde_json::json!([{
                            "uri": format!("file://{}", root),
                            "name": root.split('/').last().unwrap_or("workspace")
                        }])
                    } else {
                        serde_json::json!([])
                    };

                    let response = serde_json::json!({
                        "jsonrpc": "2.0",
                        "id": response_id,
                        "result": {
                            "roots": roots
                        }
                    });

                    tracing::info!(
                        "[{}] Responding to roots/list request with id={}, roots={}",
                        server_name,
                        response_id,
                        roots
                    );

                    // Write response to stdin
                    let mut w = stdin.lock().await;
                    if let Err(e) = w.write_all(response.to_string().as_bytes()).await {
                        tracing::error!(
                            "[{}] Failed to write roots/list response: {}",
                            server_name,
                            e
                        );
                    }
                    if let Err(e) = w.write_all(b"\n").await {
                        tracing::error!("[{}] Failed to write newline: {}", server_name, e);
                    }
                    if let Err(e) = w.flush().await {
                        tracing::error!("[{}] Failed to flush: {}", server_name, e);
                    }

                    tracing::info!("[{}] roots/list response sent", server_name);
                    continue;
                }

                // Other requests from server - log and ignore
                tracing::info!(
                    "[{}] Ignoring server request: method={}",
                    server_name,
                    method
                );
                continue;
            }

            // This is a response - parse as McpResponse
            let response: McpResponse = match serde_json::from_value(raw_json) {
                Ok(resp) => resp,
                Err(e) => {
                    tracing::warn!("[{}] Failed to parse as McpResponse: {}", server_name, e);
                    continue;
                }
            };

            tracing::info!(
                "[{}] Parsed RESPONSE: id={:?}, has_result={}, has_error={}",
                server_name,
                response.id,
                response.result.is_some(),
                response.error.is_some()
            );

            let Some(id) = response.id else {
                tracing::debug!("[{}] Received notification (no id), skipping", server_name);
                continue;
            };

            let mut map = pending.lock().await;
            tracing::info!(
                "[{}] Looking for pending request id={}, pending_count={}",
                server_name,
                id,
                map.len()
            );
            if let Some(tx) = map.remove(&id) {
                tracing::info!(
                    "[{}] Found pending request id={}, sending response",
                    server_name,
                    id
                );
                let _ = tx.send(response);
            } else {
                tracing::warn!(
                    "[{}] Received response for unknown request id {}, pending_ids: {:?}",
                    server_name,
                    id,
                    map.keys().collect::<Vec<_>>()
                );
            }
        }

        tracing::info!(
            "[{}] JSON-RPC reader finished, total lines read: {}",
            server_name,
            line_count
        );
    })
}

/// Send a JSON-RPC request over a stream-based transport.
///
/// Handles notifications, pending response registration, timeout, and cleanup.
pub(crate) async fn stream_transport_send<W: AsyncWrite + Unpin>(
    writer: &Mutex<W>,
    pending: &Mutex<HashMap<u64, oneshot::Sender<McpResponse>>>,
    request: &McpRequest,
    server_name: &str,
    timeout_duration: std::time::Duration,
) -> Result<McpResponse, ToolError> {
    // Notifications are fire-and-forget
    if request.id.is_none() {
        tracing::info!(
            "[{}] Sending notification: method={}",
            server_name,
            request.method
        );
        let mut w = writer.lock().await;
        write_jsonrpc_line(&mut *w, request).await?;
        return Ok(McpResponse {
            jsonrpc: "2.0".to_string(),
            id: None,
            result: None,
            error: None,
        });
    }

    let id = request.id.unwrap_or(0);
    let (tx, rx) = oneshot::channel();

    tracing::info!(
        "[{}] Preparing to send request: id={}, method={}",
        server_name,
        id,
        request.method
    );

    // Register pending response before writing
    {
        let mut map = pending.lock().await;
        tracing::info!(
            "[{}] Registering pending request id={}, pending_count_before={}",
            server_name,
            id,
            map.len()
        );
        map.insert(id, tx);
        tracing::info!(
            "[{}] Pending request registered, pending_count_after={}",
            server_name,
            map.len()
        );
    }

    // Write the request
    {
        tracing::info!("[{}] Writing request id={} to stdin", server_name, id);
        let mut w = writer.lock().await;
        if let Err(e) = write_jsonrpc_line(&mut *w, request).await {
            tracing::error!("[{}] Failed to write request id={}: {}", server_name, id, e);
            let mut map = pending.lock().await;
            map.remove(&id);
            return Err(e);
        }
        tracing::info!(
            "[{}] Request id={} written and flushed to stdin",
            server_name,
            id
        );
    }

    // Wait for response with timeout
    tracing::info!(
        "[{}] Waiting for response to request id={}, timeout={:?}",
        server_name,
        id,
        timeout_duration
    );
    match tokio::time::timeout(timeout_duration, rx).await {
        Ok(Ok(response)) => {
            tracing::info!("[{}] Received response for request id={}", server_name, id);
            Ok(response)
        }
        Ok(Err(_)) => {
            tracing::error!(
                "[{}] Channel closed for request id={}, no response received",
                server_name,
                id
            );
            let mut map = pending.lock().await;
            map.remove(&id);
            Err(ToolError::ExecutionFailed(format!(
                "[{}] MCP server closed connection before responding to request {:?}",
                server_name, request.id
            )))
        }
        Err(_) => {
            tracing::error!(
                "[{}] Timeout waiting for response to request id={} after {:?}",
                server_name,
                id,
                timeout_duration
            );
            let mut map = pending.lock().await;
            tracing::error!(
                "[{}] Timeout: pending_count={}, pending_ids: {:?}",
                server_name,
                map.len(),
                map.keys().collect::<Vec<_>>()
            );
            map.remove(&id);
            Err(ToolError::ExecutionFailed(format!(
                "[{}] Timeout waiting for response to request {:?} after {:?}",
                server_name, request.id, timeout_duration
            )))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_write_jsonrpc_line() {
        let request = McpRequest::initialize(1);
        let mut buf = Vec::new();
        write_jsonrpc_line(&mut buf, &request).await.expect("write");

        let written = String::from_utf8(buf).expect("valid UTF-8");
        assert!(written.ends_with('\n'));

        let parsed: serde_json::Value = serde_json::from_str(written.trim()).expect("valid JSON");
        assert_eq!(parsed["id"], 1);
        assert_eq!(parsed["method"], "initialize");
    }

    #[tokio::test]
    async fn test_spawn_jsonrpc_reader() {
        let response = McpResponse {
            jsonrpc: "2.0".into(),
            id: Some(42),
            result: Some(serde_json::json!({"tools": []})),
            error: None,
        };
        let line = format!("{}\n", serde_json::to_string(&response).unwrap());

        let reader = std::io::Cursor::new(line.into_bytes());
        let pending: Arc<Mutex<HashMap<u64, oneshot::Sender<McpResponse>>>> =
            Arc::new(Mutex::new(HashMap::new()));

        let (tx, rx) = oneshot::channel();
        {
            let mut map = pending.lock().await;
            map.insert(42, tx);
        }

        let stdin = Arc::new(Mutex::new(tokio::io::sink()));
        let handle = spawn_jsonrpc_reader(reader, pending.clone(), stdin, "test".into(), None);

        let resp = rx.await.expect("should receive response");
        assert_eq!(resp.id, Some(42));

        handle.await.expect("reader task should finish");
    }
}
