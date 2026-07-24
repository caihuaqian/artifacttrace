//! Read a persistent summary for a file.

use std::sync::Arc;

use artifacttrace_file_memory::{FileMemoryService, SummarySource};
use async_trait::async_trait;

use crate::tool::{require_str, soft_error_param, Tool};
use crate::tool_context::ToolContext;

use super::file_path::resolve_file;

pub struct ReadSummaryTool {
    file_memory: Arc<FileMemoryService>,
}

impl ReadSummaryTool {
    pub fn new(file_memory: Arc<FileMemoryService>) -> Self {
        Self { file_memory }
    }
}

#[async_trait]
impl Tool for ReadSummaryTool {
    fn name(&self) -> &str {
        "read_summary"
    }

    fn description(&self) -> &str {
        "Read a concise persistent summary without returning the full file. Use this proactively for initial exploration, when revisiting a file from an earlier task or stage, and when deciding whether exact source text is needed. Use read_file for exact wording, quotations, line citations, numerical results, experimental conditions, editing, or other source-level verification. Recommended workflow: inspect candidate files with read_summary, then use read_file only for files or passages requiring precise verification."
    }

    fn parameters_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "path": {
                    "type": "string",
                    "description": "Path to the file to summarize. Can be absolute or relative to workspace root."
                }
            },
            "required": ["path"]
        })
    }

    async fn execute(&self, params: serde_json::Value, ctx: Arc<ToolContext>) {
        let path = match require_str(&params, "path") {
            Ok(path) => path,
            Err(error) => {
                ctx.complete(soft_error_param(error.to_string()).result);
                return;
            }
        };
        let base_dir = ctx.task_dir.as_ref().unwrap_or(&ctx.workspace_root);
        let resolved = match resolve_file(base_dir, path) {
            Ok(resolved) => resolved,
            Err(error) => {
                ctx.fail(error);
                return;
            }
        };
        let canonical = match tokio::fs::canonicalize(&resolved.path).await {
            Ok(path) => path,
            Err(error) => {
                ctx.fail(format!("Failed to canonicalize file path: {error}"));
                return;
            }
        };
        let summary = match self
            .file_memory
            .get_or_generate_summary(&canonical, &ctx.agent_id, &ctx.run_id)
            .await
        {
            Ok(summary) => summary,
            Err(error) => {
                ctx.fail(format!("Failed to read file summary: {error}"));
                return;
            }
        };
        let source = match summary.source {
            SummarySource::Cache => "cache",
            SummarySource::Generated => "generated",
        };

        ctx.record_input_file_ref(canonical.to_string_lossy().into_owned());
        ctx.complete(serde_json::json!({
            "path": resolved.matched_path,
            "summary": summary.summary,
            "source": source,
            "facet_count": summary.facet_count,
        }));
    }
}
