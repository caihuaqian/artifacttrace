//! runs.get handler.

use crate::config::get_workspace_root;
use crate::ws::message::*;

use super::utils::{find_run_anywhere, parse_run_from_trace};

/// runs.get - 获取单个 Run 详情
pub fn handle_runs_get(msg: &ClientMessage) -> ServerMessage {
    let params: Result<RunsGetParams, _> = msg.parse_payload();

    match params {
        Ok(p) => {
            let workspace_root = get_workspace_root();

            if let Some((task_id, run_dir, agent_id)) = find_run_anywhere(&workspace_root, &p.run_id) {
                let trace_path = run_dir.join("trace.jsonl");
                let detail = parse_run_from_trace(&trace_path, &p.run_id, &task_id, &agent_id);
                ServerMessage::success(&msg.msg_type, msg.id.clone(), detail)
            } else {
                ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError, "Run not found")
            }
        }
        Err(_) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid parameters"),
    }
}