//! Read file tool.

use std::sync::Arc;
use std::time::Instant;

use async_trait::async_trait;

use crate::tool::{optional_str, require_str, soft_error_param, Tool};
use crate::tool_context::ToolContext;
use artifacttrace_file_memory::{FileMemoryService, MAX_FILE_SIZE};

use super::file_path::resolve_file;

/// Maximum file size to read (1MB)
const MAX_READ_SIZE: u64 = MAX_FILE_SIZE;

/// Default maximum lines to read when no limit is specified (matches Claude Code behavior)
const DEFAULT_MAX_LINES: usize = 2000;

const DESCRIPTION: &str = "Read the contents of a file. Returns the file content as a string. Maximum file size is 1MB - use start_line/limit for larger files.";
const DESCRIPTION_WITH_MEMORY: &str = "Read the real contents of a file. Use read_summary separately when a compact persistent overview is sufficient. Maximum file size is 1MB.";

/// Tool for reading file contents.
pub struct ReadFileTool {
    file_memory: Option<Arc<FileMemoryService>>,
    #[cfg(test)]
    before_canonicalize: Option<Arc<dyn Fn() + Send + Sync>>,
}

impl ReadFileTool {
    pub fn new(file_memory: Option<Arc<FileMemoryService>>) -> Self {
        Self {
            file_memory,
            #[cfg(test)]
            before_canonicalize: None,
        }
    }
}

impl Default for ReadFileTool {
    fn default() -> Self {
        Self::new(None)
    }
}

#[async_trait]
impl Tool for ReadFileTool {
    fn name(&self) -> &str {
        "read_file"
    }

