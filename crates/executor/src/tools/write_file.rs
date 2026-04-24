//! Write file tool.

use std::sync::Arc;
use std::time::Instant;

use async_trait::async_trait;

use crate::tool::{Tool, require_str, optional_str, soft_error_param};
use crate::tool_context::ToolContext;
use artifacttrace_workspace::{find_available_path, FuzzyMatchResult, fuzzy_match_path};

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
        ctx: Arc<ToolContext>,
    ) {
        let start = Instant::now();

        // Get parameters - return soft error for missing params
        let original_path_str = match require_str(&params, "path") {
            Ok(s) => s,
            Err(e) => {
                ctx.complete(soft_error_param(e.to_string()).result);
                return;
            }
        };
        let content = match require_str(&params, "content") {
            Ok(s) => s,
            Err(e) => {
                ctx.complete(soft_error_param(e.to_string()).result);
                return;
            }
        };
        let mode = optional_str(&params, "mode").unwrap_or("write");

        // Check content size
        if content.len() > MAX_WRITE_SIZE {
            ctx.fail(format!(
                "Content too large ({} bytes, max {} bytes). Consider writing in smaller chunks.",
                content.len(),
                MAX_WRITE_SIZE
            ));
            return;
        }

        // fuzzy_matched flag for append mode
        let mut fuzzy_matched = false;
        let mut fuzzy_hint: Option<String> = None;

        // Determine final path string
        let final_path_str: String;

        // Check if the target file is an artifact (protected)
        // Only check for write mode, not append
        let mut redirected = false;
        if mode == "write" {
            if let Some(_relative_path) = ctx.check_artifact(original_path_str) {
                // File is an artifact, need to redirect
                // Get existing files in the directory to find available path
                let existing_files = get_existing_files_in_dir(&ctx.resolve_path(original_path_str).parent().unwrap_or(&ctx.workspace_root));

                let redirected_path = find_available_path(original_path_str, &existing_files);
                tracing::info!(
                    original = %original_path_str,
                    redirected = %redirected_path,
                    "Artifact protected, redirecting write"
                );
                final_path_str = redirected_path;
                redirected = true;
            } else {
                final_path_str = original_path_str.to_string();
            }
        } else if mode == "append" {
            // append 模式需要先找到文件，应用模糊匹配
            let base_dir = ctx.task_dir.as_ref().unwrap_or(&ctx.workspace_root);
            let match_result = fuzzy_match_path(base_dir, original_path_str);

            tracing::info!(
                "[WriteFile] append mode fuzzy_match: original={}, matched={}, is_fuzzy={}",
                original_path_str,
                match_result.matched_path_str().unwrap_or("none"),
                match_result.is_fuzzy()
            );

            if match_result.is_fuzzy() {
                fuzzy_matched = true;
                fuzzy_hint = match_result.hint(original_path_str);
                final_path_str = match_result.matched_path_str().unwrap_or(original_path_str).to_string();
                tracing::info!("[WriteFile] append path corrected: {} -> {}", original_path_str, final_path_str);
            } else {
                final_path_str = original_path_str.to_string();
            }
        } else {
            final_path_str = original_path_str.to_string();
        }

        let path = ctx.resolve_path(&final_path_str);

        tracing::debug!(path = %path.display(), mode = %mode, "Writing file");

        // Create parent directories if needed
        if let Some(parent) = path.parent() {
            if !parent.exists() {
                if let Err(e) = tokio::fs::create_dir_all(parent).await {
                    ctx.fail(format!("Failed to create directories: {}", e));
                    return;
                }
            }
        }

        // Write or append
        let bytes_written = if mode == "append" {
            // Check if file exists for appending
            if !path.exists() {
                // Create the file first
                if let Err(e) = tokio::fs::write(&path, content).await {
                    ctx.fail(format!("Failed to write file: {}", e));
                    return;
                }
                content.len()
            } else {
                // Append to existing file
                use tokio::io::AsyncWriteExt;
                let mut file = match tokio::fs::OpenOptions::new()
                    .append(true)
                    .open(&path)
                    .await
                {
                    Ok(f) => f,
                    Err(e) => {
                        ctx.fail(format!("Failed to open file for append: {}", e));
                        return;
                    }
                };

                if let Err(e) = file.write_all(content.as_bytes()).await {
                    ctx.fail(format!("Failed to append to file: {}", e));
                    return;
                }

                content.len()
            }
        } else {
            // Write (overwrite)
            if let Err(e) = tokio::fs::write(&path, content).await {
                ctx.fail(format!("Failed to write file: {}", e));
                return;
            }
            content.len()
        };

        let duration = start.elapsed();

        let mut result = serde_json::json!({
            "path": final_path_str,
            "bytes_written": bytes_written,
            "mode": mode
        });

        if redirected {
            result["artifact_redirected"] = serde_json::json!(true);
            result["message"] = serde_json::json!("File was protected as artifact, wrote to new path instead");
        }

        if fuzzy_matched {
            result["fuzzy_matched"] = serde_json::json!(true);
            result["original_path"] = serde_json::json!(original_path_str);
            if let Some(hint) = fuzzy_hint {
                result["fuzzy_hint"] = serde_json::json!(hint);
            }
        }

        ctx.complete(result);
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

// Tests disabled - RunnerContext no longer exists, needs ToolContext
// #[cfg(test)]
// mod tests {
//     use super::*;
//     use tempfile::TempDir;
//
//     #[tokio::test]
//     async fn test_write_file_create() {
//         let temp_dir = TempDir::new().unwrap();
//         let ctx = RunnerContext::new("run-1", "step-1", "agent-1", temp_dir.path().to_path_buf());
//         let tool = WriteFileTool::new();
//
//         let params = serde_json::json!({
//             "path": "new_file.txt",
//             "content": "Hello, World!"
//         });
//
//         let result = tool.execute(params, &ctx).await.unwrap();
//         assert!(result.result["bytes_written"].as_u64().unwrap() > 0);
//
//         // Verify file was created
//         let content = tokio::fs::read_to_string(temp_dir.path().join("new_file.txt"))
//             .await
//             .unwrap();
//         assert_eq!(content, "Hello, World!");
//     }
//
//     #[tokio::test]
//     async fn test_write_file_creates_directories() {
//         let temp_dir = TempDir::new().unwrap();
//         let ctx = RunnerContext::new("run-1", "step-1", "agent-1", temp_dir.path().to_path_buf());
//         let tool = WriteFileTool::new();
//
//         let params = serde_json::json!({
//             "path": "subdir/nested/file.txt",
//             "content": "Nested content"
//         });
//
//         let result = tool.execute(params, &ctx).await.unwrap();
//         assert!(result.result["bytes_written"].as_u64().unwrap() > 0);
//
//         // Verify file was created with nested directories
//         let content = tokio::fs::read_to_string(temp_dir.path().join("subdir/nested/file.txt"))
//             .await
//             .unwrap();
//         assert_eq!(content, "Nested content");
//     }
//
//     #[tokio::test]
//     async fn test_write_file_append() {
//         let temp_dir = TempDir::new().unwrap();
//         let file_path = temp_dir.path().join("append.txt");
//
//         // Create initial file
//         tokio::fs::write(&file_path, "Initial ").await.unwrap();
//
//         let ctx = RunnerContext::new("run-1", "step-1", "agent-1", temp_dir.path().to_path_buf());
//         let tool = WriteFileTool::new();
//
//         let params = serde_json::json!({
//             "path": "append.txt",
//             "content": "Appended",
//             "mode": "append"
//         });
//
//         tool.execute(params, &ctx).await.unwrap();
//
//         // Verify content was appended
//         let content = tokio::fs::read_to_string(&file_path).await.unwrap();
//         assert_eq!(content, "Initial Appended");
//     }
// }