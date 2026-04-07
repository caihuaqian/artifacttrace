//! MCP client for connecting to MCP servers.
//!
//! Provides high-level methods for initialize, list_tools, and call_tool.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use tokio::sync::RwLock;

use super::protocol::{
    CallToolResult, InitializeResult, ListToolsResult, McpRequest, McpResponse, McpTool,
};
use super::transport::McpTransport;
use super::HttpTransport;
use crate::runner::tool::ToolError;

/// MCP client for communicating with MCP servers.
///
/// Supports HTTP and Stdio transports.
pub struct McpClient {
    /// Transport for sending requests.
    transport: Arc<dyn McpTransport>,

    /// Server name (for logging and tool prefixing).
    server_name: String,

    /// Request ID counter.
    next_id: AtomicU64,

    /// Cached tools.
    tools_cache: RwLock<Option<Vec<McpTool>>>,

    /// Whether initialization has been done.
    initialized: RwLock<bool>,
}

impl McpClient {
    /// Create a new HTTP MCP client.
    pub fn new_http(server_name: impl Into<String>, url: impl Into<String>) -> Self {
        let name = server_name.into();
        let transport = Arc::new(HttpTransport::new(url, name.clone()));

        Self {
            transport,
            server_name: name,
            next_id: AtomicU64::new(1),
            tools_cache: RwLock::new(None),
            initialized: RwLock::new(false),
        }
    }

    /// Create a new MCP client with a custom transport.
    pub fn new_with_transport(server_name: impl Into<String>, transport: Arc<dyn McpTransport>) -> Self {
        Self {
            transport,
            server_name: server_name.into(),
            next_id: AtomicU64::new(1),
            tools_cache: RwLock::new(None),
            initialized: RwLock::new(false),
        }
    }

    /// Get the server name.
    pub fn server_name(&self) -> &str {
        &self.server_name
    }

    /// Get the next request ID.
    fn next_request_id(&self) -> u64 {
        self.next_id.fetch_add(1, Ordering::SeqCst)
    }

    /// Send a request to the MCP server.
    async fn send_request(&self, request: McpRequest) -> Result<McpResponse, ToolError> {
        let headers = HashMap::new();
        self.transport.send(&request, &headers).await
    }

    /// Initialize the connection to the MCP server.
    ///
    /// Uses a lock to ensure initialization happens only once.
    pub async fn initialize(&self) -> Result<InitializeResult, ToolError> {
        // Check if already initialized
        {
            let initialized = self.initialized.read().await;
            if *initialized {
                tracing::debug!("[{}] Already initialized, skipping", self.server_name);
                return Ok(InitializeResult::default());
            }
        }

        // Send initialize request
        tracing::debug!("[{}] Sending initialize request...", self.server_name);
        let request = McpRequest::initialize(self.next_request_id());
        let response = self.send_request(request).await?;

        // Check for errors
        if let Some(error) = response.error {
            tracing::error!("[{}] Initialize error: {} (code {})", self.server_name, error.message, error.code);
            return Err(ToolError::ExecutionFailed(format!(
                "MCP initialization error: {} (code {})",
                error.message, error.code
            )));
        }

        // Parse result
        let init_result: InitializeResult = response
            .result
            .ok_or_else(|| ToolError::ExecutionFailed("No result in initialize response".to_string()))
            .and_then(|r| {
                serde_json::from_value(r)
                    .map_err(|e| ToolError::ExecutionFailed(format!("Invalid initialize result: {}", e)))
            })?;

        // Send initialized notification
        tracing::debug!("[{}] Sending initialized notification...", self.server_name);
        let notification = McpRequest::initialized_notification();
        if let Err(e) = self.send_request(notification).await {
            tracing::warn!("[{}] Failed to send initialized notification: {}", self.server_name, e);
        }

        // Mark as initialized
        {
            let mut initialized = self.initialized.write().await;
            *initialized = true;
        }

        tracing::info!(
            "[{}] MCP client initialized (server: {}, protocol: {})",
            self.server_name,
            init_result.server_info.as_ref().map(|i| &i.name).unwrap_or(&"unknown".to_string()),
            init_result.protocol_version.as_ref().map(|p| p.as_str()).unwrap_or("unknown")
        );

        Ok(init_result)
    }

    /// List available tools from the MCP server.
    pub async fn list_tools(&self) -> Result<Vec<McpTool>, ToolError> {
        // Check cache
        {
            let cache = self.tools_cache.read().await;
            if let Some(ref tools) = *cache {
                tracing::debug!("[{}] Returning {} cached tools", self.server_name, tools.len());
                return Ok(tools.clone());
            }
        }

        // Ensure initialized
        self.initialize().await?;

        // Send list_tools request
        tracing::debug!("[{}] Sending tools/list request...", self.server_name);
        let request = McpRequest::list_tools(self.next_request_id());
        let response = self.send_request(request).await?;

        // Check for errors
        if let Some(error) = response.error {
            tracing::error!("[{}] tools/list error: {} (code {})", self.server_name, error.message, error.code);
            return Err(ToolError::ExecutionFailed(format!(
                "MCP error: {} (code {})",
                error.message, error.code
            )));
        }

        // Parse result
        let result: ListToolsResult = response
            .result
            .ok_or_else(|| ToolError::ExecutionFailed("No result in MCP response".to_string()))
            .and_then(|r| {
                serde_json::from_value(r)
                    .map_err(|e| ToolError::ExecutionFailed(format!("Invalid tools list: {}", e)))
            })?;

        // Cache the result
        {
            let mut cache = self.tools_cache.write().await;
            *cache = Some(result.tools.clone());
        }

        tracing::info!(
            "[{}] Listed {} tools: {}",
            self.server_name,
            result.tools.len(),
            result.tools.iter().map(|t| &t.name).cloned().collect::<Vec<_>>().join(", ")
        );

        Ok(result.tools)
    }

