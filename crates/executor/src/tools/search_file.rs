//! Search file content tool (grep).

use std::sync::Arc;

use std::time::Instant;

use async_trait::async_trait;

use crate::tool::{Tool, require_str, optional_str};
use crate::tool_context::ToolContext;

/// Tool for searching content in files (like grep).
pub struct SearchFileTool;

impl SearchFileTool {
    pub fn new() -> Self {
        Self
    }
}

impl Default for SearchFileTool {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Tool for SearchFileTool {
    fn name(&self) -> &str {
        "search_file"
    }

    fn description(&self) -> &str {
        "Search for a pattern in files. Similar to grep command. Returns matching lines with file paths."
    }

    fn parameters_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "pattern": {
                    "type": "string",
                    "description": "The pattern to search for (supports regex)"
                },
                "path": {
                    "type": "string",
                    "description": "Path to file or directory to search in. Defaults to current directory."
                },
                "file_pattern": {
                    "type": "string",
                    "description": "Glob pattern to filter files (e.g., '*.rs', '*.md'). Defaults to all files."
                },
                "case_sensitive": {
                    "type": "boolean",
                    "description": "Whether the search is case sensitive. Defaults to true."
                },
                "max_results": {
                    "type": "integer",
                    "description": "Maximum number of results to return. Defaults to 100."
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
        let file_pattern = optional_str(&params, "file_pattern");
        let case_sensitive = params.get("case_sensitive")
            .and_then(|v| v.as_bool())
            .unwrap_or(true);
        let max_results = optional_str(&params, "max_results")
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(100);

        let search_path = ctx.resolve_path(path_str);

        tracing::debug!(pattern, path = %search_path.display(), "Searching files");

        if !search_path.exists() {
            ctx.fail(format!("Path not found: {}", search_path.display()));
            return;
        }

        let regex = if case_sensitive {
            regex::Regex::new(pattern)
        } else {
            regex::RegexBuilder::new(pattern)
                .case_insensitive(true)
                .build()
        };

        let regex = match regex {
            Ok(r) => r,
            Err(e) => {
                ctx.fail(format!("Invalid regex pattern: {}", e));
                return;
            }
        };

        let mut results = Vec::new();

        fn search_in_file(
            file_path: &std::path::Path,
            regex: &regex::Regex,
            results: &mut Vec<serde_json::Value>,
            max_results: usize,
        ) -> Result<(), std::io::Error> {
            let content = std::fs::read_to_string(file_path)?;
            for (line_num, line) in content.lines().enumerate() {
                if results.len() >= max_results {
                    break;
                }
                if regex.is_match(line) {
                    results.push(serde_json::json!({
                        "file": file_path.to_string_lossy(),
                        "line": line_num + 1,
                        "content": line
                    }));
                }
            }
            Ok(())
        }

        fn search_in_dir(
            dir: &std::path::Path,
            regex: &regex::Regex,
            results: &mut Vec<serde_json::Value>,
            file_pattern: Option<&str>,
            max_results: usize,
        ) -> Result<(), std::io::Error> {
            for entry in std::fs::read_dir(dir)? {
                if results.len() >= max_results {
                    break;
                }
                let entry = entry?;
                let path = entry.path();

                // Skip hidden directories
                if path.file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| n.starts_with('.'))
                    .unwrap_or(false)
                {
                    continue;
                }

                if path.is_dir() {
                    search_in_dir(&path, regex, results, file_pattern, max_results)?;
                } else if path.is_file() {
                    // Check file pattern
                    let matches_pattern = if let Some(pattern) = file_pattern {
                        let pattern = glob::Pattern::new(pattern).ok();
                        pattern.as_ref()
                            .and_then(|p| path.file_name().and_then(|n| n.to_str()).map(|n| p.matches(n)))
                            .unwrap_or(false)
                    } else {
                        true
                    };

                    if matches_pattern {
                        let _ = search_in_file(&path, regex, results, max_results);
                    }
                }
            }
            Ok(())
        }

        if search_path.is_file() {
            if let Err(e) = search_in_file(&search_path, &regex, &mut results, max_results) {
                ctx.fail(format!("Failed to search file: {}", e));
                return;
            }
        } else {
            if let Err(e) = search_in_dir(&search_path, &regex, &mut results, file_pattern.as_deref(), max_results) {
                ctx.fail(format!("Failed to search directory: {}", e));
                return;
            }
        }

        let _duration = start.elapsed();

        ctx.complete(serde_json::json!({
            "pattern": pattern,
            "path": path_str,
            "matches": results,
            "total": results.len(),
            "truncated": results.len() >= max_results
        }));
    }
}