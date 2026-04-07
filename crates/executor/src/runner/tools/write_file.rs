//! Write file tool.

use std::time::Instant;

use async_trait::async_trait;

use crate::runner::tool::{Tool, ToolError, ToolOutput, require_str, optional_str};
use crate::runner::RunnerContext;
use artifacttrace_workspace::find_available_path;

/// Maximum content size to write (5MB)
const MAX_WRITE_SIZE: usize = 5 * 1024 * 1024;

/// Tool for writing file contents.
pub struct WriteFileTool;

impl WriteFileTool {
    pub fn new() -> Self {
        Self
    }
}

impl Default for WriteFileTool {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Tool for WriteFileTool {
    fn name(&self) -> &str {
        "write_file"
    }

    fn description(&self) -> &str {
        "Write content to a file. Creates the file if it doesn't exist, overwrites if it does. Creates parent directories if needed."
    }

    fn parameters_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "path": {
                    "type": "string",
                    "description": "Path to the file to write. Can be absolute or relative to workspace root."
                },
                "content": {
                    "type": "string",
                    "description": "Content to write to the file."
                },
                "mode": {
                    "type": "string",
                    "enum": ["write", "append"],
                    "description": "Write mode: 'write' to overwrite, 'append' to add to end (default: write)"
                }
            },
            "required": ["path", "content"]
        })
    }

    async fn execute(
        &self,
        params: serde_json::Value,
        ctx: &RunnerContext,
    ) -> Result<ToolOutput, ToolError> {
        let start = Instant::now();

        // Get parameters
        let mut path_str = require_str(&params, "path")?;
        let content = require_str(&params, "content")?;
        let mode = optional_str(&params, "mode").unwrap_or("write");

        // Check content size
        if content.len() > MAX_WRITE_SIZE {
            return Err(ToolError::ExecutionFailed(format!(
                "Content too large ({} bytes, max {} bytes). Consider writing in smaller chunks.",
                content.len(),
                MAX_WRITE_SIZE
            )));
        }

        // Check if the target file is an artifact (protected)
        // Only check for write mode, not append
        let mut redirected = false;
        let mut new_path_str = String::new();
        if mode == "write" {
            if let Some(_relative_path) = ctx.check_artifact(path_str) {
                // File is an artifact, need to redirect
                // Get existing files in the directory to find available path
                let existing_files = get_existing_files_in_dir(&ctx.resolve_path(path_str).parent().unwrap_or(&ctx.workspace_root));

                new_path_str = find_available_path(path_str, &existing_files);
                tracing::info!(
                    original = %path_str,
                    redirected = %new_path_str,
                    "Artifact protected, redirecting write"
                );
                path_str = &new_path_str;
                redirected = true;
            }
        }

        let path = ctx.resolve_path(path_str);

        tracing::debug!(path = %path.display(), mode = %mode, "Writing file");

        // Create parent directories if needed
        if let Some(parent) = path.parent() {
            if !parent.exists() {
                tokio::fs::create_dir_all(parent)
                    .await
                    .map_err(|e| ToolError::ExecutionFailed(format!("Failed to create directories: {}", e)))?;
            }
        }

        // Write or append
        let bytes_written = if mode == "append" {
            // Check if file exists for appending
            if !path.exists() {
                // Create the file first
                tokio::fs::write(&path, content)
                    .await
                    .map_err(|e| ToolError::ExecutionFailed(format!("Failed to write file: {}", e)))?;
                content.len()
            } else {
                // Append to existing file
                use tokio::io::AsyncWriteExt;
                let mut file = tokio::fs::OpenOptions::new()
                    .append(true)
                    .open(&path)
                    .await
                    .map_err(|e| ToolError::ExecutionFailed(format!("Failed to open file for append: {}", e)))?;

                file.write_all(content.as_bytes())
                    .await
                    .map_err(|e| ToolError::ExecutionFailed(format!("Failed to append to file: {}", e)))?;

                content.len()
            }
        } else {
            // Write (overwrite)
            tokio::fs::write(&path, content)
                .await
                .map_err(|e| ToolError::ExecutionFailed(format!("Failed to write file: {}", e)))?;
            content.len()
        };

        let duration = start.elapsed();

        let mut result = serde_json::json!({
            "path": path_str,
            "bytes_written": bytes_written,
            "mode": mode
        });

        if redirected {
            result["artifact_redirected"] = serde_json::json!(true);
            result["message"] = serde_json::json!("File was protected as artifact, wrote to new path instead");
        }

        Ok(ToolOutput::success(result, duration))
    }
}

/// Get list of existing files in a directory
fn get_existing_files_in_dir(dir: &std::path::Path) -> Vec<String> {
    let mut files = Vec::new();

    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            if let Some(name) = entry.file_name().to_str() {
                files.push(name.to_string());
            }
        }
    }

    files
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[tokio::test]
    async fn test_write_file_create() {
        let temp_dir = TempDir::new().unwrap();
        let ctx = RunnerContext::new("run-1", "step-1", "agent-1", temp_dir.path().to_path_buf());
        let tool = WriteFileTool::new();

        let params = serde_json::json!({
            "path": "new_file.txt",
            "content": "Hello, World!"
        });

        let result = tool.execute(params, &ctx).await.unwrap();
        assert!(result.result["bytes_written"].as_u64().unwrap() > 0);

        // Verify file was created
        let content = tokio::fs::read_to_string(temp_dir.path().join("new_file.txt"))
            .await
            .unwrap();
        assert_eq!(content, "Hello, World!");
    }

    #[tokio::test]
    async fn test_write_file_creates_directories() {
        let temp_dir = TempDir::new().unwrap();
        let ctx = RunnerContext::new("run-1", "step-1", "agent-1", temp_dir.path().to_path_buf());
        let tool = WriteFileTool::new();

        let params = serde_json::json!({
            "path": "subdir/nested/file.txt",
            "content": "Nested content"
        });

        let result = tool.execute(params, &ctx).await.unwrap();
        assert!(result.result["bytes_written"].as_u64().unwrap() > 0);

        // Verify file was created with nested directories
        let content = tokio::fs::read_to_string(temp_dir.path().join("subdir/nested/file.txt"))
            .await
            .unwrap();
        assert_eq!(content, "Nested content");
    }

    #[tokio::test]
    async fn test_write_file_append() {
        let temp_dir = TempDir::new().unwrap();
        let file_path = temp_dir.path().join("append.txt");

        // Create initial file
        tokio::fs::write(&file_path, "Initial ").await.unwrap();

        let ctx = RunnerContext::new("run-1", "step-1", "agent-1", temp_dir.path().to_path_buf());
        let tool = WriteFileTool::new();

        let params = serde_json::json!({
            "path": "append.txt",
            "content": "Appended",
            "mode": "append"
        });

        tool.execute(params, &ctx).await.unwrap();

        // Verify content was appended
        let content = tokio::fs::read_to_string(&file_path).await.unwrap();
        assert_eq!(content, "Initial Appended");
    }
}