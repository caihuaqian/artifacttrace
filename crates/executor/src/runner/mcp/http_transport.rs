//! HTTP transport for MCP servers.
//!
//! Implements HTTP POST transport with JSON and SSE response support.
//! Supports MCP session management via Mcp-Session-Id header.

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use tokio::sync::RwLock;

use super::protocol::{McpRequest, McpResponse};
use super::transport::McpTransport;
use crate::runner::tool::ToolError;

/// MCP transport that communicates over HTTP.
///
/// Sends JSON-RPC requests as HTTP POST with `Content-Type: application/json`
/// and accepts JSON or SSE (`text/event-stream`) responses.
///
/// Supports session management via `Mcp-Session-Id` header as per MCP spec.
pub struct HttpTransport {
    server_url: String,
    server_name: String,
    http_client: reqwest::Client,
    /// Session ID returned by the server during initialization.
    session_id: Arc<RwLock<Option<String>>>,
}

impl HttpTransport {
    /// Create a new HTTP transport.
    pub fn new(server_url: impl Into<String>, server_name: impl Into<String>) -> Self {
        Self {
            server_url: server_url.into(),
            server_name: server_name.into(),
            http_client: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(60))  // Increased timeout for tool calls
                .cookie_store(true)
                .build()
                .expect("Failed to create HTTP client"),
            session_id: Arc::new(RwLock::new(None)),
        }
    }

    /// Get the server URL.
    pub fn server_url(&self) -> &str {
        &self.server_url
    }

    /// Get the current session ID.
    pub async fn get_session_id(&self) -> Option<String> {
        self.session_id.read().await.clone()
    }
}

#[async_trait]
impl McpTransport for HttpTransport {
    async fn send(
        &self,
        request: &McpRequest,
        headers: &HashMap<String, String>,
    ) -> Result<McpResponse, ToolError> {
        let method = &request.method;
        tracing::debug!("[{}] HTTP POST -> {} (method: {})", self.server_name, self.server_url, method);

        // Build HTTP request
        let mut req_builder = self
            .http_client
            .post(&self.server_url)
            .header("Content-Type", "application/json")
            .header("Accept", "application/json, text/event-stream")
            .json(request);

        // Add session ID header if we have one
        {
            let session_id = self.session_id.read().await;
            if let Some(ref sid) = *session_id {
                tracing::debug!("[{}] Adding Mcp-Session-Id: {}", self.server_name, sid);
                req_builder = req_builder.header("Mcp-Session-Id", sid.as_str());
            }
        }

        // Apply extra headers
        for (key, value) in headers {
            req_builder = req_builder.header(key.as_str(), value.as_str());
        }

        // Send request
        let response = req_builder.send().await.map_err(|e| {
            let mut chain = format!("[{}] MCP HTTP request failed: {}", self.server_name, e);
            let mut source = std::error::Error::source(&e);
            while let Some(cause) = source {
                chain.push_str(&format!(" -> {}", cause));
                source = cause.source();
            }
            tracing::error!("{}", chain);
            ToolError::ExecutionFailed(chain)
        })?;

        // Check for Mcp-Session-Id in response headers
        if let Some(session_id) = response.headers().get("Mcp-Session-Id") {
            if let Ok(sid) = session_id.to_str() {
                tracing::info!("[{}] Received Mcp-Session-Id: {}", self.server_name, sid);
                let mut stored_sid = self.session_id.write().await;
                *stored_sid = Some(sid.to_string());
            }
        }

        // Handle error status codes
        if !response.status().is_success() {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            let sanitized = sanitize_error_body(&body);
            tracing::error!("[{}] MCP server returned status: {} - {}", self.server_name, status, sanitized);
            return Err(ToolError::ExecutionFailed(format!(
                "[{}] MCP server returned status: {} - {}",
                self.server_name, status, sanitized
            )));
        }

        // 202 Accepted for notifications
        if response.status() == reqwest::StatusCode::ACCEPTED {
            tracing::debug!("[{}] HTTP 202 Accepted (notification)", self.server_name);
            return Ok(McpResponse {
                jsonrpc: "2.0".to_string(),
                id: request.id,
                result: None,
                error: None,
            });
        }

        // Determine response format
        let content_type = response
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();

        tracing::debug!("[{}] HTTP Response content-type: {}", self.server_name, content_type);

        if content_type.contains("text/event-stream") {
            tracing::debug!("[{}] Parsing SSE response...", self.server_name);
            self.parse_sse_response(response, request.id).await
        } else {
            response.json().await.map_err(|e| {
                tracing::error!("[{}] Failed to parse MCP response: {}", self.server_name, e);
                ToolError::ExecutionFailed(format!(
                    "[{}] Failed to parse MCP response: {}",
                    self.server_name, e
                ))
            })
        }
    }

    async fn shutdown(&self) -> Result<(), ToolError> {
        // Clear session ID
        let mut sid = self.session_id.write().await;
        *sid = None;
        Ok(())
    }

    fn supports_http_features(&self) -> bool {
        true
    }

    async fn clear_session(&self) {
        let mut sid = self.session_id.write().await;
        if sid.is_some() {
            tracing::debug!("[{}] Clearing session ID", self.server_name);
            *sid = None;
        }
    }

    async fn has_session(&self) -> bool {
        self.session_id.read().await.is_some()
    }
}

