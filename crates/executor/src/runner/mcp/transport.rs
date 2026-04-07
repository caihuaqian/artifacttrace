//! MCP transport trait and helper functions.
//!
//! Provides the [`McpTransport`] trait and utilities for newline-delimited
//! JSON-RPC communication over byte streams.

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::{Mutex, oneshot};
use tokio::task::JoinHandle;

use super::protocol::{McpRequest, McpResponse};
use crate::runner::tool::ToolError;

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

    writer.write_all(b"\n").await.map_err(|e| {
        ToolError::ExecutionFailed(format!("Failed to write newline: {}", e))
    })?;

    writer.flush().await.map_err(|e| {
        ToolError::ExecutionFailed(format!("Failed to flush writer: {}", e))
    })?;

    Ok(())
}

/// Spawn a background task that reads JSON-RPC responses from `reader`.
///
/// Each line is parsed as an [`McpResponse`]. If the response has an `id`
/// matching a pending request, the sender is resolved.
pub fn spawn_jsonrpc_reader<R: AsyncBufRead + Unpin + Send + 'static>(
    reader: R,
    pending: Arc<Mutex<HashMap<u64, oneshot::Sender<McpResponse>>>>,
    server_name: String,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut lines = reader.lines();
        while let Ok(Some(line)) = lines.next_line().await {
            let response = match serde_json::from_str::<McpResponse>(&line) {
                Ok(resp) => resp,
                Err(e) => {
                    let preview: String = line.chars().take(200).collect();
                    tracing::debug!(
                        "[{}] Failed to parse JSON-RPC response: {} — line: {}{}",
                        server_name,
                        e,
                        preview,
                        if line.len() > 200 { "…" } else { "" }
                    );
                    continue;
                }
            };

            let Some(id) = response.id else {
                tracing::debug!(
                    "[{}] Received notification (no id), skipping",
                    server_name
                );
                continue;
            };

            let mut map = pending.lock().await;
            if let Some(tx) = map.remove(&id) {
                let _ = tx.send(response);
            } else {
                tracing::debug!(
                    "[{}] Received response for unknown request id {}",
                    server_name,
                    id
                );
            }
        }

        tracing::debug!("[{}] JSON-RPC reader finished", server_name);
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

    // Register pending response before writing
    {
        let mut map = pending.lock().await;
        map.insert(id, tx);
    }

    // Write the request
    {
        let mut w = writer.lock().await;
        if let Err(e) = write_jsonrpc_line(&mut *w, request).await {
            let mut map = pending.lock().await;
            map.remove(&id);
            return Err(e);
        }
    }

    // Wait for response with timeout
    match tokio::time::timeout(timeout_duration, rx).await {
        Ok(Ok(response)) => Ok(response),
        Ok(Err(_)) => {
            let mut map = pending.lock().await;
            map.remove(&id);
            Err(ToolError::ExecutionFailed(format!(
                "[{}] MCP server closed connection before responding to request {:?}",
                server_name, request.id
            )))
        }
        Err(_) => {
            let mut map = pending.lock().await;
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

        let parsed: serde_json::Value =
            serde_json::from_str(written.trim()).expect("valid JSON");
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

        let handle = spawn_jsonrpc_reader(reader, pending.clone(), "test".into());

        let resp = rx.await.expect("should receive response");
        assert_eq!(resp.id, Some(42));

        handle.await.expect("reader task should finish");
    }
}