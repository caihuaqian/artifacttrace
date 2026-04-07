//! Copy file tool.

use std::time::Instant;

use async_trait::async_trait;

use crate::runner::tool::{Tool, ToolError, ToolOutput, require_str, optional_str};
use crate::runner::RunnerContext;

/// Tool for copying files.
pub struct CopyFileTool;

impl CopyFileTool {
    pub fn new() -> Self {
        Self
    }
}

impl Default for CopyFileTool {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Tool for CopyFileTool {
    fn name(&self) -> &str {
        "copy_file"
    }

    fn description(&self) -> &str {
        "Copy a file to a new location. Works like 'cp' command."
    }

    fn parameters_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "source": {
                    "type": "string",
                    "description": "Path to the source file"
                },
                "destination": {
                    "type": "string",
                    "description": "Destination path"
                },
                "overwrite": {
                    "type": "boolean",
                    "description": "Overwrite destination if it exists. Defaults to false."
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
        let overwrite = params.get("overwrite")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        let source = ctx.resolve_path(source_str);
        let dest = ctx.resolve_path(dest_str);

        tracing::info!(source = %source.display(), dest = %dest.display(), overwrite, "Copying file");

        if !source.exists() {
            return Err(ToolError::FileNotFound(source.display().to_string()));
        }

        if !source.is_file() {
            return Err(ToolError::ExecutionFailed(format!(
                "Source is not a file: {}",
                source.display()
            )));
        }

        if dest.exists() && !overwrite {
            return Err(ToolError::ExecutionFailed(format!(
                "Destination already exists: {}. Use overwrite=true to overwrite.",
                dest.display()
            )));
        }

        // Create parent directories if needed
        if let Some(parent) = dest.parent() {
            if !parent.exists() {
                tokio::fs::create_dir_all(parent)
                    .await
                    .map_err(|e| ToolError::ExecutionFailed(format!("Failed to create parent directory: {}", e)))?;
            }
        }

        tokio::fs::copy(&source, &dest)
            .await
            .map_err(|e| ToolError::ExecutionFailed(format!("Failed to copy: {}", e)))?;

        let duration = start.elapsed();

        Ok(ToolOutput::success(
            serde_json::json!({
                "source": source_str,
                "destination": dest_str,
                "copied": true
            }),
            duration,
        ))
    }
}