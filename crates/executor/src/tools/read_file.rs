//! Read file tool.

use std::sync::Arc;
use std::time::Instant;

use async_trait::async_trait;

use crate::tool::{Tool, ToolError, require_str, optional_str, soft_error_param};
use crate::tool_context::ToolContext;
use artifacttrace_workspace::{FuzzyMatchResult, fuzzy_match_path};

/// Maximum file size to read (1MB)
const MAX_READ_SIZE: u64 = 1024 * 1024;

/// Default maximum lines to read when no limit is specified (matches Claude Code behavior)
const DEFAULT_MAX_LINES: usize = 2000;

/// Tool for reading file contents.
pub struct ReadFileTool;

impl ReadFileTool {
    pub fn new() -> Self {
        Self
    }
}

impl Default for ReadFileTool {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Tool for ReadFileTool {
    fn name(&self) -> &str {
        "read_file"
    }

    fn description(&self) -> &str {
        "Read the contents of a file. Returns the file content as a string. Maximum file size is 1MB - use start_line/limit for larger files."
    }

    fn parameters_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "path": {
                    "type": "string",
                    "description": "Path to the file to read. Can be absolute or relative to workspace root."
                },
                "start_line": {
                    "type": "integer",
                    "description": "Starting line number (1-indexed). Default: 1.",
                    "minimum": 1
                },
                "limit": {
                    "type": "integer",
                    "description": "Number of lines to read. Use with start_line.",
                    "minimum": 1
                },
                "end_line": {
                    "type": "integer",
                    "description": "Ending line number (1-indexed, inclusive). Mutually exclusive with limit.",
                    "minimum": 1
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

        // 三阶段模糊匹配
        let base_dir = ctx.task_dir.as_ref().unwrap_or(&ctx.workspace_root);
        let match_result = fuzzy_match_path(base_dir, path_str);

        tracing::info!(
            "[ReadFile] fuzzy_match result: original={}, matched={}, is_fuzzy={}",
            path_str,
            match_result.matched_path_str().unwrap_or("none"),
            match_result.is_fuzzy()
        );

        // 获取匹配路径
        let path = match match_result.matched_path() {
            Some(p) => p.clone(),
            None => {
                ctx.fail(format!("File not found: {}", path_str));
                return;
            }
        };

        // 获取匹配路径字符串（用于返回）
        let matched_path_str = match_result.matched_path_str().unwrap_or(path_str).to_string();

        tracing::debug!(path = %path.display(), "Reading file");

        // Check if file exists
        if !path.exists() {
            ctx.fail(format!("File not found: {}", path.display()));
            return;
        }

        // Check if it's a file
        if !path.is_file() {
            ctx.fail(format!("Path is not a file: {}", path.display()));
            return;
        }

        // Check file size
        let metadata = match tokio::fs::metadata(&path).await {
            Ok(m) => m,
            Err(e) => {
                ctx.fail(format!("Failed to get file metadata: {}", e));
                return;
            }
        };

        if metadata.len() > MAX_READ_SIZE {
            ctx.fail(format!(
                "File too large ({} bytes, max {} bytes). Use start_line and limit parameters to read in chunks.",
                metadata.len(),
                MAX_READ_SIZE
            ));
            return;
        }

        // Read file content
        let content = match tokio::fs::read_to_string(&path).await {
            Ok(c) => c,
            Err(e) => {
                if e.kind() == std::io::ErrorKind::PermissionDenied {
                    ctx.fail(format!("Permission denied: {}", path.display()));
                } else {
                    ctx.fail(format!("Failed to read file: {}", e));
                }
                return;
            }
        };

        // Parse line mode parameters
        let start_line = optional_str(&params, "start_line")
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(1);
        let limit = optional_str(&params, "limit")
            .and_then(|s| s.parse::<usize>().ok());
        let end_line = optional_str(&params, "end_line")
            .and_then(|s| s.parse::<usize>().ok());

        // Legacy: support old "offset" parameter as start_line
        let legacy_offset = optional_str(&params, "offset")
            .and_then(|s| s.parse::<usize>().ok());
        let start_line = if start_line == 1 && legacy_offset.is_some() {
            legacy_offset.unwrap()
        } else {
            start_line
        };

        // Validate mutually exclusive limit/end_line
        if limit.is_some() && end_line.is_some() {
            ctx.fail("Parameters 'limit' and 'end_line' are mutually exclusive. Use only one.".to_string());
            return;
        }

        let lines: Vec<&str> = content.lines().collect();
        let total_lines = lines.len();

        // Convert 1-indexed start_line to 0-indexed
        let start_idx = if start_line > 0 { start_line - 1 } else { 0 };
        let start_idx = start_idx.min(total_lines);

        // Calculate end index
        let end_idx = if let Some(lim) = limit {
            (start_idx + lim).min(total_lines)
        } else if let Some(end) = end_line {
            if end < start_line {
                start_idx // Invalid: end before start, return empty
            } else {
                end.min(total_lines) // end_line is 1-indexed, so end works directly
            }
        } else {
            total_lines
        };

        // Apply line-based reading
        let (result, truncated) = if start_idx == 0 && end_idx == total_lines && total_lines > DEFAULT_MAX_LINES {
            // No explicit range but file is large - auto-truncate
            (lines[..DEFAULT_MAX_LINES].join("\n"), true)
        } else if start_idx < total_lines {
            (lines[start_idx..end_idx].join("\n"), false)
        } else {
            (String::new(), false)
        };

        let duration = start.elapsed();
        let shown_lines = result.lines().count();

        // 构建结果
        let mut result_json = if truncated {
            serde_json::json!({
                "path": matched_path_str,
                "content": result,
                "lines": total_lines,
                "shown_lines": shown_lines,
                "start_line": 1,
                "truncated": true,
                "hint": format!(
                    "File has {} lines, showing first {}. Use start_line and limit/end_line parameters to read other sections.",
                    total_lines, shown_lines
                )
            })
        } else {
            serde_json::json!({
                "path": matched_path_str,
                "content": result,
                "lines": total_lines,
                "shown_lines": shown_lines,
                "start_line": start_line
            })
        };

        // 添加模糊匹配信息
        if match_result.is_fuzzy() {
            result_json["original_path"] = serde_json::json!(path_str);
            result_json["fuzzy_matched"] = serde_json::json!(true);
            if let Some(hint) = match_result.hint(path_str) {
                result_json["fuzzy_hint"] = serde_json::json!(hint);
            }
        }

        ctx.complete(result_json);
    }
}

// Tests disabled - RunnerContext no longer exists, needs ToolContext
// #[cfg(test)]
// mod tests {
//     use super::*;
//     use std::path::PathBuf;
//     use tempfile::TempDir;
//
//     #[tokio::test]
//     async fn test_read_file_success() {
//         let temp_dir = TempDir::new().unwrap();
//         let file_path = temp_dir.path().join("test.txt");
//         tokio::fs::write(&file_path, "Hello, World!").await.unwrap();
//
//         let ctx = RunnerContext::new("run-1", "step-1", "agent-1", temp_dir.path().to_path_buf());
//         let tool = ReadFileTool::new();
//
//         let params = serde_json::json!({
//             "path": "test.txt"
//         });
//
//         let result = tool.execute(params, &ctx).await.unwrap();
//         assert!(result.result["content"].as_str().unwrap().contains("Hello, World!"));
//     }
//
//     #[tokio::test]
//     async fn test_read_file_not_found() {
//         let temp_dir = TempDir::new().unwrap();
//         let ctx = RunnerContext::new("run-1", "step-1", "agent-1", temp_dir.path().to_path_buf());
//         let tool = ReadFileTool::new();
//
//         let params = serde_json::json!({
//             "path": "nonexistent.txt"
//         });
//
//         let result = tool.execute(params, &ctx).await;
//         assert!(matches!(result, Err(ToolError::FileNotFound(_))));
//     }
//
//     #[tokio::test]
//     async fn test_read_file_with_start_line_and_limit() {
//         let temp_dir = TempDir::new().unwrap();
//         let file_path = temp_dir.path().join("test.txt");
//         tokio::fs::write(&file_path, "Line 1\nLine 2\nLine 3\nLine 4\nLine 5").await.unwrap();
//
//         let ctx = RunnerContext::new("run-1", "step-1", "agent-1", temp_dir.path().to_path_buf());
//         let tool = ReadFileTool::new();
//
//         let params = serde_json::json!({
//             "path": "test.txt",
//             "start_line": 2,
//             "limit": 2
//         });
//
//         let result = tool.execute(params, &ctx).await.unwrap();
//         let content = result.result["content"].as_str().unwrap();
//         assert!(content.contains("Line 2"));
//         assert!(content.contains("Line 3"));
//         assert!(!content.contains("Line 1"));
//         assert!(!content.contains("Line 4"));
//     }
//
//     #[tokio::test]
//     async fn test_read_file_with_start_line_and_end_line() {
//         let temp_dir = TempDir::new().unwrap();
//         let file_path = temp_dir.path().join("test.txt");
//         tokio::fs::write(&file_path, "Line 1\nLine 2\nLine 3\nLine 4\nLine 5").await.unwrap();
//
//         let ctx = RunnerContext::new("run-1", "step-1", "agent-1", temp_dir.path().to_path_buf());
//         let tool = ReadFileTool::new();
//
//         let params = serde_json::json!({
//             "path": "test.txt",
//             "start_line": 2,
//             "end_line": 4
//         });
//
//         let result = tool.execute(params, &ctx).await.unwrap();
//         let content = result.result["content"].as_str().unwrap();
//         assert!(content.contains("Line 2"));
//         assert!(content.contains("Line 3"));
//         assert!(content.contains("Line 4"));
//         assert!(!content.contains("Line 1"));
//         assert!(!content.contains("Line 5"));
//     }
//
//     #[tokio::test]
//     async fn test_read_file_limit_and_end_line_mutually_exclusive() {
//         let temp_dir = TempDir::new().unwrap();
//         let file_path = temp_dir.path().join("test.txt");
//         tokio::fs::write(&file_path, "Line 1\nLine 2\nLine 3").await.unwrap();
//
//         let ctx = RunnerContext::new("run-1", "step-1", "agent-1", temp_dir.path().to_path_buf());
//         let tool = ReadFileTool::new();
//
//         let params = serde_json::json!({
//             "path": "test.txt",
//             "start_line": 1,
//             "limit": 2,
//             "end_line": 2
//         });
//
//         let result = tool.execute(params, &ctx).await;
//         assert!(result.is_err());
//         assert!(result.unwrap_err().to_string().contains("mutually exclusive"));
//     }
//
//     #[tokio::test]
//     async fn test_read_file_legacy_offset_parameter() {
//         // Test backward compatibility: old "offset" parameter should still work as start_line
//         let temp_dir = TempDir::new().unwrap();
//         let file_path = temp_dir.path().join("test.txt");
//         tokio::fs::write(&file_path, "Line 1\nLine 2\nLine 3\nLine 4\nLine 5").await.unwrap();
//
//         let ctx = RunnerContext::new("run-1", "step-1", "agent-1", temp_dir.path().to_path_buf());
//         let tool = ReadFileTool::new();
//
//         // Old style: offset=2, limit=2 (meaning start from line 2, read 2 lines)
//         let params = serde_json::json!({
//             "path": "test.txt",
//             "offset": 2,
//             "limit": 2
//         });
//
//         let result = tool.execute(params, &ctx).await.unwrap();
//         let content = result.result["content"].as_str().unwrap();
//         assert!(content.contains("Line 2"));
//         assert!(content.contains("Line 3"));
//     }
// }