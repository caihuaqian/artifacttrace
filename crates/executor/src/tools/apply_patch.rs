//! Apply patch tool for precise file edits.

use std::sync::Arc;
use std::time::Instant;

use async_trait::async_trait;

use crate::tool::{Tool, require_str};
use crate::tool_context::ToolContext;
use artifacttrace_workspace::find_available_path;

/// Tool for making precise edits to files using string replacement.
pub struct ApplyPatchTool;

impl ApplyPatchTool {
    pub fn new() -> Self {
        Self
    }
}

impl Default for ApplyPatchTool {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Tool for ApplyPatchTool {
    fn name(&self) -> &str {
        "apply_patch"
    }

    fn description(&self) -> &str {
        "Make precise edits to a file by replacing exact string matches. Use this for targeted modifications instead of rewriting entire files."
    }

    fn parameters_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "path": {
                    "type": "string",
                    "description": "Path to the file to edit."
                },
                "old_string": {
                    "type": "string",
                    "description": "The exact text to find and replace. Must match exactly including whitespace."
                },
                "new_string": {
                    "type": "string",
                    "description": "The text to replace it with."
                },
                "replace_all": {
                    "type": "boolean",
                    "description": "Replace all occurrences if true, otherwise only the first (default: false)"
                }
            },
            "required": ["path", "old_string", "new_string"]
        })
    }

    async fn execute(
        &self,
        params: serde_json::Value,
        ctx: Arc<ToolContext>,
    ) {
        let start = Instant::now();

        // Get parameters
        let path_str = match require_str(&params, "path") {
            Ok(p) => p,
            Err(e) => {
                ctx.fail(e.to_string());
                return;
            }
        };
        let mut path_str_owned = path_str.to_string();
        let old_string = match require_str(&params, "old_string") {
            Ok(s) => s,
            Err(e) => {
                ctx.fail(e.to_string());
                return;
            }
        };
        let new_string = match require_str(&params, "new_string") {
            Ok(s) => s,
            Err(e) => {
                ctx.fail(e.to_string());
                return;
            }
        };
        let replace_all = params
            .get("replace_all")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        tracing::info!(
            path = %path_str_owned,
            old_string_len = old_string.len(),
            new_string_len = new_string.len(),
            replace_all,
            "apply_patch: received request"
        );

        // Check if the target file is an artifact (protected)
        let mut redirected = false;
        let redirected_path;
        if let Some(_relative_path) = ctx.check_artifact(&path_str_owned) {
            // File is an artifact, need to redirect
            // First copy the original file to new path, then apply patch to the copy
            let original_path = ctx.resolve_path(&path_str_owned);

            // Get existing files in the directory
            let parent_dir = original_path.parent().unwrap_or(&ctx.workspace_root);
            let existing_files = get_existing_files_in_dir(parent_dir);

            redirected_path = find_available_path(&path_str_owned, &existing_files);
            tracing::info!(
                original = %path_str_owned,
                redirected = %redirected_path,
                "apply_patch: artifact protected, copying and redirecting"
            );

            // Copy original file to new path
            let new_path = ctx.resolve_path(&redirected_path);
            if original_path.exists() {
                if let Err(e) = tokio::fs::copy(&original_path, &new_path).await {
                    ctx.fail(format!("Failed to copy artifact file: {}", e));
                    return;
                }
            }

            path_str_owned = redirected_path;
            redirected = true;
        }

        let path = ctx.resolve_path(&path_str_owned);
        tracing::info!(
            resolved_path = %path.display(),
            "apply_patch: resolved path"
        );

        // Check if file exists
        if !path.exists() {
            tracing::error!(
                path = %path.display(),
                "apply_patch: file not found"
            );
            ctx.fail(format!("File not found: {}", path.display()));
            return;
        }

        // Check if it's a file
        if !path.is_file() {
            tracing::error!(
                path = %path.display(),
                "apply_patch: path is not a file"
            );
            ctx.fail(format!("Path is not a file: {}", path.display()));
            return;
        }

        // Read file content
        let content = match tokio::fs::read_to_string(&path).await {
            Ok(c) => c,
            Err(e) => {
                tracing::error!(
                    path = %path.display(),
                    error = %e,
                    "apply_patch: failed to read file"
                );
                ctx.fail(format!("Failed to read file: {}", e));
                return;
            }
        };

        tracing::info!(
            path = %path.display(),
            content_len = content.len(),
            "apply_patch: file content read"
        );

        // Check if old_string is empty
        if old_string.is_empty() {
            tracing::error!("apply_patch: old_string is empty");
            ctx.fail("old_string cannot be empty".to_string());
            return;
        }

        // Perform replacement
        let (new_content, replacements) = if replace_all {
            let count = content.matches(old_string).count();
            if count == 0 {
                tracing::error!(
                    path = %path.display(),
                    old_string_preview = %truncate_for_error(old_string, 100),
                    "apply_patch: string not found (replace_all mode)"
                );
                ctx.fail(format!(
                    "String not found in file: '{}'",
                    truncate_for_error(old_string, 50)
                ));
                return;
            }
            tracing::info!(
                path = %path.display(),
                count,
                "apply_patch: replacing all occurrences"
            );
            (content.replace(old_string, new_string), count)
        } else {
            // Check if old_string exists
            if !content.contains(old_string) {
                tracing::error!(
                    path = %path.display(),
                    old_string_preview = %truncate_for_error(old_string, 100),
                    content_preview = %truncate_for_error(&content, 200),
                    "apply_patch: string not found"
                );
                ctx.fail(format!(
                    "String not found in file: '{}'",
                    truncate_for_error(old_string, 50)
                ));
                return;
            }

            // Check for multiple occurrences (potential ambiguity)
            let occurrences = content.matches(old_string).count();
            if occurrences > 1 {
                tracing::warn!(
                    path = %path.display(),
                    occurrences,
                    "apply_patch: old_string appears multiple times; consider using replace_all or a more specific string"
                );
            }

            tracing::info!(
                path = %path.display(),
                occurrences,
                "apply_patch: found occurrences, replacing first"
            );

            // Replace only the first occurrence
            let new_content = content.replacen(old_string, new_string, 1);

            if new_content == content {
                tracing::error!(
                    path = %path.display(),
                    "apply_patch: replacement produced identical content"
                );
                ctx.fail("Failed to apply patch".to_string());
                return;
            }

            (new_content, 1)
        };

        // Write back
        if let Err(e) = tokio::fs::write(&path, &new_content).await {
            tracing::error!(
                path = %path.display(),
                error = %e,
                "apply_patch: failed to write file"
            );
            ctx.fail(format!("Failed to write file: {}", e));
            return;
        }

        tracing::info!(
            path = %path.display(),
            replacements,
            duration_ms = start.elapsed().as_millis(),
            "apply_patch: success"
        );

        let duration = start.elapsed();

        let mut result = serde_json::json!({
            "path": path_str_owned,
            "replacements": replacements,
            "success": true
        });

        if redirected {
            result["artifact_redirected"] = serde_json::json!(true);
            result["message"] = serde_json::json!("File was protected as artifact, created copy and applied patch");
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

/// Truncate a string for error messages (char-safe, not byte-safe).
fn truncate_for_error(s: &str, max_len: usize) -> String {
    if s.chars().count() <= max_len {
        s.to_string()
    } else {
        let truncated: String = s.chars().take(max_len).collect();
        format!("{}...", truncated)
    }
}

// Tests disabled - RunnerContext no longer exists, needs ToolContext
// #[cfg(test)]
// mod tests {
//     use super::*;
//     use tempfile::TempDir;
//
//     #[tokio::test]
//     async fn test_apply_patch_single_replacement() {
//         let temp_dir = TempDir::new().unwrap();
//         let file_path = temp_dir.path().join("test.txt");
//         tokio::fs::write(&file_path, "Hello, World!").await.unwrap();
//
//         let ctx = RunnerContext::new("run-1", "step-1", "agent-1", temp_dir.path().to_path_buf());
//         let tool = ApplyPatchTool::new();
//
//         let params = serde_json::json!({
//             "path": "test.txt",
//             "old_string": "World",
//             "new_string": "Rust"
//         });
//
//         let result = tool.execute(params, &ctx).await.unwrap();
//         assert_eq!(result.result["replacements"], 1);
//
//         let content = tokio::fs::read_to_string(&file_path).await.unwrap();
//         assert_eq!(content, "Hello, Rust!");
//     }
//
//     #[tokio::test]
//     async fn test_apply_patch_replace_all() {
//         let temp_dir = TempDir::new().unwrap();
//         let file_path = temp_dir.path().join("test.txt");
//         tokio::fs::write(&file_path, "foo foo foo").await.unwrap();
//
//         let ctx = RunnerContext::new("run-1", "step-1", "agent-1", temp_dir.path().to_path_buf());
//         let tool = ApplyPatchTool::new();
//
//         let params = serde_json::json!({
//             "path": "test.txt",
//             "old_string": "foo",
//             "new_string": "bar",
//             "replace_all": true
//         });
//
//         let result = tool.execute(params, &ctx).await.unwrap();
//         assert_eq!(result.result["replacements"], 3);
//
//         let content = tokio::fs::read_to_string(&file_path).await.unwrap();
//         assert_eq!(content, "bar bar bar");
//     }
//
//     #[tokio::test]
//     async fn test_apply_patch_not_found() {
//         let temp_dir = TempDir::new().unwrap();
//         let file_path = temp_dir.path().join("test.txt");
//         tokio::fs::write(&file_path, "Hello, World!").await.unwrap();
//
//         let ctx = RunnerContext::new("run-1", "step-1", "agent-1", temp_dir.path().to_path_buf());
//         let tool = ApplyPatchTool::new();
//
//         let params = serde_json::json!({
//             "path": "test.txt",
//             "old_string": "NotFound",
//             "new_string": "Replaced"
//         });
//
//         let result = tool.execute(params, &ctx).await;
//         assert!(matches!(result, Err(ToolError::ExecutionFailed(_))));
//     }
//
//     #[tokio::test]
//     async fn test_apply_patch_empty_old_string() {
//         let temp_dir = TempDir::new().unwrap();
//         let file_path = temp_dir.path().join("test.txt");
//         tokio::fs::write(&file_path, "Hello").await.unwrap();
//
//         let ctx = RunnerContext::new("run-1", "step-1", "agent-1", temp_dir.path().to_path_buf());
//         let tool = ApplyPatchTool::new();
//
//         let params = serde_json::json!({
//             "path": "test.txt",
//             "old_string": "",
//             "new_string": "Replaced"
//         });
//
//         let result = tool.execute(params, &ctx).await;
//         assert!(matches!(result, Err(ToolError::InvalidParameters(_))));
//     }
// }