    /// Call a tool on the MCP server.
    pub async fn call_tool(
        &self,
        name: &str,
        arguments: serde_json::Value,
    ) -> Result<CallToolResult, ToolError> {
        // Strip null values from arguments
        let arguments = strip_top_level_nulls(arguments);

        // Try the call, with retry on session expiry
        let mut attempts = 0;
        loop {
            attempts += 1;

            // Ensure initialized
            self.initialize().await?;

            // Send call_tool request
            let request = McpRequest::call_tool(self.next_request_id(), name, arguments.clone());
            let response = self.send_request(request).await;

            // Check for HTTP-level errors (404, etc.) that indicate session expiry
            match response {
                Err(ref e) => {
                    let error_msg = e.to_string();
                    let is_session_error = error_msg.contains("Session")
                        || error_msg.contains("not found")
                        || error_msg.contains("404");

                    if is_session_error && attempts <= 2 {
                        tracing::warn!(
                            "[{}] Session expired (HTTP error), reinitializing... (attempt {})",
                            self.server_name,
                            attempts
                        );
                        // Reset initialized flag to force re-initialization
                        {
                            let mut initialized = self.initialized.write().await;
                            *initialized = false;
                        }
                        // Clear session on transport
                        self.transport.clear_session().await;
                        // Clear the tools cache
                        self.clear_cache().await;
                        continue;
                    }

                    return response.map(|_| unreachable!());
                }
                Ok(ref resp) => {
                    // Check for JSON-RPC level session expiry error
                    if let Some(ref error) = resp.error {
                        let is_session_error = error.message.contains("Session")
                            || error.message.contains("not initialized")
                            || error.message.contains("not found");

                        if is_session_error && attempts <= 2 {
                            tracing::warn!(
                                "[{}] Session expired (JSON-RPC error), reinitializing... (attempt {})",
                                self.server_name,
                                attempts
                            );
                            // Reset initialized flag to force re-initialization
                            {
                                let mut initialized = self.initialized.write().await;
                                *initialized = false;
                            }
                            // Clear session on transport
                            self.transport.clear_session().await;
                            // Clear the tools cache
                            self.clear_cache().await;
                            continue;
                        }

                        return Err(ToolError::ExecutionFailed(format!(
                            "MCP tool error: {} (code {})",
                            error.message, error.code
                        )));
                    }

                    // Parse result
                    return resp
                        .result
                        .clone()
                        .ok_or_else(|| ToolError::ExecutionFailed("No result in MCP response".to_string()))
                        .and_then(|r| {
                            serde_json::from_value(r)
                                .map_err(|e| ToolError::ExecutionFailed(format!("Invalid tool result: {}", e)))
                        });
                }
            }
        }
    }

    /// Clear the tools cache.
    pub async fn clear_cache(&self) {
        let mut cache = self.tools_cache.write().await;
        *cache = None;
    }

    /// Shut down the underlying transport.
    pub async fn shutdown(&self) -> Result<(), ToolError> {
        self.transport.shutdown().await
    }

    /// Cancel the current operation and reset the transport.
    /// For stdio transports, this kills the child process and re-spawns it.
    pub async fn cancel_and_reset(&self) -> Result<(), ToolError> {
        // Reset initialized flag
        {
            let mut initialized = self.initialized.write().await;
            *initialized = false;
        }
        // Clear tools cache
        self.clear_cache().await;
        // Call transport's cancel_and_reset
        self.transport.cancel_and_reset().await
    }

    /// Test the connection to the MCP server.
    pub async fn test_connection(&self) -> Result<(), ToolError> {
        self.initialize().await?;
        self.list_tools().await?;
        Ok(())
    }
}

impl Clone for McpClient {
    fn clone(&self) -> Self {
        Self {
            transport: self.transport.clone(),
            server_name: self.server_name.clone(),
            next_id: AtomicU64::new(self.next_id.load(Ordering::SeqCst)),
            tools_cache: RwLock::new(None),
            initialized: RwLock::new(false),
        }
    }
}

/// Remove top-level keys with null values.
///
/// LLMs often emit `"field": null` for optional parameters, but many MCP
/// servers reject explicit nulls for fields that should be absent.
fn strip_top_level_nulls(value: serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::Object(map) => {
            let filtered: serde_json::Map<String, serde_json::Value> = map
                .into_iter()
                .filter(|(_, v)| !v.is_null())
                .collect();
            serde_json::Value::Object(filtered)
        }
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_strip_top_level_nulls() {
        let input = serde_json::json!({
            "a": 1,
            "b": null,
            "c": "test"
        });
        let result = strip_top_level_nulls(input);
        assert_eq!(result["a"], 1);
        assert_eq!(result["c"], "test");
        assert!(result.get("b").is_none());
    }

    #[test]
    fn test_strip_top_level_nulls_preserves_nested() {
        let input = serde_json::json!({
            "a": { "nested": null }
        });
        let result = strip_top_level_nulls(input);
        // Nested null should be preserved
        assert_eq!(result["a"]["nested"], serde_json::Value::Null);
    }

    #[test]
    fn test_strip_top_level_nulls_non_object() {
        let input = serde_json::json!([1, null, 3]);
        let result = strip_top_level_nulls(input.clone());
        // Non-object should pass through unchanged
        assert_eq!(result, input);
    }

    #[test]
    fn test_new_http_client() {
        let client = McpClient::new_http("test", "http://localhost:8080");
        assert_eq!(client.server_name(), "test");
    }
}