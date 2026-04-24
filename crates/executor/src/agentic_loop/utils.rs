//! Utility functions for agentic loop.

use std::path::PathBuf;

/// Handle large tool results by persisting to disk when they exceed the threshold.
///
/// Following the Claude Code pattern:
/// - Below warn_threshold: inline as-is
/// - Between warn_threshold and persist_threshold: inline but log a warning
/// - Above persist_threshold: save full content to disk, return preview + file reference
///
/// Full content is always preserved in trace records regardless.
pub fn persist_or_inline_tool_result(
    content: &str,
    tool_call_id: &str,
    run_dir: Option<&PathBuf>,
    warn_threshold: usize,
    persist_threshold: usize,
) -> String {
    let content_len = content.len();

    // Small result: inline as-is
    if content_len <= warn_threshold {
        return content.to_string();
    }

    // Medium result: inline but warn
    if content_len <= persist_threshold {
        tracing::warn!(
            "Large tool result ({} chars) for tool_call {}. Consider using offset/limit for large files.",
            content_len, tool_call_id
        );
        return content.to_string();
    }

    // Large result: persist to disk + return preview with file reference
    tracing::info!(
        "Tool result ({} chars) exceeds persist threshold ({}). Saving to disk.",
        content_len, persist_threshold
    );

    // Try to persist to disk
    if let Some(run_dir) = run_dir {
        let output_dir = run_dir.join("tool_outputs");
        if let Err(e) = std::fs::create_dir_all(&output_dir) {
            tracing::warn!("Failed to create tool_outputs dir: {}. Falling back to truncation.", e);
            return truncate_fallback(content, persist_threshold);
        }

        let output_path = output_dir.join(format!("{}.txt", tool_call_id));
        if let Err(e) = std::fs::write(&output_path, content) {
            tracing::warn!("Failed to write tool output to disk: {}. Falling back to truncation.", e);
            return truncate_fallback(content, persist_threshold);
        }

        // Build preview (first ~50 lines)
        let preview_lines: Vec<&str> = content.lines().take(50).collect();
        let preview = preview_lines.join("\n");

        format!(
            "{}\n\n[Output too large ({} chars). Full content saved to: {}. Use read_file to access specific sections if needed.]",
            preview,
            content_len,
            output_path.display()
        )
    } else {
        // No run_dir available, fall back to truncation
        tracing::warn!("No run_dir available for persisting tool output. Falling back to truncation.");
        truncate_fallback(content, persist_threshold)
    }
}

/// Fallback truncation when persist-to-disk fails.
pub fn truncate_fallback(content: &str, max_len: usize) -> String {
    let truncated: String = content.chars().take(max_len).collect();
    format!(
        "{}...\n\n[Content truncated: {} chars total, showing first {}. Use offset/limit parameters to read specific sections.]",
        truncated,
        content.len(),
        truncated.len()
    )
}