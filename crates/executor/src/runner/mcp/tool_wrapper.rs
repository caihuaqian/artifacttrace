//! MCP Tool wrapper that implements ArtifactTrace's Tool trait.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;

use super::client::McpClient;
use super::protocol::McpTool;
use crate::runner::tool::{Tool, ToolError, ToolOutput};
use crate::runner::RunnerContext;

/// Wrapper that implements Tool for an MCP tool.
pub struct McpToolWrapper {
    /// The MCP tool definition.
    pub tool: McpTool,
    /// Prefixed tool name (server_name_tool_name).
    pub prefixed_name: String,
    /// Reference to the MCP client.
    pub client: Arc<McpClient>,
}

impl McpToolWrapper {
    /// Create a new tool wrapper.
    pub fn new(tool: McpTool, server_name: &str, client: Arc<McpClient>) -> Self {
        let prefixed_name = format!("{}_{}", server_name, tool.name);
        Self {
            tool,
            prefixed_name,
            client,
        }
    }
}

#[async_trait]
impl Tool for McpToolWrapper {
    fn name(&self) -> &str {
        &self.prefixed_name
    }

    fn source(&self) -> &str {
        "mcp"
    }

    fn description(&self) -> &str {
        &self.tool.description
    }

    fn parameters_schema(&self) -> serde_json::Value {
        self.tool.input_schema.clone()
    }

    async fn execute(
        &self,
        params: serde_json::Value,
        _ctx: &RunnerContext,
    ) -> Result<ToolOutput, ToolError> {
        let start = std::time::Instant::now();

        // Call the MCP tool
        let result = self.client.call_tool(&self.tool.name, params).await?;

        // Convert content to text
        let content = result.to_text();

        // Check for error
        if result.is_error {
            return Err(ToolError::ExecutionFailed(content));
        }

        Ok(ToolOutput::text(content, start.elapsed()))
    }

    fn execution_timeout(&self) -> Duration {
        // MCP tools may take longer, give them 5 minutes
        Duration::from_secs(300)
    }

    fn cancel(&self) {
        // For MCP tools, we need to cancel and reset the transport
        // This is done asynchronously, but cancel() is sync, so we spawn a task
        let client = Arc::clone(&self.client);
        tokio::spawn(async move {
            if let Err(e) = client.cancel_and_reset().await {
                tracing::error!("Failed to cancel MCP tool: {}", e);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runner::mcp::protocol::default_input_schema;

    fn create_test_tool() -> McpTool {
        McpTool {
            name: "read_file".to_string(),
            description: "Read a file".to_string(),
            input_schema: default_input_schema(),
            annotations: None,
        }
    }

    #[test]
    fn test_tool_name_prefixing() {
        let tool = create_test_tool();
        // We can't easily create a real McpClient without a transport,
        // so we just test the name logic
        let prefixed = format!("{}_{}", "filesystem", tool.name);
        assert_eq!(prefixed, "filesystem_read_file");
    }

    #[test]
    fn test_tool_description() {
        let tool = create_test_tool();
        assert_eq!(tool.description, "Read a file");
    }

    #[test]
    fn test_tool_input_schema() {
        let tool = create_test_tool();
        assert_eq!(tool.input_schema["type"], "object");
    }
}