//! HTTP request tool.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Instant;

use async_trait::async_trait;

use crate::tool::{Tool, require_str, optional_str};
use crate::tool_context::ToolContext;

/// Tool for making HTTP requests.
pub struct HttpTool;

impl HttpTool {
    pub fn new() -> Self {
        Self
    }
}

impl Default for HttpTool {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Tool for HttpTool {
    fn name(&self) -> &str {
        "http"
    }

    fn description(&self) -> &str {
        "Make an HTTP request. Supports GET, POST, PUT, DELETE methods."
    }

    fn parameters_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "url": {
                    "type": "string",
                    "description": "The URL to request"
                },
                "method": {
                    "type": "string",
                    "description": "HTTP method: GET, POST, PUT, DELETE. Defaults to GET.",
                    "enum": ["GET", "POST", "PUT", "DELETE"]
                },
                "headers": {
                    "type": "object",
                    "description": "HTTP headers as key-value pairs"
                },
                "body": {
                    "type": "string",
                    "description": "Request body (for POST/PUT)"
                },
                "timeout": {
                    "type": "integer",
                    "description": "Timeout in seconds. Defaults to 30."
                }
            },
            "required": ["url"]
        })
    }

    fn execution_timeout(&self) -> std::time::Duration {
        std::time::Duration::from_secs(60)
    }

    async fn execute(
        &self,
        params: serde_json::Value,
        ctx: Arc<ToolContext>,
    ) {
        let start = Instant::now();

        let url = match require_str(&params, "url") {
            Ok(u) => u,
            Err(e) => {
                ctx.fail(e.to_string());
                return;
            }
        };
        let method = optional_str(&params, "method").unwrap_or("GET").to_uppercase();
        let timeout_secs = optional_str(&params, "timeout")
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(30);

        let body = optional_str(&params, "body");
        let headers = params.get("headers").and_then(|h| h.as_object());

        tracing::info!(method, url, timeout = timeout_secs, "Making HTTP request");

        // Check cancelled before starting
        if ctx.is_cancelled() {
            tracing::info!("HTTP request cancelled before execution");
            ctx.fail("HTTP request cancelled".to_string());
            return;
        }

        // Build request
        let client = match reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(timeout_secs))
            .user_agent(format!("ArtifactTrace/{}", env!("CARGO_PKG_VERSION")))
            .build()
        {
            Ok(c) => c,
            Err(e) => {
                ctx.fail(format!("Failed to create HTTP client: {}", e));
                return;
            }
        };

        let mut request = match method.as_str() {
            "GET" => client.get(url),
            "POST" => client.post(url),
            "PUT" => client.put(url),
            "DELETE" => client.delete(url),
            _ => {
                ctx.fail(format!("Unsupported HTTP method: {}", method));
                return;
            }
        };

        // Add headers
        if let Some(headers) = headers {
            for (key, value) in headers {
                if let Some(value_str) = value.as_str() {
                    request = request.header(key, value_str);
                }
            }
        }

        // Add body
        if let Some(body) = body {
            request = request.body(body.to_string());
        }

        // Execute request with cancel check using tokio::select!
        // HTTP requests can't be truly "killed" - we just ignore the result when cancelled
        let cancel_flag = ctx.cancel_flag.clone();

        // Create a cancel waiter that polls the flag
        let cancel_waiter = async {
            loop {
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                if cancel_flag.load(Ordering::SeqCst) {
                    return ();
                }
            }
        };

        let response = tokio::select! {
            result = request.send() => Some(result),
            _ = cancel_waiter => None,
        };

        // Check if cancelled
        if response.is_none() || ctx.is_cancelled() {
            tracing::info!("HTTP request cancelled during request");
            ctx.fail("HTTP request cancelled".to_string());
            return;
        }

        let response = match response.unwrap() {
            Ok(r) => r,
            Err(e) => {
                ctx.fail(format!("HTTP request failed: {}", e));
                return;
            }
        };

        let status = response.status();
        let status_code = status.as_u16();

        // Read response with cancel check
        let cancel_flag = ctx.cancel_flag.clone();
        let cancel_waiter = async {
            loop {
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                if cancel_flag.load(Ordering::SeqCst) {
                    return ();
                }
            }
        };

        let response_body = tokio::select! {
            result = response.text() => Some(result),
            _ = cancel_waiter => None,
        };

        // Check if cancelled during response reading
        if response_body.is_none() || ctx.is_cancelled() {
            tracing::info!("HTTP request cancelled during response reading");
            ctx.fail("HTTP request cancelled".to_string());
            return;
        }

        let response_body = match response_body.unwrap() {
            Ok(t) => t,
            Err(e) => {
                ctx.fail(format!("Failed to read response: {}", e));
                return;
            }
        };

        let duration = start.elapsed();

        // Truncate response if too large (max 100KB, char-safe)
        let max_response_chars = 100 * 1024 / 3; // Approximate chars for UTF-8 safety
        let response_truncated = if response_body.chars().count() > max_response_chars {
            let truncated: String = response_body.chars().take(max_response_chars).collect();
            format!("{}... (truncated, {} bytes total)", truncated, response_body.len())
        } else {
            response_body
        };

        ctx.complete(serde_json::json!({
            "url": url,
            "method": method,
            "status_code": status_code,
            "success": status.is_success(),
            "body": response_truncated,
            "duration_ms": duration.as_millis()
        }));
    }
}