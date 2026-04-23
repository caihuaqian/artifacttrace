//! Trace 补全模块
//!
//! 用于检测和修复不完整的 trace.jsonl
//!
//! 当用户执行一个 RUN 时，后端被关掉，此时：
//! 1. `trace.jsonl` 日志不完整（有 `run_started`，但没有 `run_completed`/`run_failed`/`run_cancelled`）
//! 2. 前端认为 RUN 还在 running 状态
//! 3. 用户尝试停止时，后端报错：`Run not found for cancellation`
//!
//! 本模块用于解决这个问题：当 `cancel_by_run_id` 找不到正在运行的 RUN 时，
//! 检查该 RUN 的 `trace.jsonl` 是否存在，如果存在但不完整，补全它。

use std::path::PathBuf;
use std::io::Write;
use artifacttrace_core::{TraceEvent, TraceEventType, DpmlHead};

/// 终止事件类型
const TERMINAL_EVENTS: &[&str] = &[
    "run_completed",
    "run_failed",
    "run_cancelled",
];

/// trace.jsonl 检查结果
#[derive(Debug)]
pub enum TraceCheckResult {
    /// trace 不存在
    NotFound,
    /// trace 完整
    Complete,
    /// trace 不完整，需要补全
    Incomplete(TraceState),
}

/// 不完整 trace 的状态
#[derive(Debug)]
pub struct TraceState {
    pub run_id: String,
    pub task_id: String,
    pub agent_id: String,
    pub last_event_type: String,
    pub last_step_id: Option<String>,
    pub last_model_call_id: Option<String>,
    pub last_tool_call_id: Option<String>,
    /// 最后一个事件的 tool_name（用于 tool_call_failed）
    pub last_tool_name: Option<String>,
    /// 最后一个事件的 model_name（用于 model_call_failed）
    pub last_model_name: Option<String>,
}

/// 检查 trace.jsonl 是否完整
pub fn check_trace_completeness(trace_path: &PathBuf) -> TraceCheckResult {
    if !trace_path.exists() {
        return TraceCheckResult::NotFound;
    }

    let content = match std::fs::read_to_string(trace_path) {
        Ok(c) => c,
        Err(_) => return TraceCheckResult::NotFound,
    };

    let mut state = TraceState {
        run_id: String::new(),
        task_id: String::new(),
        agent_id: String::new(),
        last_event_type: String::new(),
        last_step_id: None,
        last_model_call_id: None,
        last_tool_call_id: None,
        last_tool_name: None,
        last_model_name: None,
    };

    for line in content.lines() {
        if line.is_empty() { continue; }

        if let Ok(json) = serde_json::from_str::<serde_json::Value>(line) {
            let event_type = json.get("event_type")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();

            // 检查是否是终止事件
            if TERMINAL_EVENTS.contains(&event_type.as_str()) {
                return TraceCheckResult::Complete;
            }

            // 更新状态
            state.last_event_type = event_type.clone();

            // 提取 run_id, task_id, agent_id
            if state.run_id.is_empty() {
                state.run_id = json.get("run_id").and_then(|v| v.as_str()).unwrap_or("").to_string();
            }
            if state.task_id.is_empty() {
                state.task_id = json.get("task_id").and_then(|v| v.as_str()).unwrap_or("").to_string();
            }
            if state.agent_id.is_empty() {
                state.agent_id = json.get("agent_id").and_then(|v| v.as_str()).unwrap_or("").to_string();
            }

            // 提取最后的事件 ID
            if let Some(step_id) = json.get("step_id").and_then(|v| v.as_str()) {
                state.last_step_id = Some(step_id.to_string());
            }

            // 提取 model_call_id
            if event_type.starts_with("model_call") {
                state.last_model_call_id = json.get("model_call_id")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
                // 提取 model_name from tail
                if let Some(tail) = json.get("tail") {
                    if let Some(algo) = tail.get("algorithm") {
                        state.last_model_name = algo.get("algo_id")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string());
                    }
                }
            }

            // 提取 tool_call_id 和 tool_name
            if event_type.starts_with("tool_call") {
                state.last_tool_call_id = json.get("tool_call_id")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
                // 提取 tool_name from tail
                if let Some(tail) = json.get("tail") {
                    if let Some(algo) = tail.get("algorithm") {
                        state.last_tool_name = algo.get("algo_id")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string());
                    }
                }
            }
        }
    }

    // 没有终止事件，trace 不完整
    if !state.last_event_type.is_empty() && !state.run_id.is_empty() {
        TraceCheckResult::Incomplete(state)
    } else {
        TraceCheckResult::NotFound
    }
}

