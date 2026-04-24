//! Trace Loader - 从 trace.jsonl 加载历史消息
//!
//! 负责 Layer 3 (Recent Conversation) 的加载：
//! - 从 task/agent 的 run 目录加载最近的历史消息
//! - 支持 workgroup 模式和 one-on-one 模式

use std::path::PathBuf;

use artifacttrace_llm::ChatMessage;

use super::parser::parse_run_messages;

// ============================================================================
// 常量配置
// ============================================================================

/// 默认上下文限制（字符数）
const DEFAULT_CONTEXT_LIMIT: usize = 50_000;

// ============================================================================
// 主要加载函数
// ============================================================================

/// 从 task 的 run 目录加载历史消息
///
/// # Arguments
/// * `at_run_dir` - task 的 .at/run 目录路径
/// * `_task_id` - task ID（未使用，保持兼容性）
/// * `current_agent_id` - 当前运行的 agent ID
/// * `max_runs` - 最大加载 run 数量（0 表示不限制）
/// * `filter_by_agent` - 是否按 agent 过滤（one_on_one 模式）
/// * `after_run_id` - 只加载在这个 run_id 之后的 run
pub fn load_history_messages(
    at_run_dir: &PathBuf,
    _task_id: &str,
    current_agent_id: &str,
    max_runs: usize,
    filter_by_agent: bool,
    after_run_id: Option<&str>,
) -> Vec<ChatMessage> {
    if !at_run_dir.exists() {
        tracing::debug!("load_history_messages: at_run_dir does not exist: {:?}", at_run_dir);
        return Vec::new();
    }

    // 收集所有 run 并按创建时间排序
    let mut run_dirs: Vec<(String, PathBuf, Option<String>, String)> = Vec::new();

    if let Ok(entries) = std::fs::read_dir(at_run_dir) {
        for entry in entries.flatten() {
            let run_dir = entry.path();
            if run_dir.is_dir() {
                let trace_path = run_dir.join("trace.jsonl");
                if trace_path.exists() {
                    let (_, trace_agent_id) = parse_task_agent_from_trace(&trace_path);

                    tracing::debug!(
                        "load_history_messages: checking run {}, trace_agent_id={}, current_agent_id={}, filter_by_agent={}",
                        run_dir.file_name().unwrap().to_string_lossy(),
                        trace_agent_id,
                        current_agent_id,
                        filter_by_agent
                    );

                    if !filter_by_agent || trace_agent_id == current_agent_id {
                        let run_id = run_dir.file_name().unwrap().to_string_lossy().to_string();
                        let created_at = get_run_created_at(&trace_path);
                        run_dirs.push((run_id, run_dir, created_at, trace_agent_id));
                    }
                }
            }
        }
    }

    tracing::debug!(
        "load_history_messages: collected {} runs, after_run_id={:?}",
        run_dirs.len(),
        after_run_id
    );

    // 按创建时间正序（旧的在前）
    run_dirs.sort_by(|a, b| {
        let a_time = a.2.as_deref().unwrap_or("");
        let b_time = b.2.as_deref().unwrap_or("");
        a_time.cmp(b_time)
    });

    // 如果指定了 after_run_id，只保留它之后的 run
    if let Some(after_id) = after_run_id {
        let after_index = run_dirs.iter().position(|(id, _, _, _)| id == after_id);
        if let Some(idx) = after_index {
            tracing::debug!(
                "load_history_messages: filtering runs after {} (index {}), keeping {} runs",
                after_id, idx, run_dirs.len() - idx - 1
            );
            run_dirs.drain(0..idx + 1);
        } else {
            tracing::debug!(
                "load_history_messages: after_run_id {} not found, keeping all {} runs",
                after_id, run_dirs.len()
            );
        }
    }

    // 限制数量（max_runs=0 表示不限制）
    if max_runs > 0 && run_dirs.len() > max_runs {
        run_dirs.drain(0..run_dirs.len() - max_runs);
    }

    let run_dirs_count = run_dirs.len();

    // 从每个 run 解析消息
    let mut messages = Vec::new();

    for (_run_id, run_dir, _, run_agent_id) in run_dirs {
        // workgroup 模式下需要知道当前 agent_id 来决定消息格式
        let current_agent: Option<&str> = if filter_by_agent {
            None  // one_on_one 模式，不需要区分
        } else {
            Some(current_agent_id)  // workgroup 模式，需要区分
        };
        let run_messages = parse_run_messages(&run_dir, run_agent_id.as_str(), current_agent);
        messages.extend(run_messages);

        // 检查是否超过限制
        let total_chars: usize = messages.iter()
            .map(|m| m.content.as_ref().map(|c| c.len()).unwrap_or(0))
            .sum();
        if total_chars > DEFAULT_CONTEXT_LIMIT {
            break;
        }
    }

    tracing::debug!(
        "load_history_messages: loaded {} messages from {} runs",
        messages.len(), run_dirs_count
    );

    messages
}

