//! runs.history handler and related utilities.

use std::path::PathBuf;

use crate::config::get_workspace_root;
use crate::ws::message::*;

use super::super::utils;

/// runs.history - 获取历史 runs 列表
pub fn handle_runs_history(msg: &ClientMessage) -> ServerMessage {
    let params: Result<RunsHistoryParams, _> = msg.parse_payload();

    match params {
        Ok(p) => {
            let workspace_root = get_workspace_root();

            let (runs_dir, agent_filter) = if let Some(task_id) = &p.task_id {
                let dir = utils::get_task_at_run_dir(&workspace_root, task_id);
                (dir, p.agent_id.clone())
            } else if let Some(agent_id) = &p.agent_id {
                let dir = utils::get_agent_at_run_dir(&workspace_root, agent_id);
                (dir, None)
            } else {
                return ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Either task_id or agent_id is required");
            };

            let count = p.count.unwrap_or(20);
            let (runs, total) = list_history_runs_detail(&runs_dir, p.offset, count, agent_filter.as_deref());

            ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                "runs": runs,
                "total": total,
                "offset": p.offset,
                "count": count
            }))
        }
        Err(_) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid parameters"),
    }
}

/// List history runs with details.
pub fn list_history_runs_detail(
    runs_dir: &PathBuf,
    offset: usize,
    count: usize,
    agent_filter: Option<&str>,
) -> (Vec<serde_json::Value>, usize) {
    let mut runs = Vec::new();

    if !runs_dir.exists() {
        return (runs, 0);
    }

    let mut run_dirs: Vec<(String, PathBuf, Option<String>, Option<String>)> = Vec::new();

    if let Ok(entries) = std::fs::read_dir(runs_dir) {
        for entry in entries.flatten() {
            let run_dir = entry.path();
            if run_dir.is_dir() {
                let run_id = run_dir.file_name().unwrap().to_string_lossy().to_string();
                let trace_path = run_dir.join("trace.jsonl");
                let (created_at, agent_id) = get_run_created_at_and_agent(&trace_path);
                run_dirs.push((run_id, run_dir, created_at, agent_id));
            }
        }
    }

    if let Some(filter_agent) = agent_filter {
        run_dirs = run_dirs.into_iter()
            .filter(|(_, _, _, agent_id)| agent_id.as_deref() == Some(filter_agent))
            .collect();
    }

    run_dirs.sort_by(|a, b| {
        let a_time = a.2.as_deref().unwrap_or("");
        let b_time = b.2.as_deref().unwrap_or("");
        b_time.cmp(a_time)
    });

    let total = run_dirs.len();

    for (run_id, run_dir, _, _) in run_dirs.into_iter().skip(offset).take(count) {
        let detail = parse_run_details(&run_dir, &run_id);
        runs.push(detail);
    }

    (runs, total)
}

/// Get run creation time and agent from trace file.
fn get_run_created_at_and_agent(trace_path: &PathBuf) -> (Option<String>, Option<String>) {
    if !trace_path.exists() {
        return (None, None);
    }

    if let Ok(content) = std::fs::read_to_string(trace_path) {
        for line in content.lines() {
            if line.is_empty() { continue; }
            if let Ok(json) = serde_json::from_str::<serde_json::Value>(line) {
                let event_type = json.get("event_type").and_then(|v| v.as_str()).unwrap_or("");
                if event_type == "run_started" {
                    let created_at = json.get("timestamp").and_then(|t| t.as_i64())
                        .and_then(|ts| chrono::DateTime::from_timestamp_millis(ts))
                        .map(|dt| dt.to_rfc3339());
                    let agent_id = json.get("agent_id").and_then(|v| v.as_str()).map(|s| s.to_string());
                    return (created_at, agent_id);
                }
            }
        }
    }
    (None, None)
}

/// Parse run details from directory.
/// Merges events from both trace.jsonl and trace.background.jsonl
fn parse_run_details(run_dir: &PathBuf, run_id: &str) -> serde_json::Value {
    let trace_path = run_dir.join("trace.jsonl");
    let background_trace_path = run_dir.join("trace.background.jsonl");

    let mut status = "pending".to_string();
    let mut created_at: Option<String> = None;
    let mut completed_at: Option<String> = None;
    let mut events: Vec<(i64, serde_json::Value)> = Vec::new();

    // Read main trace.jsonl
    if trace_path.exists() {
        if let Ok(content) = std::fs::read_to_string(&trace_path) {
            for line in content.lines() {
                if line.is_empty() { continue; }

                if let Ok(json) = serde_json::from_str::<serde_json::Value>(line) {
                    let event_type = json.get("event_type").and_then(|v| v.as_str()).unwrap_or("");
                    let timestamp = json.get("timestamp").and_then(|t| t.as_i64()).unwrap_or(0);

                    match event_type {
                        "run_started" => {
                            status = "running".to_string();
                            if let Some(dt) = chrono::DateTime::from_timestamp_millis(timestamp) {
                                created_at = Some(dt.to_rfc3339());
                            }
                        }
                        "run_completed" => {
                            status = "completed".to_string();
                            if let Some(dt) = chrono::DateTime::from_timestamp_millis(timestamp) {
                                completed_at = Some(dt.to_rfc3339());
                            }
                        }
                        "run_failed" => {
                            status = "failed".to_string();
                            if let Some(dt) = chrono::DateTime::from_timestamp_millis(timestamp) {
                                completed_at = Some(dt.to_rfc3339());
                            }
                        }
                        _ => {}
                    }

                    events.push((timestamp, json));
                }
            }
        }
    }

    // Read background trace.jsonl and merge
    if background_trace_path.exists() {
        if let Ok(content) = std::fs::read_to_string(&background_trace_path) {
            for line in content.lines() {
                if line.is_empty() { continue; }

                if let Ok(json) = serde_json::from_str::<serde_json::Value>(line) {
                    let timestamp = json.get("timestamp").and_then(|t| t.as_i64()).unwrap_or(0);
                    events.push((timestamp, json));
                }
            }
        }
    }

    // Sort events by timestamp
    events.sort_by_key(|(ts, _)| *ts);

    // Extract just the JSON values (without timestamp tuple)
    let sorted_events: Vec<serde_json::Value> = events.into_iter().map(|(_, json)| json).collect();

    serde_json::json!({
        "id": run_id,
        "status": status,
        "created_at": created_at,
        "completed_at": completed_at,
        "events": sorted_events
    })
}