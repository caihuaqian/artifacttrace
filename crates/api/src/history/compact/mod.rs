//! Compact operation module split into sub-modules

mod io;
mod parse;
mod llm;

// Re-export public functions
pub use io::{get_runs_to_compact_count, load_latest_summary_blocking, load_latest_summary, get_runs_to_compact, save_summary};
pub use parse::load_messages_from_runs;
pub use llm::{get_compact_system_prompt, build_llm_messages, build_mock_tool_definitions, format_messages_for_prompt, call_llm_for_summary, generate_summary};

use super::{CompactResult, HistoryManager, HistorySummary};

/// 执行 Compact 操作
///
/// # 参数
/// - `history_manager`: HistoryManager 实例
/// - `task_id`: 任务 ID
/// - `agent_id`: Agent ID（可选，用于 workgroup 模式）
/// - `keep_recent`: 保留最近的消息数量
pub async fn compact_history(
    history_manager: &HistoryManager,
    task_id: &str,
    _agent_id: Option<&str>,
    keep_recent: usize,
) -> Result<CompactResult, String> {
    // 1. 获取上一个 summary
    let previous_summary = load_latest_summary(history_manager, task_id).await?;

    // 2. 确定要 compact 的 run 范围
    let start_run_id = previous_summary
        .as_ref()
        .map(|s| s.compact_range.last_run_id.clone());

    let runs_to_compact = get_runs_to_compact(history_manager, task_id, start_run_id.as_deref(), keep_recent)?;

    if runs_to_compact.is_empty() {
        return Err("No new runs to compact".into());
    }

    // 3. 生成新 summary
    let new_summary = generate_summary(
        history_manager,
        task_id,
        &runs_to_compact,
        previous_summary.as_ref(),
    )
    .await?;

    // 4. 保存到文件
    save_summary(history_manager, task_id, &new_summary).await?;

    // 5. 更新缓存
    {
        let mut states = history_manager.task_states.write().await;
        use super::TaskHistoryState;
        states.insert(
            task_id.to_string(),
            TaskHistoryState {
                task_id: task_id.to_string(),
                summary: Some(new_summary.summary.clone()),
                last_compacted_run_id: Some(new_summary.compact_range.last_run_id.clone()),
                keep_recent_count: keep_recent,
                last_updated: std::time::Instant::now(),
            },
        );
    }

    Ok(CompactResult {
        summary_id: new_summary.id.clone(),
        compacted_runs: runs_to_compact.len(),
        original_tokens: new_summary.tokens.original_messages,
        summary_tokens: new_summary.tokens.summary,
        saved_tokens: new_summary.tokens.saved,
    })
}