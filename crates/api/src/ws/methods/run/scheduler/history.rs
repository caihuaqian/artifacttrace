//! History loading and request parsing utilities.

use std::path::PathBuf;

use artifacttrace_llm::ChatMessage;

use crate::ws::message::RunsStartParams;
use crate::history::{load_history_messages, load_agent_history_messages};

use super::super::utils;

/// Parse request parameters to get working directory.
pub fn parse_request_params(
    workspace_root: &PathBuf,
    _request: &RunsStartParams,
    mode: &str,
    task_id: &str,
    agent_id: &str,
) -> Result<PathBuf, String> {
    if mode == "agent" {
        let agent_dir = workspace_root.join("agents").join(agent_id);
        if !agent_dir.exists() {
            return Err(format!("Agent {} not found", agent_id));
        }
        Ok(agent_dir)
    } else {
        let task_dir = workspace_root.join("tasks").join(task_id);
        if !task_dir.exists() {
            return Err(format!("Task {} not found", task_id));
        }
        Ok(task_dir)
    }
}

/// Load history messages for a run.
pub fn load_history(
    workspace_root: &PathBuf,
    task_id: &str,
    agent_id: &str,
    request: &RunsStartParams,
    after_run_id: Option<&str>,  // 只加载在这个 run_id 之后的 run
) -> Vec<ChatMessage> {
    let history_mode = request.history_mode.as_deref().unwrap_or("one_on_one");
    let filter_by_agent = history_mode != "workgroup";

    if utils::is_agent_mode(task_id) {
        let agent_run_dir = utils::get_agent_at_run_dir(workspace_root, agent_id);
        load_agent_history_messages(&agent_run_dir, agent_id, 10)
    } else {
        let at_run_dir = utils::get_task_at_run_dir(workspace_root, task_id);
        load_history_messages(&at_run_dir, task_id, agent_id, 10, filter_by_agent, after_run_id)
    }
}

/// 创建 return run - 将 delegate run 的结果带回父 agent
pub async fn create_return_run(
    task_id: &str,
    parent_agent_id: &str,
    child_agent_id: &str,  // 子智能体 ID
    child_run_id: &str,
    queue_id: &str,  // call_agent 返回给 LLM 的 ID，用于关联
    request: &RunsStartParams,
    output: &str,
    status: artifacttrace_core::RunStatus,
) -> Result<(), String> {
    // 检查深度限制
    let settings = artifacttrace_core::settings()
        .ok_or("Settings not available")?;
    let max_depth = settings.max_agent_depth;
    let child_depth = request.depth;

    if child_depth + 1 > max_depth {
        tracing::warn!(
            "Skipping return run: depth {} would exceed max {}",
            child_depth + 1, max_depth
        );
        return Ok(());
    }

    // 构建 return run 请求，使用 XML 格式让 LLM 清晰理解来源
    let return_request = RunsStartParams {
        task_id: Some(task_id.to_string()),
        agent_id: Some(parent_agent_id.to_string()),
        mode: Some("task".to_string()),
        inputs: Some(serde_json::json!({
            "child_run_id": child_run_id,
            "child_agent_id": child_agent_id,
            "queue_id": queue_id,
            "child_status": format!("{:?}", status),
            "content": format!(
                "<delegate_result queue_id=\"{}\" agent_id=\"{}\" run_id=\"{}\" status=\"{:?}\">\n{}\n</delegate_result>",
                queue_id, child_agent_id, child_run_id, status, output
            ),
        })),
        depth: child_depth + 1,
        parent_run_id: None,  // return run 不需要 parent_run_id
        // 设置 parent_agent_id 为子智能体 ID，这样在 return_run 执行时，caller_agent_id 就是子智能体
        parent_agent_id: Some(child_agent_id.to_string()),
        root_run_id: request.root_run_id.clone(),
        run_mode: Some("return".to_string()),
        ..Default::default()
    };

    // 入队 return run
    let registry = crate::run_registry::get_run_registry();
    registry.enqueue_only(task_id, parent_agent_id, return_request).await;

    tracing::info!(
        "Created return run for agent {} with depth {} (from child agent {}, queue_id={}, child_run_id={})",
        parent_agent_id, child_depth + 1, child_agent_id, queue_id, child_run_id
    );

    Ok(())
}