//! runs.token_stats handler.

use artifacttrace_indexer::ArtifactStore;
use crate::ws::message::*;

/// runs.token_stats - 获取 token 统计
pub fn handle_runs_token_stats(msg: &ClientMessage) -> ServerMessage {
    #[derive(serde::Deserialize)]
    struct Params {
        task_id: String,
        agent_id: Option<String>,
    }

    let params: Result<Params, _> = msg.parse_payload();

    match params {
        Ok(p) => {
            let workspace_root = crate::config::get_workspace_root();
            let (input_tokens, output_tokens) = ArtifactStore::get_or_create(&workspace_root)
                .ok()
                .and_then(|store| {
                    let guard = store.lock().ok()?;
                    if let Some(agent_id) = &p.agent_id {
                        guard.get_agent_token_stats(&p.task_id, agent_id).ok()
                    } else {
                        guard.get_task_token_stats(&p.task_id).ok()
                    }
                })
                .unwrap_or((0, 0));

            ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                "task_id": p.task_id,
                "agent_id": p.agent_id,
                "input_tokens": input_tokens,
                "output_tokens": output_tokens
            }))
        }
        Err(_) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid parameters. Required: task_id"),
    }
}