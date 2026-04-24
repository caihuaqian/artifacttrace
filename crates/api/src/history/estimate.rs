//! Token estimation for history messages.
//!
//! 复用 loader.rs 的消息加载逻辑，确保统计结果与实际运行时一致。

use super::{HistoryManager, TokenEstimate, HistoryStats, load_history_messages, load_agent_history_messages};
use crate::ws::methods::run::utils::{is_agent_mode, get_agent_at_run_dir, get_task_at_run_dir};
use artifacttrace_llm::ChatMessage;

/// 简单 token 估算（字符数 / 4）
///
/// 适用于中英文混合的快速估算
pub fn estimate_text_tokens(text: &str) -> usize {
    text.chars().count() / 4
}

/// 估算消息 token 数
pub fn estimate_messages_tokens(messages: &[ChatMessage]) -> usize {
    messages
        .iter()
        .map(|m| {
            let content_tokens = m
                .content
                .as_ref()
                .map(|c| estimate_text_tokens(c))
                .unwrap_or(0);

            let tool_calls_tokens = m
                .tool_calls
                .as_ref()
                .map(|tcs| {
                    tcs.iter()
                        .map(|tc| {
                            // tool name + arguments
                            estimate_text_tokens(&tc.name)
                                + estimate_text_tokens(&tc.arguments.to_string())
                        })
                        .sum()
                })
                .unwrap_or(0);

            content_tokens + tool_calls_tokens
        })
        .sum()
}

/// 获取精确的 History token 统计
///
/// 使用与 run.start 相同的消息加载逻辑，确保统计准确
pub async fn get_history_stats(
    history_manager: &HistoryManager,
    task_id: &str,
) -> HistoryStats {
    let state = history_manager.get_state(task_id).await;

    // 1. History Summary token 数
    let summary_tokens = state
        .summary
        .as_ref()
        .map(|s| estimate_text_tokens(s))
        .unwrap_or(0);

    // 2. 使用 loader.rs 的函数加载 Recent History（与 run.start 一致）
    // 只加载 last_compacted_run_id 之后的消息（未压缩的消息）
    // 统计时不限制数量，max_runs = 0 表示加载所有未压缩的 run
    let max_runs = 0;
    let after_run_id = state.last_compacted_run_id.clone();

    let messages = if is_agent_mode(task_id) {
        // Agent 模式：加载 agent 专属历史
        let agent_run_dir = get_agent_at_run_dir(&history_manager.workspace_root, task_id);
        load_agent_history_messages(&agent_run_dir, task_id, max_runs)
    } else {
        // Task 模式：加载 task 历史
        let at_run_dir = get_task_at_run_dir(&history_manager.workspace_root, task_id);
        // history_mode 默认 "one_on_one"，所以 filter_by_agent = true
        // 但统计时我们想要所有消息，所以用 filter_by_agent = false (workgroup 模式)
        load_history_messages(&at_run_dir, task_id, "", max_runs, false, after_run_id.as_deref())
    };

    let history_tokens = estimate_messages_tokens(&messages);
    let recent_messages_count = messages.len();

    HistoryStats {
        history_summary_tokens: summary_tokens,
        history_messages_tokens: history_tokens,
        has_summary: state.summary.is_some(),
        recent_messages_count,
    }
}

/// 估算完整输入 token（包含 context）
///
/// # 参数
/// - `history_manager`: HistoryManager 实例
/// - `task_id`: 任务 ID
/// - `agent_id`: Agent ID（用于获取 system prompt）
/// - `user_input`: 用户当前输入
/// - `focused_file`: 当前打开的文件路径（可选）
/// - `selection`: 当前选中的文本（可选）
pub async fn estimate_total_tokens(
    history_manager: &HistoryManager,
    task_id: &str,
    agent_id: &str,
    user_input: Option<&str>,
    _focused_file: Option<&str>,
    _selection: Option<&str>,
) -> TokenEstimate {
    let state = history_manager.get_state(task_id).await;

    // 1. 估算 System Prompt（不含 History Summary）
    // 大致估算：AGENTS.md + TOOLS.md + 工作目录信息
    let system_tokens = 1500; // 可从实际 prompt 计算

    // 2. History Summary token 数
    let summary_tokens = state
        .summary
        .as_ref()
        .map(|s| estimate_text_tokens(s))
        .unwrap_or(0);

    // 3. 使用 loader.rs 的函数加载 Recent History
    // 只加载 last_compacted_run_id 之后的消息
    let max_runs = state.keep_recent_count;
    let after_run_id = state.last_compacted_run_id;

    let messages = if is_agent_mode(task_id) {
        let agent_run_dir = get_agent_at_run_dir(&history_manager.workspace_root, agent_id);
        load_agent_history_messages(&agent_run_dir, agent_id, max_runs)
    } else {
        let at_run_dir = get_task_at_run_dir(&history_manager.workspace_root, task_id);
        load_history_messages(&at_run_dir, task_id, agent_id, max_runs, true, after_run_id.as_deref())
    };

    let history_tokens = estimate_messages_tokens(&messages);
    let recent_messages_count = messages.len();

    // 4. 用户输入 token
    let input_tokens = user_input
        .map(|s| estimate_text_tokens(s))
        .unwrap_or(0);

    // 5. 估算 focused file 和 selection 的 token
    // TODO: 实际从文件内容计算
    let context_tokens = 0;

    TokenEstimate {
        system_prompt_tokens: system_tokens,
        history_summary_tokens: summary_tokens,
        history_messages_tokens: history_tokens,
        user_input_tokens: input_tokens,
        context_tokens,
        total_tokens: system_tokens + summary_tokens + history_tokens + input_tokens + context_tokens,
        has_summary: state.summary.is_some(),
        recent_messages_count,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_estimate_text_tokens() {
        // 英文
        assert_eq!(estimate_text_tokens("hello world"), 2); // 11 chars / 4 = 2

        // 中文
        assert_eq!(estimate_text_tokens("你好世界"), 1); // 4 chars / 4 = 1

        // 混合
        assert_eq!(estimate_text_tokens("hello 你好"), 2); // 8 chars / 4 = 2
    }

    #[test]
    fn test_estimate_messages_tokens() {
        let messages = vec![
            ChatMessage {
                role: "user".to_string(),
                content: Some("你好".to_string()),
                tool_calls: None,
                tool_call_id: None,
                name: None,
            },
            ChatMessage {
                role: "assistant".to_string(),
                content: Some("hello world".to_string()),
                tool_calls: None,
                tool_call_id: None,
                name: None,
            },
        ];

        let tokens = estimate_messages_tokens(&messages);
        // "你好" = 1, "hello world" = 2
        assert_eq!(tokens, 3);
    }
}