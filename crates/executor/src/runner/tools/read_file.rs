//! Read file tool.

use std::time::Instant;

use async_trait::async_trait;

use crate::runner::tool::{Tool, ToolError, ToolOutput, require_str, optional_str};
use crate::runner::RunnerContext;
use artifacttrace_core::file_history;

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
        "Read the contents of a file. If previous agents have analyzed this file, \
         their summaries will be returned instead — you should use the summary directly \
         unless it clearly lacks the specific detail you need. Only set force=true \
         when the summary is insufficient for your task. \
         Maximum file size is 1MB - use offset/limit for larger files."
    }

    fn parameters_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "path": {
                    "type": "string",
                    "description": "Path to the file to read. Can be absolute or relative to workspace root."
                },
                "offset": {
                    "type": "integer",
                    "description": "Line number to start reading from (1-indexed, optional)",
                    "minimum": 1
                },
                "limit": {
                    "type": "integer",
                    "description": "Maximum number of lines to read (optional)",
                    "minimum": 1
                },
                "force": {
                    "type": "boolean",
                    "description": "Set to true only when the returned summary lacks specific detail you need. Prefer using summaries to save context.",
                    "default": false
                }
            },
            "required": ["path"]
        })
    }

    async fn execute(
        &self,
        params: serde_json::Value,
        ctx: &RunnerContext,
    ) -> Result<ToolOutput, ToolError> {
        let start = Instant::now();

        // Get path parameter
        let path_str = require_str(&params, "path")?;
        let path = ctx.resolve_path(path_str);

        tracing::debug!(path = %path.display(), "Reading file");

        // Check if file exists
        if !path.exists() {
            return Err(ToolError::FileNotFound(path.display().to_string()));
        }

        // Check if it's a file
        if !path.is_file() {
            return Err(ToolError::ExecutionFailed(format!(
                "Path is not a file: {}",
                path.display()
            )));
        }

        // File history interception: if enabled and history exists and force!=true, return summaries
        let force = params.get("force")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        if !force && ctx.enable_file_history {
            if let Some(task_id) = &ctx.task_id {
                let mut history = file_history::storage::load_any_agent_file_history(
                    &ctx.workspace_root, task_id, path_str,
                );

                if !history.is_empty() {
                    // Get current mtime for external modification detection
                    let current_mtime = std::fs::metadata(&path).ok()
                        .and_then(|m| m.modified().ok())
                        .map(|t| t.duration_since(std::time::UNIX_EPOCH)
                            .unwrap_or_default().as_millis() as i64);

                    let should_clear = file_history::classifier::mark_validity(
                        &mut history, current_mtime,
                    );

                    if should_clear {
                        // mtime mismatch → external modification → clear history
                        file_history::storage::clear_file_history(
                            &ctx.workspace_root, task_id, path_str,
                        );
                    } else {
                        let valid: Vec<_> = history.iter().filter(|e| e.valid).collect();
                        if !valid.is_empty() {
                            let mut summary_text = String::new();
                            for e in &valid {
                                summary_text.push_str(&format!(
                                    "- {} by {}: {}\n",
                                    e.operation.display_name(),
                                    e.agent_id,
                                    e.summary
                                ));
                            }

                            // Use small model to check if summary is sufficient
                            let sufficient = if let Some(ref llm) = ctx.summary_llm {
                                let prompt = file_history::prompts::build_sufficiency_check_prompt(
                                    path_str,
                                    &summary_text,
                                    ctx.last_model_text.as_deref(),
                                );
                                let msgs = vec![artifacttrace_llm::ChatMessage::user(prompt)];
                                match llm.respond(&msgs, &[]).await {
                                    Ok(resp) => {
                                        if let Some(tu) = &resp.token_usage {
                                            ctx.add_summary_tokens(tu.input, tu.output);
                                        }
                                        match resp.content {
                                            artifacttrace_llm::LlmResponseContent::Text(text) => {
                                                let answer = text.trim().to_uppercase();
                                                tracing::debug!("File history sufficiency check for {}: {}", path_str, answer);
                                                answer.starts_with("YES")
                                            }
                                            _ => true,
                                        }
                                    },
                                    Err(e) => {
                                        tracing::warn!("Sufficiency check failed for {}: {}, defaulting to summary", path_str, e);
                                        true
                                    }
                                }
                            } else {
                                true
                            };

                            if sufficient {
                                let mut text = format!(
                                    "=== File History for {} ===\n\
                                     Previous agents have analyzed this file. Summaries below:\n\n{}",
                                    path_str, summary_text
                                );
                                text.push_str(&format!(
                                    "\nYou should use the summaries above directly. \
                                    Only use read_file(path=\"{}\", force=true) if the summary \
                                    clearly lacks the specific detail you need for your current task.",
                                    path_str
                                ));

                                return Ok(ToolOutput::success(
                                    serde_json::json!({
                                        "path": path_str,
                                        "has_history": true,
                                        "history": text,
                                    }),
                                    start.elapsed(),
                                ));
                            }
                            // Not sufficient — fall through to read full file
                        }
                    }
                }
            }
        }

        // Check file size
        let metadata = tokio::fs::metadata(&path)
            .await
            .map_err(|e| ToolError::ExecutionFailed(format!("Failed to get file metadata: {}", e)))?;

        if metadata.len() > MAX_READ_SIZE {
            return Err(ToolError::ExecutionFailed(format!(
                "File too large ({} bytes, max {} bytes). Use offset and limit parameters to read in chunks.",
                metadata.len(),
                MAX_READ_SIZE
            )));
        }

        // Read file content
        let content = tokio::fs::read_to_string(&path)
            .await
            .map_err(|e| {
                if e.kind() == std::io::ErrorKind::PermissionDenied {
                    ToolError::PermissionDenied(path.display().to_string())
                } else {
                    ToolError::ExecutionFailed(format!("Failed to read file: {}", e))
                }
            })?;

        // Handle offset and limit
        let offset = optional_str(&params, "offset")
            .and_then(|s| s.parse::<usize>().ok())
            .map(|n| if n > 0 { n - 1 } else { 0 })  // Convert to 0-indexed
            .unwrap_or(0);

        let limit = optional_str(&params, "limit")
            .and_then(|s| s.parse::<usize>().ok());

        let lines: Vec<&str> = content.lines().collect();
        let total_lines = lines.len();

        // Apply offset/limit, or default line limit when file is large
        let (result, truncated) = if offset > 0 || limit.is_some() {
            // User explicitly specified offset/limit — respect exactly
            let start_idx = offset.min(total_lines);
            let end_idx = limit
                .map(|l| (start_idx + l).min(total_lines))
                .unwrap_or(total_lines);
            (lines[start_idx..end_idx].join("\n"), false)
        } else if total_lines > DEFAULT_MAX_LINES {
            // No offset/limit specified and file exceeds default limit — auto-truncate
            (lines[..DEFAULT_MAX_LINES].join("\n"), true)
        } else {
            // Small file — return everything
            (content, false)
        };

        let duration = start.elapsed();
        let shown_lines = result.lines().count();

        if truncated {
            Ok(ToolOutput::success(
                serde_json::json!({
                    "path": path_str,
                    "content": result,
                    "lines": total_lines,
                    "shown_lines": shown_lines,
                    "truncated": true,
                    "hint": format!(
                        "File has {} lines, showing first {}. Use offset and limit parameters to read other sections.",
                        total_lines, shown_lines
                    )
                }),
                duration,
            ))
        } else {
            Ok(ToolOutput::success(
                serde_json::json!({
                    "path": path_str,
                    "content": result,
                    "lines": shown_lines
                }),
                duration,
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use tempfile::TempDir;

    #[tokio::test]
    async fn test_read_file_success() {
        let temp_dir = TempDir::new().unwrap();
        let file_path = temp_dir.path().join("test.txt");
        tokio::fs::write(&file_path, "Hello, World!").await.unwrap();

        let ctx = RunnerContext::new("run-1", "step-1", "agent-1", temp_dir.path().to_path_buf());
        let tool = ReadFileTool::new();

        let params = serde_json::json!({
            "path": "test.txt"
        });

        let result = tool.execute(params, &ctx).await.unwrap();
        assert!(result.result["content"].as_str().unwrap().contains("Hello, World!"));
    }

    #[tokio::test]
    async fn test_read_file_not_found() {
        let temp_dir = TempDir::new().unwrap();
        let ctx = RunnerContext::new("run-1", "step-1", "agent-1", temp_dir.path().to_path_buf());
        let tool = ReadFileTool::new();

        let params = serde_json::json!({
            "path": "nonexistent.txt"
        });

        let result = tool.execute(params, &ctx).await;
        assert!(matches!(result, Err(ToolError::FileNotFound(_))));
    }

    #[tokio::test]
    async fn test_read_file_with_offset_and_limit() {
        let temp_dir = TempDir::new().unwrap();
        let file_path = temp_dir.path().join("test.txt");
        tokio::fs::write(&file_path, "Line 1\nLine 2\nLine 3\nLine 4\nLine 5").await.unwrap();

        let ctx = RunnerContext::new("run-1", "step-1", "agent-1", temp_dir.path().to_path_buf());
        let tool = ReadFileTool::new();

        let params = serde_json::json!({
            "path": "test.txt",
            "offset": 2,
            "limit": 2
        });

        let result = tool.execute(params, &ctx).await.unwrap();
        let content = result.result["content"].as_str().unwrap();
        // offset=2 means start from line 2 (1-indexed becomes index 1 in 0-indexed)
        // So we get lines 2 and 3
        assert!(content.contains("Line 2"));
        assert!(content.contains("Line 3"));
    }
}