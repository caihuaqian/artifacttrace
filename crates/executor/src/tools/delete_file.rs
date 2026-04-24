//! Delete file/directory tool.

use std::sync::Arc;

use std::time::Instant;

use async_trait::async_trait;

use crate::tool::{Tool, require_str, soft_error_param};
use crate::tool_context::ToolContext;
use artifacttrace_workspace::{FuzzyMatchResult, fuzzy_match_path};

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
        ctx: Arc<ToolContext>,
    ) {
        let start = Instant::now();

        // Get path parameter - return soft error for missing params
        let path_str = match require_str(&params, "path") {
            Ok(s) => s,
            Err(e) => {
                ctx.complete(soft_error_param(e.to_string()).result);
                return;
            }
        };
        let recursive = params.get("recursive")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        // 三阶段模糊匹配
        let base_dir = ctx.task_dir.as_ref().unwrap_or(&ctx.workspace_root);
        let match_result = fuzzy_match_path(base_dir, path_str);

        tracing::info!(
            "[DeleteFile] fuzzy_match result: original={}, matched={}, is_fuzzy={}",
            path_str,
            match_result.matched_path_str().unwrap_or("none"),
            match_result.is_fuzzy()
        );

        let path = match match_result.matched_path() {
            Some(p) => p.clone(),
            None => {
                ctx.fail(format!("File not found: {}", path_str));
                return;
            }
        };

        let matched_path_str = match_result.matched_path_str().unwrap_or(path_str).to_string();

        tracing::info!(path = %path.display(), recursive, "Deleting file/directory");

        if !path.exists() {
            ctx.fail(format!("File not found: {}", path.display()));
            return;
        }

        let is_dir = path.is_dir();

        if is_dir {
            if recursive {
                if let Err(e) = tokio::fs::remove_dir_all(&path).await {
                    ctx.fail(format!("Failed to delete directory: {}", e));
                    return;
                }
            } else {
                if let Err(e) = tokio::fs::remove_dir(&path).await {
                    ctx.fail(format!("Failed to delete directory (may not be empty, use recursive=true): {}", e));
                    return;
                }
            }
        } else {
            if let Err(e) = tokio::fs::remove_file(&path).await {
                ctx.fail(format!("Failed to delete file: {}", e));
                return;
            }
        }

        let duration = start.elapsed();

        let mut result = serde_json::json!({
            "path": matched_path_str,
            "type": if is_dir { "directory" } else { "file" },
            "deleted": true
        });

        if match_result.is_fuzzy() {
            result["fuzzy_matched"] = serde_json::json!(true);
            result["original_path"] = serde_json::json!(path_str);
            if let Some(hint) = match_result.hint(path_str) {
                result["fuzzy_hint"] = serde_json::json!(hint);
            }
        }

        ctx.complete(result);
    }
}