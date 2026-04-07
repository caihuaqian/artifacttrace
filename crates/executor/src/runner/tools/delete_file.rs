//! Delete file/directory tool.

use std::time::Instant;

use async_trait::async_trait;

use crate::runner::tool::{Tool, ToolError, ToolOutput, require_str};
use crate::runner::RunnerContext;

/// Tool for deleting files or directories.
pub struct DeleteFileTool;

impl DeleteFileTool {
    pub fn new() -> Self {
        Self
    }
}

impl Default for DeleteFileTool {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Tool for DeleteFileTool {
    fn name(&self) -> &str {
        "delete_file"
    }

    fn description(&self) -> &str {
        "Delete a file or directory. Use with caution as this operation is irreversible."
    }

    fn parameters_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "path": {
                    "type": "string",
                    "description": "Path to the file or directory to delete"
                },
                "recursive": {
                    "type": "boolean",
                    "description": "For directories, delete recursively. Required for non-empty directories."
                }
            },
            "required": ["path"]
        })
    }

    async fn execute(
        &self,
        params: serde_json::Value,
        ctx: &RunnerContext,
    ) -> Result<ToolOutput, ToolError> {
        let start = Instant::now();

        let path_str = require_str(&params, "path")?;
        let recursive = params.get("recursive")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        let path = ctx.resolve_path(path_str);

        tracing::info!(path = %path.display(), recursive, "Deleting file/directory");

        if !path.exists() {
            return Err(ToolError::FileNotFound(path.display().to_string()));
        }

        let is_dir = path.is_dir();

        if is_dir {
            if recursive {
                tokio::fs::remove_dir_all(&path)
                    .await
                    .map_err(|e| ToolError::ExecutionFailed(format!("Failed to delete directory: {}", e)))?;
            } else {
                tokio::fs::remove_dir(&path)
                    .await
                    .map_err(|e| ToolError::ExecutionFailed(format!("Failed to delete directory (may not be empty, use recursive=true): {}", e)))?;
            }
        } else {
            tokio::fs::remove_file(&path)
                .await
                .map_err(|e| ToolError::ExecutionFailed(format!("Failed to delete file: {}", e)))?;
        }

        let duration = start.elapsed();

        Ok(ToolOutput::success(
            serde_json::json!({
                "path": path_str,
                "type": if is_dir { "directory" } else { "file" },
                "deleted": true
            }),
            duration,
        ))
    }
}