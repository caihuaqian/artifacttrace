//! File history realtime processing — called from the agentic loop.
//!
//! This module lives in the executor crate (not core) because it needs LlmProvider.

use std::sync::Arc;
use std::time::UNIX_EPOCH;

use artifacttrace_core::file_history::{
    FileHistoryEntry, FileOperation,
    realtime::{PendingSummary, FileOp},
    storage, prompts,
};
use artifacttrace_llm::LlmProvider;

use super::r#loop::ToolCallResult;

/// 从 tool call result 中提取文件操作。返回 Vec 因为 move_file 产生两个 op。
/// `working_dir` 用于将相对路径解析为绝对路径来获取正确的 mtime。
pub fn classify_as_file_ops(result: &ToolCallResult, working_dir: &std::path::Path) -> Vec<FileOp> {
    let get_mtime = |path: &str| -> Option<i64> {
        let abs = if std::path::Path::new(path).is_absolute() {
            std::path::PathBuf::from(path)
        } else {
            working_dir.join(path)
        };
        std::fs::metadata(&abs)
            .ok()
            .and_then(|m| m.modified().ok())
            .map(|t| t.duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as i64)
    };

    match result.name.as_str() {
        "read_file" => result
            .input_files
            .iter()
            .map(|f| FileOp {
                file_path: f.clone(),
                operation: FileOperation::Read,
                tool_name: "read_file".into(),
                file_mtime: get_mtime(f),
            })
            .collect(),

        "write_file" => result
            .output_files
            .iter()
            .map(|f| FileOp {
                file_path: f.clone(),
                operation: FileOperation::Write,
                tool_name: "write_file".into(),
                file_mtime: get_mtime(f),
            })
            .collect(),

        "apply_patch" => result
            .modified_files
            .iter()
            .map(|f| FileOp {
                file_path: f.clone(),
                operation: FileOperation::Modify,
                tool_name: "apply_patch".into(),
                file_mtime: get_mtime(f),
            })
            .collect(),

        "delete_file" => result
            .output_files
            .iter()
            .map(|f| FileOp {
                file_path: f.clone(),
                operation: FileOperation::Delete,
                tool_name: "delete_file".into(),
                file_mtime: None,
            })
            .collect(),

        "move_file" => {
            let mut ops = Vec::new();
            if let Some(src) = result.input_files.first() {
                ops.push(FileOp {
                    file_path: src.clone(),
                    operation: FileOperation::Delete,
                    tool_name: "move_file".into(),
                    file_mtime: None,
                });
            }
            if let Some(dst) = result.output_files.first() {
                ops.push(FileOp {
                    file_path: dst.clone(),
                    operation: FileOperation::Write,
                    tool_name: "move_file".into(),
                    file_mtime: get_mtime(dst),
                });
            }
            ops
        }

        "copy_file" => result
            .output_files
            .iter()
            .map(|f| FileOp {
                file_path: f.clone(),
                operation: FileOperation::Write,
                tool_name: "copy_file".into(),
                file_mtime: get_mtime(f),
            })
            .collect(),

        _ => Vec::new(),
    }
}

