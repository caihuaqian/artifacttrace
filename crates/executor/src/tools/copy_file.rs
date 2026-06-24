//! Copy file tool.

use std::sync::Arc;

use std::time::Instant;

use async_trait::async_trait;

use crate::tool::{Tool, require_str};
use crate::tool_context::ToolContext;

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
        ctx: Arc<ToolContext>,
    ) {
        let start = Instant::now();

        let source_str = match require_str(&params, "source") {
            Ok(s) => s,
            Err(e) => {
                ctx.fail(e.to_string());
                return;
            }
        };
        let dest_str = match require_str(&params, "destination") {
            Ok(d) => d,
            Err(e) => {
                ctx.fail(e.to_string());
                return;
            }
        };
        let overwrite = params.get("overwrite")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        let source = ctx.resolve_path(source_str);
        let dest = ctx.resolve_path(dest_str);

        tracing::info!(source = %source.display(), dest = %dest.display(), overwrite, "Copying file");

        if !source.exists() {
            ctx.fail(format!("Source not found: {}", source.display()));
            return;
        }

        if !source.is_file() {
            ctx.fail(format!("Source is not a file: {}", source.display()));
            return;
        }

        if dest.exists() && !overwrite {
            ctx.fail(format!(
                "Destination already exists: {}. Use overwrite=true to overwrite.",
                dest.display()
            ));
            return;
        }

        // Create parent directories if needed
        if let Some(parent) = dest.parent() {
            if !parent.exists() {
                if let Err(e) = tokio::fs::create_dir_all(parent).await {
                    ctx.fail(format!("Failed to create parent directory: {}", e));
                    return;
                }
            }
        }

        if let Err(e) = tokio::fs::copy(&source, &dest).await {
            ctx.fail(format!("Failed to copy: {}", e));
            return;
        }

        let _duration = start.elapsed();

        ctx.complete(serde_json::json!({
            "source": source_str,
            "destination": dest_str,
            "copied": true
        }));
    }
}