impl HttpTransport {
    /// Parse SSE response, returning the matching JSON-RPC response.
    async fn parse_sse_response(
        &self,
        response: reqwest::Response,
        request_id: Option<u64>,
    ) -> Result<McpResponse, ToolError> {
        use futures::StreamExt;

        const MAX_SSE_BUFFER: usize = 10 * 1024 * 1024; // 10 MB

        let mut stream = response.bytes_stream();
        let mut buffer = String::new();
        let mut chunks_read = 0;

        while let Some(chunk_result) = stream.next().await {
            let chunk = match chunk_result {
                Ok(c) => c,
                Err(e) => {
                    // Log the full error details
                    tracing::error!(
                        "[{}] SSE read error after {} chunks: {} (kind: {:?})",
                        self.server_name,
                        chunks_read,
                        e,
                        std::error::Error::source(&e).map(|s| s.to_string())
                    );
                    // Check if this is a timeout or connection reset
                    let error_msg = e.to_string();
                    if error_msg.contains("timeout") || error_msg.contains("timed out") {
                        return Err(ToolError::ExecutionFailed(format!(
                            "[{}] SSE stream timeout after {} chunks",
                            self.server_name, chunks_read
                        )));
                    }
                    return Err(ToolError::ExecutionFailed(format!(
                        "[{}] Failed to read SSE chunk: {}",
                        self.server_name, e
                    )));
                }
            };

            chunks_read += 1;
            buffer.push_str(&String::from_utf8_lossy(&chunk));

            if buffer.len() > MAX_SSE_BUFFER {
                return Err(ToolError::ExecutionFailed(format!(
                    "[{}] SSE response exceeded {} byte limit",
                    self.server_name, MAX_SSE_BUFFER
                )));
            }

            // Process complete lines
            let mut remaining_start = 0;
            let bytes = buffer.as_bytes();
            for (i, &b) in bytes.iter().enumerate() {
                if b == b'\n' {
                    let line = &buffer[remaining_start..i];
                    remaining_start = i + 1;

                    // Skip empty lines
                    if line.is_empty() {
                        continue;
                    }

                    // Log non-data lines for debugging
                    if line.starts_with("event:") || line.starts_with("id:") {
                        tracing::trace!("[{}] SSE line: {}", self.server_name, line);
                        continue;
                    }

                    if let Some(json_str) = line.strip_prefix("data: ") {
                        tracing::trace!("[{}] SSE data: {}", self.server_name, json_str.chars().take(200).collect::<String>());
                        match serde_json::from_str::<McpResponse>(json_str) {
                            Ok(resp) => {
                                if resp.id == request_id {
                                    tracing::debug!(
                                        "[{}] Found matching response (id={:?}) after {} chunks",
                                        self.server_name,
                                        request_id,
                                        chunks_read
                                    );
                                    return Ok(resp);
                                }
                                // Log non-matching responses
                                tracing::trace!(
                                    "[{}] SSE response id={:?} != request_id={:?}, skipping",
                                    self.server_name,
                                    resp.id,
                                    request_id
                                );
                            }
                            Err(e) => {
                                tracing::warn!(
                                    "[{}] Failed to parse SSE JSON: {} - data: {}",
                                    self.server_name,
                                    e,
                                    json_str.chars().take(100).collect::<String>()
                                );
                            }
                        }
                    }
                }
            }

            if remaining_start > 0 {
                buffer.drain(..remaining_start);
            }
        }

        tracing::debug!(
            "[{}] SSE stream ended after {} chunks, buffer remaining: {} bytes",
            self.server_name,
            chunks_read,
            buffer.len()
        );

        // Process remaining data
        if let Some(json_str) = buffer.strip_prefix("data: ") {
            if let Ok(resp) = serde_json::from_str::<McpResponse>(json_str.trim()) {
                if resp.id == request_id {
                    return Ok(resp);
                }
            }
        }

        Err(ToolError::ExecutionFailed(format!(
            "[{}] No matching response (id={:?}) in SSE stream after {} chunks",
            self.server_name, request_id, chunks_read
        )))
    }
}

/// Sanitize error body for safe inclusion in error messages.
///
/// Strips HTML tags and truncates to 200 characters.
fn sanitize_error_body(body: &str) -> String {
    const MAX_CHARS: usize = 200;

    let lower = body.to_ascii_lowercase();
    let is_html_document = lower.contains("<html") || lower.contains("<!doctype");

    let text = if is_html_document {
        let stripped = body
            .chars()
            .fold((String::new(), false), |(mut out, in_tag), c| {
                if c == '<' {
                    (out, true)
                } else if c == '>' {
                    (out, false)
                } else if !in_tag {
                    out.push(c);
                    (out, false)
                } else {
                    (out, true)
                }
            })
            .0;
        stripped.split_whitespace().collect::<Vec<_>>().join(" ")
    } else {
        body.to_string()
    };

    if text.chars().count() > MAX_CHARS {
        let byte_offset = text
            .char_indices()
            .nth(MAX_CHARS)
            .map(|(i, _)| i)
            .unwrap_or(text.len());
        format!("{}... ({} bytes total)", &text[..byte_offset], body.len())
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sanitize_error_body_strips_html() {
        let html = r#"<!DOCTYPE html><html><body><h1>Error</h1></body></html>"#;
        let result = sanitize_error_body(html);
        assert!(!result.contains('<'));
        assert!(result.contains("Error"));
    }

    #[test]
    fn test_sanitize_error_body_truncates() {
        let long = "x".repeat(300);
        let result = sanitize_error_body(&long);
        assert!(result.contains("..."));
        assert!(result.contains("300 bytes total"));
    }

    #[test]
    fn test_sanitize_error_body_preserves_text() {
        assert_eq!(sanitize_error_body("Not Found"), "Not Found");
    }

    #[test]
    fn test_new_transport() {
        let transport = HttpTransport::new("http://localhost:8080", "test");
        assert_eq!(transport.server_url(), "http://localhost:8080");
        assert!(transport.supports_http_features());
    }
}