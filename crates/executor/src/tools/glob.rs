//! Glob pattern file finder tool.

use std::sync::Arc;

use std::time::Instant;

use async_trait::async_trait;

use crate::tool::{Tool, require_str, optional_str};
use crate::tool_context::ToolContext;

/// Tool for finding files using glob patterns.
pub struct GlobTool;

impl GlobTool {
    pub fn new() -> Self {
        Self
    }
}

impl Default for GlobTool {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Tool for GlobTool {
    fn name(&self) -> &str {
        "glob"
    }

    fn description(&self) -> &str {
        "Find files matching a glob pattern. Returns a list of matching file paths."
    }

    fn parameters_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "pattern": {
                    "type": "string",
                    "description": "Glob pattern to match files (e.g., '**/*.rs', 'src/**/*.ts')"
                },
                "path": {
                    "type": "string",
                    "description": "Base directory to search in. Defaults to current directory."
                },
                "max_results": {
                    "type": "integer",
                    "description": "Maximum number of results to return. Defaults to 1000."
                }
            },
            "required": ["pattern"]
        })
    }

    async fn execute(
        &self,
        params: serde_json::Value,
        ctx: Arc<ToolContext>,
    ) {
        let start = Instant::now();

        let pattern = match require_str(&params, "pattern") {
            Ok(p) => p,
            Err(e) => {
                ctx.fail(e.to_string());
                return;
            }
        };
        let path_str = optional_str(&params, "path").unwrap_or(".");
        let max_results = optional_str(&params, "max_results")
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(1000);

        let base_path = ctx.resolve_path(path_str);

        tracing::debug!(pattern, path = %base_path.display(), "Globbing files");

        if !base_path.exists() {
            ctx.fail(format!("Path not found: {}", base_path.display()));
            return;
        }

        let mut results = Vec::new();

        // Use walkdir for glob pattern matching
        let walker = walkdir::WalkDir::new(&base_path)
            .follow_links(false)
            .into_iter()
            .filter_entry(|e| {
                // Skip hidden directories
                !e.file_name()
                    .to_str()
                    .map(|s| s.starts_with('.'))
                    .unwrap_or(false)
            });

        let glob_pattern = match glob::Pattern::new(pattern) {
            Ok(p) => p,
            Err(e) => {
                ctx.fail(format!("Invalid glob pattern: {}", e));
                return;
            }
        };

        for entry in walker.take(max_results * 2) { // Take more to account for directories
            let entry = match entry {
                Ok(e) => e,
                Err(e) => {
                    ctx.fail(format!("Walk error: {}", e));
                    return;
                }
            };
            if !entry.file_type().is_file() {
                continue;
            }

            let relative = entry.path().strip_prefix(&base_path)
                .unwrap_or(entry.path());

            if glob_pattern.matches(relative.to_str().unwrap_or("")) {
                let metadata = entry.metadata().ok();
                results.push(serde_json::json!({
                    "path": relative.to_string_lossy(),
                    "size": metadata.as_ref().map(|m| m.len()).unwrap_or(0)
                }));

                if results.len() >= max_results {
                    break;
                }
            }
        }

        let _duration = start.elapsed();

        ctx.complete(serde_json::json!({
            "pattern": pattern,
            "base_path": path_str,
            "files": results,
            "total": results.len(),
            "truncated": results.len() >= max_results
        }));
    }
}