/// 处理所有 pending summaries — 调小模型生成总结并写入 file history。
/// 所有文件的 summary 请求并发执行。
pub async fn process_pending_summaries(
    run_id: &str,
    agent_id: &str,
    task_id: Option<&str>,
    workspace_root: &std::path::Path,
    pending: &[PendingSummary],
    agent_final_text: &str,
    summary_llm: Option<&Arc<dyn LlmProvider>>,
    summary_input_tokens: Option<Arc<std::sync::atomic::AtomicU64>>,
    summary_output_tokens: Option<Arc<std::sync::atomic::AtomicU64>>,
) {
    let Some(llm) = summary_llm else {
        return;
    };
    let Some(task_id) = task_id else {
        return;
    };

    // Collect all (op, context_text) pairs
    let mut tasks: Vec<(FileOp, String, String)> = Vec::new();
    for p in pending {
        let context_text = p.model_text_with_tools.as_deref().unwrap_or("").to_string();
        for op in &p.file_ops {
            tasks.push((op.clone(), context_text.clone(), agent_final_text.to_string()));
        }
    }

    if tasks.is_empty() {
        return;
    }

    // Spawn all LLM calls concurrently
    let mut join_set = tokio::task::JoinSet::new();
    for (op, context_text, final_text) in tasks {
        let llm = Arc::clone(llm);
        let run_id = run_id.to_string();
        let agent_id = agent_id.to_string();
        let task_id = task_id.to_string();
        let workspace_root = workspace_root.to_path_buf();
        let sin = summary_input_tokens.clone();
        let sout = summary_output_tokens.clone();

        join_set.spawn(async move {
            let prompt_text = prompts::build_summary_prompt(
                &op.file_path,
                &op.operation,
                Some(&context_text),
                &final_text,
            );

            let messages = vec![artifacttrace_llm::ChatMessage::user(prompt_text)];
            let summary = match llm.respond(&messages, &[]).await {
                Ok(resp) => {
                    if let Some(tu) = &resp.token_usage {
                        if let Some(ref counter) = sin {
                            counter.fetch_add(tu.input as u64, std::sync::atomic::Ordering::Relaxed);
                        }
                        if let Some(ref counter) = sout {
                            counter.fetch_add(tu.output as u64, std::sync::atomic::Ordering::Relaxed);
                        }
                    }
                    match resp.content {
                        artifacttrace_llm::LlmResponseContent::Text(text) => text,
                        _ => return,
                    }
                }
                Err(e) => {
                    tracing::warn!("File history summary failed for {}: {}", op.file_path, e);
                    return;
                }
            };

            let entry = FileHistoryEntry {
                run_id,
                agent_id: agent_id.clone(),
                timestamp: chrono::Utc::now(),
                file_path: op.file_path.clone(),
                operation: op.operation.clone(),
                summary,
                valid: true,
                model_used: llm.model_name().to_string(),
                file_mtime: op.file_mtime,
            };

            storage::append_entry(&workspace_root, &task_id, &agent_id, &op.file_path, &entry);
        });
    }

    // Wait for all to finish
    while let Some(result) = join_set.join_next().await {
        if let Err(e) = result {
            tracing::warn!("File history summary task panicked: {}", e);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runner::tool::ToolOutput;
    use std::time::Duration;

    fn make_result(
        name: &str,
        input_files: Vec<&str>,
        output_files: Vec<&str>,
        modified_files: Vec<&str>,
    ) -> ToolCallResult {
        ToolCallResult {
            id: "test".into(),
            name: name.into(),
            arguments: serde_json::json!({}),
            result: Ok(ToolOutput::text("ok", Duration::ZERO)),
            input_files: input_files.into_iter().map(String::from).collect(),
            output_files: output_files.into_iter().map(String::from).collect(),
            modified_files: modified_files.into_iter().map(String::from).collect(),
            duration_ms: 0,
        }
    }

    #[test]
    fn test_read_file() {
        let r = make_result("read_file", vec!["test.txt"], vec![], vec![]);
        let ops = classify_as_file_ops(&r, std::path::Path::new("/tmp"));
        assert_eq!(ops.len(), 1);
        assert_eq!(ops[0].file_path, "test.txt");
        assert!(matches!(ops[0].operation, FileOperation::Read));
    }

    #[test]
    fn test_write_file() {
        let r = make_result("write_file", vec![], vec!["out.txt"], vec![]);
        let ops = classify_as_file_ops(&r, std::path::Path::new("/tmp"));
        assert_eq!(ops.len(), 1);
        assert_eq!(ops[0].file_path, "out.txt");
        assert!(matches!(ops[0].operation, FileOperation::Write));
    }

    #[test]
    fn test_apply_patch() {
        let r = make_result("apply_patch", vec![], vec![], vec!["src/main.rs"]);
        let ops = classify_as_file_ops(&r, std::path::Path::new("/tmp"));
        assert_eq!(ops.len(), 1);
        assert_eq!(ops[0].file_path, "src/main.rs");
        assert!(matches!(ops[0].operation, FileOperation::Modify));
    }

    #[test]
    fn test_delete_file() {
        let r = make_result("delete_file", vec![], vec!["old.txt"], vec![]);
        let ops = classify_as_file_ops(&r, std::path::Path::new("/tmp"));
        assert_eq!(ops.len(), 1);
        assert_eq!(ops[0].file_path, "old.txt");
        assert!(matches!(ops[0].operation, FileOperation::Delete));
        assert_eq!(ops[0].file_mtime, None);
    }

    #[test]
    fn test_move_file() {
        let r = make_result("move_file", vec!["src.txt"], vec!["dst.txt"], vec![]);
        let ops = classify_as_file_ops(&r, std::path::Path::new("/tmp"));
        assert_eq!(ops.len(), 2);
        assert_eq!(ops[0].file_path, "src.txt");
        assert!(matches!(ops[0].operation, FileOperation::Delete));
        assert_eq!(ops[1].file_path, "dst.txt");
        assert!(matches!(ops[1].operation, FileOperation::Write));
    }

    #[test]
    fn test_copy_file() {
        let r = make_result("copy_file", vec![], vec!["dst.txt"], vec![]);
        let ops = classify_as_file_ops(&r, std::path::Path::new("/tmp"));
        assert_eq!(ops.len(), 1);
        assert_eq!(ops[0].file_path, "dst.txt");
        assert!(matches!(ops[0].operation, FileOperation::Write));
    }

    #[test]
    fn test_unknown_tool() {
        let r = make_result("echo", vec![], vec![], vec![]);
        let ops = classify_as_file_ops(&r, std::path::Path::new("/tmp"));
        assert!(ops.is_empty());
    }
}