    fn description(&self) -> &str {
        if self.file_memory.is_some() {
            DESCRIPTION_WITH_MEMORY
        } else {
            DESCRIPTION
        }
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

    async fn execute(&self, params: serde_json::Value, ctx: Arc<ToolContext>) {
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
        let resolved = match resolve_file(base_dir, path_str) {
            Ok(resolved) => resolved,
            Err(error) => {
                ctx.fail(error);
                return;
            }
        };
        let path = resolved.path;
        let matched_path_str = resolved.matched_path;

        tracing::info!(
            "[ReadFile] fuzzy_match result: original={}, matched={}, is_fuzzy={}",
            path_str,
            matched_path_str,
            resolved.fuzzy_matched
        );

        tracing::debug!(path = %path.display(), "Reading file");

        #[cfg(test)]
        if let Some(hook) = &self.before_canonicalize {
            hook();
        }
        let canonical_path = match tokio::fs::canonicalize(&path).await {
            Ok(path) => path,
            Err(e) => {
                ctx.fail(format!("Failed to canonicalize file path: {}", e));
                return;
            }
        };

        // Check file size
        let metadata = match tokio::fs::metadata(&canonical_path).await {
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

        // Read file content once. File memory receives this exact snapshot.
        let bytes = match tokio::fs::read(&canonical_path).await {
            Ok(bytes) => bytes,
            Err(e) => {
                if e.kind() == std::io::ErrorKind::PermissionDenied {
                    ctx.fail(format!("Permission denied: {}", path.display()));
                } else {
                    ctx.fail(format!("Failed to read file: {}", e));
                }
                return;
            }
        };
        if bytes.len() as u64 > MAX_READ_SIZE {
            ctx.fail(format!(
                "File too large ({} bytes, max {} bytes). Use start_line and limit parameters to read in chunks.",
                bytes.len(),
                MAX_READ_SIZE
            ));
            return;
        }
        let content = match String::from_utf8(bytes) {
            Ok(content) => content,
            Err(error) => {
                ctx.fail(format!("Failed to read file as UTF-8: {}", error));
                return;
            }
        };

        // Parse line mode parameters after a successful read, matching the
        // pre-Prism read_file behavior.
        let start_line = optional_str(&params, "start_line")
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(1);
        let limit = optional_str(&params, "limit").and_then(|s| s.parse::<usize>().ok());
        let end_line = optional_str(&params, "end_line").and_then(|s| s.parse::<usize>().ok());
        let legacy_offset = optional_str(&params, "offset").and_then(|s| s.parse::<usize>().ok());
        let start_line = if start_line == 1 && legacy_offset.is_some() {
            legacy_offset.unwrap()
        } else {
            start_line
        };

        if limit.is_some() && end_line.is_some() {
            ctx.fail(
                "Parameters 'limit' and 'end_line' are mutually exclusive. Use only one."
                    .to_string(),
            );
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
        let (result, truncated) =
            if start_idx == 0 && end_idx == total_lines && total_lines > DEFAULT_MAX_LINES {
                // No explicit range but file is large - auto-truncate
                (lines[..DEFAULT_MAX_LINES].join("\n"), true)
            } else if start_idx < total_lines {
                (lines[start_idx..end_idx].join("\n"), false)
            } else {
                (String::new(), false)
            };

        let _duration = start.elapsed();
        // Count the selected logical range, not `str::lines()`: a legitimate
        // one-line read whose content is empty still exposes one line.
        let shown_lines = if truncated {
            DEFAULT_MAX_LINES
        } else {
            end_idx.saturating_sub(start_idx)
        };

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
        if resolved.fuzzy_matched {
            result_json["original_path"] = serde_json::json!(path_str);
            result_json["fuzzy_matched"] = serde_json::json!(true);
            if let Some(hint) = resolved.fuzzy_hint {
                result_json["fuzzy_hint"] = serde_json::json!(hint);
            }
        }

        ctx.record_input_file_ref(canonical_path.to_string_lossy().into_owned());
        if shown_lines > 0 {
            if let Some(service) = &self.file_memory {
                let visible_start_line = if truncated { 1 } else { start_idx + 1 };
                if let Err(error) = service
                    .record_visible_read_snapshot(
                        &canonical_path,
                        content.as_bytes(),
                        result.as_bytes(),
                        visible_start_line,
                        shown_lines,
                        &ctx.agent_id,
                        &ctx.run_id,
                    )
                    .await
                {
                    tracing::warn!(%error, "failed to record file-memory read");
                }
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

#[cfg(test)]
mod tests {
    use super::*;
    use artifacttrace_core::ToolCallStatus;
    use tempfile::TempDir;

    fn test_context(temp_dir: &TempDir) -> Arc<ToolContext> {
        Arc::new(ToolContext::new_for_test(temp_dir.path().to_path_buf()))
    }

    fn result(ctx: &ToolContext) -> serde_json::Value {
        ctx.result.lock().unwrap().clone().unwrap()
    }

    struct TestGenerator;

    #[async_trait]
    impl artifacttrace_file_memory::SummaryGenerator for TestGenerator {
        async fn generate(&self, _prompt: &str) -> artifacttrace_file_memory::Result<String> {
            Ok("summary".into())
        }
    }

    async fn memory(temp_dir: &TempDir) -> Arc<FileMemoryService> {
        let mut config = artifacttrace_file_memory::FileMemoryConfig::default();
        config.enabled = true;
        config.facets = true;
        config.model = "test/model".into();
        Arc::new(
            FileMemoryService::new(
                temp_dir.path(),
                temp_dir.path().join("file-memory.db"),
                config,
                Arc::new(TestGenerator),
            )
            .await
            .unwrap(),
        )
    }

    #[tokio::test]
    async fn reads_file_and_records_canonical_input_ref() {
        let temp_dir = TempDir::new().unwrap();
        let file_path = temp_dir.path().join("test.txt");
        tokio::fs::write(&file_path, "Hello, World!").await.unwrap();
        let ctx = test_context(&temp_dir);

        ReadFileTool::default()
            .execute(serde_json::json!({ "path": "test.txt" }), Arc::clone(&ctx))
            .await;

        assert_eq!(*ctx.status.lock().unwrap(), ToolCallStatus::Completed);
        assert_eq!(result(&ctx)["content"], "Hello, World!");
        assert_eq!(
            ctx.input_file_refs(),
            vec![file_path
                .canonicalize()
                .unwrap()
                .to_string_lossy()
                .into_owned()]
        );
    }

    #[tokio::test]
    async fn canonicalize_failure_does_not_record_file_memory_read() {
        let temp_dir = TempDir::new().unwrap();
        let file_path = temp_dir.path().join("test.txt");
        tokio::fs::write(&file_path, "contents").await.unwrap();
        let memory = memory(&temp_dir).await;
        let ctx = test_context(&temp_dir);
        let remove = file_path.clone();
        let tool = ReadFileTool {
            file_memory: Some(memory.clone()),
            before_canonicalize: Some(Arc::new(move || {
                std::fs::remove_file(&remove).unwrap();
            })),
        };

        tool.execute(serde_json::json!({ "path": "test.txt" }), Arc::clone(&ctx))
            .await;

        assert_eq!(*ctx.status.lock().unwrap(), ToolCallStatus::Failed);
        assert!(memory.recent_reads(&ctx.run_id).await.is_empty());
    }

    #[tokio::test]
    async fn failed_read_does_not_record_input_ref() {
        let temp_dir = TempDir::new().unwrap();
        let ctx = test_context(&temp_dir);

        ReadFileTool::default()
            .execute(
                serde_json::json!({ "path": "missing.txt" }),
                Arc::clone(&ctx),
            )
            .await;

        assert_eq!(*ctx.status.lock().unwrap(), ToolCallStatus::Failed);
        assert!(ctx.input_file_refs().is_empty());
    }
}
