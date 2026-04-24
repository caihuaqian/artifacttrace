//! Move/rename file tool.

use std::sync::Arc;

use std::time::Instant;

use async_trait::async_trait;

use crate::tool::{Tool, require_str, soft_error_param};
use crate::tool_context::ToolContext;
use artifacttrace_workspace::{FuzzyMatchResult, fuzzy_match_path};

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
        ctx: Arc<ToolContext>,
    ) {
        let start = Instant::now();

        // Get parameters - return soft error for missing params
        let source_str = match require_str(&params, "source") {
            Ok(s) => s,
            Err(e) => {
                ctx.complete(soft_error_param(e.to_string()).result);
                return;
            }
        };
        let dest_str = match require_str(&params, "destination") {
            Ok(d) => d,
            Err(e) => {
                ctx.complete(soft_error_param(e.to_string()).result);
                return;
            }
        };

        // source 需要模糊匹配（找到源文件）
        let base_dir = ctx.task_dir.as_ref().unwrap_or(&ctx.workspace_root);
        let source_match = fuzzy_match_path(base_dir, source_str);

        tracing::info!(
            "[MoveFile] source fuzzy_match: original={}, matched={}, is_fuzzy={}",
            source_str,
            source_match.matched_path_str().unwrap_or("none"),
            source_match.is_fuzzy()
        );

        let source = match source_match.matched_path() {
            Some(p) => p.clone(),
            None => {
                ctx.fail(format!("Source not found: {}", source_str));
                return;
            }
        };

        let matched_source_str = source_match.matched_path_str().unwrap_or(source_str).to_string();

        // destination 不需要模糊匹配（目标路径由用户指定）
        let dest = ctx.resolve_path(dest_str);

        tracing::info!(source = %source.display(), dest = %dest.display(), "Moving file/directory");

        if !source.exists() {
            ctx.fail(format!("Source not found: {}", source.display()));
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

        if let Err(e) = tokio::fs::rename(&source, &dest).await {
            ctx.fail(format!("Failed to move: {}", e));
            return;
        }

        let duration = start.elapsed();

        let mut result = serde_json::json!({
            "source": matched_source_str,
            "destination": dest_str,
            "moved": true
        });

        if source_match.is_fuzzy() {
            result["fuzzy_matched"] = serde_json::json!(true);
            result["original_source"] = serde_json::json!(source_str);
            if let Some(hint) = source_match.hint(source_str) {
                result["fuzzy_hint"] = serde_json::json!(hint);
            }
        }

        ctx.complete(result);
    }
}