/// 补全不完整的 trace.jsonl
pub fn repair_trace(trace_path: &PathBuf, state: &TraceState) -> Result<(), String> {
    let events_to_add = generate_repair_events(state);

    if events_to_add.is_empty() {
        return Ok(());
    }

    // 追加写入
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(trace_path)
        .map_err(|e| format!("Failed to open trace file: {}", e))?;

    for event in &events_to_add {
        let json = serde_json::to_string(event)
            .map_err(|e| format!("Failed to serialize event: {}", e))?;
        writeln!(file, "{}", json)
            .map_err(|e| format!("Failed to write event: {}", e))?;
    }

    tracing::info!(
        "Repaired trace for run {}: added {} events",
        state.run_id,
        events_to_add.len()
    );

    Ok(())
}

/// 根据最后事件生成需要补全的事件列表（server shutdown）
fn generate_repair_events(state: &TraceState) -> Vec<TraceEvent> {
    let mut events = Vec::new();
    let error_msg = "Run interrupted (server shutdown)".to_string();

    match state.last_event_type.as_str() {
        // tool_call 进行中，需要补全 tool_call_failed
        "tool_call_started" => {
            if let (Some(tool_call_id), Some(tool_name)) = (&state.last_tool_call_id, &state.last_tool_name) {
                events.push(TraceEvent::tool_call_failed(
                    &state.run_id,
                    &state.agent_id,
                    tool_call_id,
                    tool_name,
                    &error_msg,
                ));
            }
        }
        _ => {}
    }

    // model_call 进行中，需要补全 model_call_failed
    // 条件：最后事件是 tool_call 系列（说明 tool_call 是在 model_call 中进行的）或者 model_call_started
    if state.last_event_type.starts_with("tool_call")
        || state.last_event_type == "model_call_started"
    {
        if let Some(model_call_id) = &state.last_model_call_id {
            let model_name = state.last_model_name.as_deref().unwrap_or("unknown");
            events.push(TraceEvent::model_call_failed(
                &state.run_id,
                &state.agent_id,
                model_call_id,
                model_name,
                &error_msg,
            ));
        }
    }

    // 最后补全 run_failed
    events.push(TraceEvent::run_failed(&state.run_id, &state.agent_id, &error_msg));

    events
}

/// 根据最后事件生成需要补全的事件列表（用户取消）
fn generate_cancel_events(state: &TraceState) -> Vec<TraceEvent> {
    let mut events = Vec::new();
    let error_msg = "Cancelled by user".to_string();

    // 不需要补全 tool_call_failed 或 model_call_failed
    // 因为用户取消时，这些可能还在进行中，不需要闭环

    // 直接写入 run_cancelled
    events.push(TraceEvent::new(TraceEventType::RunCancelled, &state.run_id, &state.agent_id)
        .with_head(DpmlHead::failed(error_msg)));

    events
}

/// 根据 run_id 查找 run 目录
///
/// 搜索范围：
/// 1. tasks/{task_id}/.at/run/{run_id}
/// 2. agents/{agent_id}/run/{run_id}
pub fn find_run_dir_by_run_id(workspace_root: &PathBuf, run_id: &str) -> Result<Option<PathBuf>, String> {
    // 1. 搜索 tasks 目录
    let tasks_dir = workspace_root.join("tasks");
    if tasks_dir.exists() {
        if let Ok(entries) = std::fs::read_dir(&tasks_dir) {
            for entry in entries.flatten() {
                let task_dir = entry.path();
                if task_dir.is_dir() {
                    let run_dir = task_dir.join(".at").join("run").join(run_id);
                    if run_dir.exists() {
                        return Ok(Some(run_dir));
                    }
                }
            }
        }
    }

    // 2. 搜索 agents 目录
    let agents_dir = workspace_root.join("agents");
    if agents_dir.exists() {
        if let Ok(entries) = std::fs::read_dir(&agents_dir) {
            for entry in entries.flatten() {
                let agent_dir = entry.path();
                if agent_dir.is_dir() {
                    let run_dir = agent_dir.join("run").join(run_id);
                    if run_dir.exists() {
                        return Ok(Some(run_dir));
                    }
                }
            }
        }
    }

    Ok(None)
}

