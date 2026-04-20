//! Utilities for run handlers.

use std::path::PathBuf;

use crate::ws::message::*;

pub use super::super::utils;

/// Validate runs.start request parameters.
pub fn validate_request(workspace_root: &PathBuf, request: &RunsStartParams, mode: &str) -> Result<(String, String), String> {
    if mode == "agent" {
        let agent_id = request.agent_id.clone().unwrap_or_default();
        if agent_id.is_empty() {
            return Err("agent_id is required for agent mode".to_string());
        }
        let agent_dir = workspace_root.join("agents").join(&agent_id);
        if !agent_dir.exists() {
            return Err(format!("Agent {} not found", agent_id));
        }
        Ok((format!("agent:{}", agent_id), agent_id))
    } else {
        let task_id = request.task_id.clone().unwrap_or_default();
        let agent_id = request.agent_id.clone().unwrap_or_default();
        if task_id.is_empty() || agent_id.is_empty() {
            return Err("task_id and agent_id are required for task mode".to_string());
        }
        let task_dir = workspace_root.join("tasks").join(&task_id);
        if !task_dir.exists() {
            return Err(format!("Task {} not found", task_id));
        }
        Ok((task_id, agent_id))
    }
}

/// Find run anywhere in workspace (agents or tasks).
pub fn find_run_anywhere(workspace_root: &PathBuf, run_id: &str) -> Option<(String, PathBuf, String)> {
    // 先在 agents 目录中查找
    let agents_dir = workspace_root.join("agents");
    if agents_dir.exists() {
        if let Ok(entries) = std::fs::read_dir(&agents_dir) {
            for entry in entries.flatten() {
                let agent_dir = entry.path();
                if agent_dir.is_dir() {
                    let run_dir = agent_dir.join("run").join(run_id);
                    if run_dir.exists() {
                        let agent_id = agent_dir.file_name().unwrap().to_string_lossy().to_string();
                        return Some((format!("agent:{}", agent_id), run_dir, agent_id));
                    }
                }
            }
        }
    }

    // 再在 tasks 目录中查找
    let tasks_dir = workspace_root.join("tasks");
    if tasks_dir.exists() {
        if let Ok(entries) = std::fs::read_dir(&tasks_dir) {
            for entry in entries.flatten() {
                let task_dir = entry.path();
                if task_dir.is_dir() {
                    let run_dir = task_dir.join(".at").join("run").join(run_id);
                    if run_dir.exists() {
                        let task_id = task_dir.file_name().unwrap().to_string_lossy().to_string();
                        let trace_path = run_dir.join("trace.jsonl");
                        let (_, agent_id) = parse_task_agent_from_trace(&trace_path);
                        return Some((task_id, run_dir, agent_id));
                    }
                }
            }
        }
    }

    None
}

/// Parse task_id and agent_id from trace file.
pub fn parse_task_agent_from_trace(trace_path: &PathBuf) -> (String, String) {
    if let Ok(content) = std::fs::read_to_string(trace_path) {
        for line in content.lines() {
            if line.is_empty() { continue; }
            if let Ok(json) = serde_json::from_str::<serde_json::Value>(line) {
                let event_type = json.get("event_type").and_then(|v| v.as_str()).unwrap_or("");
                if event_type == "run_started" {
                    let task_id = json.get("task_id").and_then(|t| t.as_str()).unwrap_or("").to_string();
                    let agent_id = json.get("agent_id").and_then(|a| a.as_str()).unwrap_or("").to_string();
                    return (task_id, agent_id);
                }
            }
        }
    }
    (String::new(), String::new())
}

/// Parse run info from trace file.
pub fn parse_run_from_trace(trace_path: &PathBuf, run_id: &str, task_id: &str, agent_id: &str) -> serde_json::Value {
    let mut status = "pending".to_string();
    let mut started_at: Option<String> = None;
    let mut completed_at: Option<String> = None;
    let mut resolved_task_id = task_id.to_string();
    let mut resolved_agent_id = agent_id.to_string();

    if trace_path.exists() {
        if let Ok(content) = std::fs::read_to_string(trace_path) {
            for line in content.lines() {
                if line.is_empty() { continue; }

                if let Ok(json) = serde_json::from_str::<serde_json::Value>(line) {
                    let event_type = json.get("event_type").and_then(|v| v.as_str()).unwrap_or("");
                    let timestamp = json.get("timestamp").and_then(|t| t.as_i64());

                    match event_type {
                        "run_started" => {
                            status = "running".to_string();
                            if let Some(ts) = timestamp {
                                if let Some(dt) = chrono::DateTime::from_timestamp_millis(ts) {
                                    started_at = Some(dt.to_rfc3339());
                                }
                            }
                            if resolved_task_id.is_empty() {
                                resolved_task_id = json.get("task_id").and_then(|t| t.as_str()).unwrap_or("").to_string();
                            }
                            if resolved_agent_id.is_empty() {
                                resolved_agent_id = json.get("agent_id").and_then(|a| a.as_str()).unwrap_or("").to_string();
                            }
                        }
                        "run_completed" => {
                            status = "completed".to_string();
                            if let Some(ts) = timestamp {
                                if let Some(dt) = chrono::DateTime::from_timestamp_millis(ts) {
                                    completed_at = Some(dt.to_rfc3339());
                                }
                            }
                        }
                        "run_failed" => {
                            status = "failed".to_string();
                            if let Some(ts) = timestamp {
                                if let Some(dt) = chrono::DateTime::from_timestamp_millis(ts) {
                                    completed_at = Some(dt.to_rfc3339());
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    serde_json::json!({
        "id": run_id,
        "task_id": resolved_task_id,
        "agent_id": resolved_agent_id,
        "status": status,
        "started_at": started_at,
        "completed_at": completed_at
    })
}