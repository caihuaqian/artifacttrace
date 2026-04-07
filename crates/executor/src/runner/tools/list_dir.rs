//! List directory tool.

use std::time::Instant;

use async_trait::async_trait;

use crate::runner::tool::{Tool, ToolError, ToolOutput, optional_str};
use crate::runner::RunnerContext;

/// Maximum number of entries to return
const MAX_ENTRIES: usize = 500;

/// Tool for listing directory contents.
pub struct ListDirTool;

impl ListDirTool {
    pub fn new() -> Self {
        Self
    }
}

impl Default for ListDirTool {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Tool for ListDirTool {
    fn name(&self) -> &str {
        "list_dir"
    }

    fn description(&self) -> &str {
        "List the contents of a directory. Returns a list of files and subdirectories with their types and sizes. Maximum 500 entries."
    }

    fn parameters_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "path": {
                    "type": "string",
                    "description": "Path to the directory to list. Defaults to current working directory."
                },
                "recursive": {
                    "type": "boolean",
                    "description": "Whether to list contents recursively. Defaults to false."
                }
            },
            "required": []
        })
    }

    async fn execute(
        &self,
        params: serde_json::Value,
        ctx: &RunnerContext,
    ) -> Result<ToolOutput, ToolError> {
        let start = Instant::now();

        let path_str = optional_str(&params, "path").unwrap_or(".");
        let recursive = params.get("recursive")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        let path = ctx.resolve_path(path_str);

        tracing::debug!(path = %path.display(), recursive, "Listing directory");

        if !path.exists() {
            return Err(ToolError::FileNotFound(path.display().to_string()));
        }

        if !path.is_dir() {
            return Err(ToolError::ExecutionFailed(format!(
                "Path is not a directory: {}",
                path.display()
            )));
        }

        let mut entries = Vec::new();
        let mut truncated = false;

        fn collect_entries(
            dir: &std::path::Path,
            entries: &mut Vec<serde_json::Value>,
            base: &std::path::Path,
            recursive: bool,
            truncated: &mut bool,
        ) -> Result<(), std::io::Error> {
            let mut dirs: Vec<_> = std::fs::read_dir(dir)?.filter_map(|e| e.ok()).collect();
            dirs.sort_by(|a, b| {
                let a_name = a.file_name().to_string_lossy().to_string();
                let b_name = b.file_name().to_string_lossy().to_string();
                a_name.cmp(&b_name)
            });

            for entry in dirs {
                // Check if we've reached the limit
                if entries.len() >= MAX_ENTRIES {
                    *truncated = true;
                    return Ok(());
                }

                let entry_path = entry.path();
                let relative = entry_path.strip_prefix(base).unwrap_or(&entry_path);
                let metadata = entry.metadata()?;

                let is_dir = metadata.is_dir();
                let is_file = metadata.is_file();
                let size = if is_file { metadata.len() } else { 0 };

                let file_name = entry.file_name().to_string_lossy().to_string();
                let relative_str = relative.to_string_lossy().to_string();

                entries.push(serde_json::json!({
                    "name": file_name,
                    "path": relative_str,
                    "type": if is_dir { "directory" } else { "file" },
                    "size": size
                }));

                if recursive && is_dir && !file_name.starts_with('.') {
                    collect_entries(&entry_path, entries, base, recursive, truncated)?;
                }
            }
            Ok(())
        }

        collect_entries(&path, &mut entries, &path, recursive, &mut truncated)
            .map_err(|e| ToolError::ExecutionFailed(format!("Failed to read directory: {}", e)))?;

        let duration = start.elapsed();

        Ok(ToolOutput::success(
            serde_json::json!({
                "path": path_str,
                "entries": entries,
                "total": entries.len(),
                "truncated": truncated
            }),
            duration,
        ))
    }
}