/// 更新 SUMMARY.txt（可选）
fn update_summary(run_dir: &PathBuf, _state: &TraceState) -> Result<(), String> {
    let summary_path = run_dir.join("SUMMARY.txt");

    // 读取现有内容
    let existing = if summary_path.exists() {
        std::fs::read_to_string(&summary_path).unwrap_or_default()
    } else {
        String::new()
    };

    // 在末尾追加中断信息
    let append = format!(
        "\n\n[Interrupted]\nRun interrupted by server shutdown at {}\nStatus: Failed\n",
        chrono::Utc::now().to_rfc3339()
    );

    std::fs::write(&summary_path, existing + &append)
        .map_err(|e| format!("Failed to update SUMMARY.txt: {}", e))?;

    Ok(())
}

/// 查找并修复不完整的 trace
///
/// 用于 cancel_by_run_id 调用，当 RUN 不在内存中时
pub fn find_and_repair_trace(workspace_root: &PathBuf, run_id: &str) -> bool {
    match find_run_dir_by_run_id(workspace_root, run_id) {
        Ok(Some(run_dir)) => {
            let trace_path = run_dir.join("trace.jsonl");

            match check_trace_completeness(&trace_path) {
                TraceCheckResult::NotFound => {
                    tracing::warn!("Trace file not found for run {}", run_id);
                    false
                }
                TraceCheckResult::Complete => {
                    tracing::info!("Trace already complete for run {}", run_id);
                    true  // 已经完成，返回 true（表示"已处理"）
                }
                TraceCheckResult::Incomplete(state) => {
                    tracing::info!("Trace incomplete for run {}, repairing...", run_id);
                    match repair_trace(&trace_path, &state) {
                        Ok(_) => {
                            // 尝试更新 SUMMARY.txt（失败不影响主流程）
                            let _ = update_summary(&run_dir, &state);
                            tracing::info!("Trace repaired for run {}", run_id);
                            true
                        }
                        Err(e) => {
                            tracing::error!("Failed to repair trace: {}", e);
                            false
                        }
                    }
                }
            }
        }
        Ok(None) => {
            tracing::warn!("Run {} not found in workspace", run_id);
            false
        }
        Err(e) => {
            tracing::error!("Error finding run dir: {}", e);
            false
        }
    }
}

/// 查找并修复不完整的 trace（写入 run_cancelled）
///
/// 用于用户主动取消，当 RUN 不在内存中时
pub fn find_and_repair_trace_as_cancelled(workspace_root: &PathBuf, run_id: &str) -> bool {
    match find_run_dir_by_run_id(workspace_root, run_id) {
        Ok(Some(run_dir)) => {
            let trace_path = run_dir.join("trace.jsonl");

            match check_trace_completeness(&trace_path) {
                TraceCheckResult::NotFound => {
                    tracing::warn!("Trace file not found for run {}", run_id);
                    false
                }
                TraceCheckResult::Complete => {
                    tracing::info!("Trace already complete for run {}", run_id);
                    true  // 已经完成，返回 true（表示"已处理"）
                }
                TraceCheckResult::Incomplete(state) => {
                    tracing::info!("Trace incomplete for run {}, writing run_cancelled...", run_id);

                    // 生成取消事件
                    let events_to_add = generate_cancel_events(&state);
                    if events_to_add.is_empty() {
                        return true;
                    }

                    // 追加写入
                    let file = std::fs::OpenOptions::new()
                        .append(true)
                        .open(&trace_path)
                        .map_err(|e| {
                            tracing::error!("Failed to open trace file: {}", e);
                            e.to_string()
                        })
                        .ok();

                    if let Some(mut file) = file {
                        for event in &events_to_add {
                            let json = serde_json::to_string(event)
                                .map_err(|e| format!("Failed to serialize event: {}", e))
                                .ok();
                            if let Some(json) = json {
                                use std::io::Write;
                                if let Err(e) = writeln!(file, "{}", json) {
                                    tracing::error!("Failed to write event: {}", e);
                                }
                            }
                        }
                    }

                    tracing::info!("Written run_cancelled to trace for run {}", run_id);
                    true
                }
            }
        }
        Ok(None) => {
            tracing::warn!("Run {} not found in workspace", run_id);
            false
        }
        Err(e) => {
            tracing::error!("Error finding run dir: {}", e);
            false
        }
    }
}