/// 从 agent 的 run 目录加载历史消息
///
/// # Arguments
/// * `agent_run_dir` - agent 的 run 目录路径
/// * `current_agent_id` - 当前 agent ID
/// * `max_runs` - 最大加载 run 数量
pub fn load_agent_history_messages(
    agent_run_dir: &PathBuf,
    current_agent_id: &str,
    max_runs: usize,
) -> Vec<ChatMessage> {
    if !agent_run_dir.exists() {
        tracing::debug!(
            "load_agent_history_messages: agent_run_dir does not exist: {:?}",
            agent_run_dir
        );
        return Vec::new();
    }

    // 收集所有 run
    let mut run_dirs: Vec<(String, PathBuf, Option<String>)> = Vec::new();

    if let Ok(entries) = std::fs::read_dir(agent_run_dir) {
        for entry in entries.flatten() {
            let run_dir = entry.path();
            if run_dir.is_dir() {
                let trace_path = run_dir.join("trace.jsonl");
                if trace_path.exists() {
                    let run_id = run_dir.file_name().unwrap().to_string_lossy().to_string();
                    let created_at = get_run_created_at(&trace_path);
                    run_dirs.push((run_id, run_dir, created_at));
                }
            }
        }
    }

    tracing::debug!(
        "load_agent_history_messages: collected {} runs from {:?}, max_runs={}",
        run_dirs.len(), agent_run_dir, max_runs
    );

    // 按创建时间正序
    run_dirs.sort_by(|a, b| {
        let a_time = a.2.as_deref().unwrap_or("");
        let b_time = b.2.as_deref().unwrap_or("");
        a_time.cmp(b_time)
    });

    // 限制数量（max_runs=0 表示不限制）
    if max_runs > 0 && run_dirs.len() > max_runs {
        run_dirs.drain(0..run_dirs.len() - max_runs);
    }

    let run_dirs_count = run_dirs.len();

    // 解析消息
    let mut messages = Vec::new();

    for (_run_id, run_dir, _) in run_dirs {
        // agent 模式下，消息都来自自己，不需要区分 workgroup
        let run_messages = parse_run_messages(&run_dir, current_agent_id, None);
        messages.extend(run_messages);

        let total_chars: usize = messages.iter()
            .map(|m| m.content.as_ref().map(|c| c.len()).unwrap_or(0))
            .sum();
        if total_chars > DEFAULT_CONTEXT_LIMIT {
            break;
        }
    }

    tracing::debug!(
        "load_agent_history_messages: loaded {} messages from {} runs",
        messages.len(), run_dirs_count
    );

    messages
}

// ============================================================================
// 辅助函数
// ============================================================================

/// 从 trace.jsonl 解析 task_id 和 agent_id
fn parse_task_agent_from_trace(trace_path: &PathBuf) -> (String, String) {
    let events = read_trace_events(trace_path).unwrap_or_default();
    let mut task_id = String::new();
    let mut agent_id = String::new();

    for event in &events {
        if let Ok(json) = serde_json::from_str::<serde_json::Value>(event) {
            if task_id.is_empty() {
                if let Some(tid) = json.get("task_id").and_then(|t| t.as_str()) {
                    task_id = tid.to_string();
                }
            }
            if agent_id.is_empty() {
                if let Some(aid) = json.get("agent_id").and_then(|a| a.as_str()) {
                    agent_id = aid.to_string();
                }
            }
            if !task_id.is_empty() && !agent_id.is_empty() {
                break;
            }
        }
    }

    (task_id, agent_id)
}

/// 从 trace.jsonl 读取所有事件
fn read_trace_events(trace_path: &PathBuf) -> Result<Vec<String>, std::io::Error> {
    let content = std::fs::read_to_string(trace_path)?;
    Ok(content.lines().filter(|l| !l.is_empty()).map(|l| l.to_string()).collect())
}

/// 获取 run 创建时间
fn get_run_created_at(trace_path: &PathBuf) -> Option<String> {
    if !trace_path.exists() {
        return None;
    }

    if let Ok(content) = std::fs::read_to_string(trace_path) {
        for line in content.lines() {
            if line.is_empty() { continue; }
            if let Ok(json) = serde_json::from_str::<serde_json::Value>(line) {
                let event_type = json.get("event_type")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                if event_type == "run_started" {
                    return json.get("timestamp")
                        .and_then(|t| t.as_i64())
                        .and_then(|ts| chrono::DateTime::from_timestamp_millis(ts))
                        .map(|dt| dt.to_rfc3339());
                }
            }
        }
    }
    None
}