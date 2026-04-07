//! Move/rename file tool.

use std::time::Instant;

use async_trait::async_trait;

use crate::runner::tool::{Tool, ToolError, ToolOutput, require_str};
use crate::runner::RunnerContext;

/// Tool for moving or renaming files and directories.
pub struct MoveFileTool;

impl MoveFileTool {
    pub fn new() -> Self {
        Self
    }
}

impl Default for MoveFileTool {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Tool for MoveFileTool {
    fn name(&self) -> &str {
        "move_file"
    }

    fn description(&self) -> &str {
        "Move or rename a file or directory. Works like 'mv' command."
    }

    fn parameters_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "source": {
                    "type": "string",
                    "description": "Path to the source file or directory"
                },
                "destination": {
                    "type": "string",
                    "description": "Destination path"
                }
            },
            "required": ["source", "destination"]
        })
    }

    async fn execute(
        &self,
        params: serde_json::Value,
        ctx: &RunnerContext,
    ) -> Result<ToolOutput, ToolError> {
        let start = Instant::now();

        let source_str = require_str(&params, "source")?;
        let dest_str = require_str(&params, "destination")?;

        let source = ctx.resolve_path(source_str);
        let dest = ctx.resolve_path(dest_str);

        tracing::info!(source = %source.display(), dest = %dest.display(), "Moving file/directory");

        if !source.exists() {
            return Err(ToolError::FileNotFound(source.display().to_string()));
        }

        // Create parent directories if needed
        if let Some(parent) = dest.parent() {
            if !parent.exists() {
                tokio::fs::create_dir_all(parent)
                    .await
                    .map_err(|e| ToolError::ExecutionFailed(format!("Failed to create parent directory: {}", e)))?;
            }
        }

        tokio::fs::rename(&source, &dest)
            .await
            .map_err(|e| ToolError::ExecutionFailed(format!("Failed to move: {}", e)))?;

        let duration = start.elapsed();

        Ok(ToolOutput::success(
            serde_json::json!({
                "source": source_str,
                "destination": dest_str,
                "moved": true
            }),
            duration,
        ))
    }
}