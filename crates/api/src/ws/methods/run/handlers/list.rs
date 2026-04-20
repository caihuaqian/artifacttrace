//! runs.list handler and related utilities.

use std::path::PathBuf;

use crate::config::get_workspace_root;
use crate::ws::message::*;

use super::super::utils;
use super::utils::parse_run_from_trace;

/// runs.list - 列出所有 Run
pub fn handle_runs_list(msg: &ClientMessage) -> ServerMessage {
    let params: Result<RunsListParams, _> = msg.parse_payload();
    let workspace_root = get_workspace_root();

    if !workspace_root.exists() {
        return ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::WorkspaceNotInitialized, "Workspace not initialized");
    }

    let runs = match params {
        Ok(p) => {
            if let Some(task_id) = p.task_id {
                list_runs_for_task(&workspace_root, &task_id)
            } else {
                list_all_runs(&workspace_root)
            }
        }
        Err(_) => list_all_runs(&workspace_root),
    };

    ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
        "runs": runs
    }))
}

/// List runs for a specific task.
pub fn list_runs_for_task(workspace_root: &PathBuf, task_id: &str) -> Vec<serde_json::Value> {
    let at_run_dir = utils::get_task_at_run_dir(workspace_root, task_id);
    let mut runs = Vec::new();

    if !at_run_dir.exists() {
        return runs;
    }

    if let Ok(entries) = std::fs::read_dir(&at_run_dir) {
        for entry in entries.flatten() {
            let run_dir = entry.path();
            if run_dir.is_dir() {
                let trace_path = run_dir.join("trace.jsonl");
                if trace_path.exists() {
                    let run_id = run_dir.file_name().unwrap().to_string_lossy().to_string();
                    runs.push(parse_run_from_trace(&trace_path, &run_id, task_id, ""));
                }
            }
        }
    }

    runs.sort_by(|a, b| {
        let a_time = a.get("started_at").and_then(|t| t.as_str()).unwrap_or("");
        let b_time = b.get("started_at").and_then(|t| t.as_str()).unwrap_or("");
        b_time.cmp(a_time)
    });

    runs
}

/// List all runs across all tasks.
pub fn list_all_runs(workspace_root: &PathBuf) -> Vec<serde_json::Value> {
    let tasks_dir = workspace_root.join("tasks");
    let mut runs = Vec::new();

    if !tasks_dir.exists() {
        return runs;
    }

    if let Ok(task_entries) = std::fs::read_dir(&tasks_dir) {
        for task_entry in task_entries.flatten() {
            let task_dir = task_entry.path();
            if task_dir.is_dir() {
                let at_run_dir = task_dir.join(".at").join("run");
                if at_run_dir.exists() {
                    if let Ok(run_entries) = std::fs::read_dir(&at_run_dir) {
                        for run_entry in run_entries.flatten() {
                            let run_dir = run_entry.path();
                            if run_dir.is_dir() {
                                let trace_path = run_dir.join("trace.jsonl");
                                if trace_path.exists() {
                                    let run_id = run_dir.file_name().unwrap().to_string_lossy().to_string();
                                    let task_id = task_dir.file_name().unwrap().to_string_lossy().to_string();
                                    runs.push(parse_run_from_trace(&trace_path, &run_id, &task_id, ""));
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    runs.sort_by(|a, b| {
        let a_time = a.get("started_at").and_then(|t| t.as_str()).unwrap_or("");
        let b_time = b.get("started_at").and_then(|t| t.as_str()).unwrap_or("");
        b_time.cmp(a_time)
    });

    runs
}