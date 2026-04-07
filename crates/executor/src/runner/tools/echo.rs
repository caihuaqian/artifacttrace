//! Echo tool for testing and debugging.

use std::time::Instant;

use async_trait::async_trait;

use crate::runner::tool::{Tool, ToolError, ToolOutput, require_str};
use crate::runner::RunnerContext;

/// Simple echo tool for testing.
pub struct EchoTool;

impl EchoTool {
    pub fn new() -> Self {
        Self
    }
}

impl Default for EchoTool {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Tool for EchoTool {
    fn name(&self) -> &str {
        "echo"
    }

    fn description(&self) -> &str {
        "Echo back the input message. Useful for testing the tool system."
    }

    fn parameters_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "message": {
                    "type": "string",
                    "description": "The message to echo back"
                }
            },
            "required": ["message"]
        })
    }

    async fn execute(
        &self,
        params: serde_json::Value,
        _ctx: &RunnerContext,
    ) -> Result<ToolOutput, ToolError> {
        let start = Instant::now();
        let message = require_str(&params, "message")?;

        Ok(ToolOutput::success(
            serde_json::json!({
                "message": message
            }),
            start.elapsed(),
        ))
    }
}