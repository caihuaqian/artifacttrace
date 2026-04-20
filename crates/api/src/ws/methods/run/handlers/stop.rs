//! runs.stop handler.

use crate::run_registry::get_run_registry;
use crate::ws::message::*;

/// runs.stop - 停止 Run
pub async fn handle_runs_stop(msg: &ClientMessage) -> ServerMessage {
    let params: Result<RunsStopParams, _> = msg.parse_payload();

    match params {
        Ok(p) => {
            let registry = get_run_registry();

            if registry.cancel_by_run_id(&p.run_id).await {
                ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                    "stopped": true,
                    "run_id": p.run_id
                }))
            } else {
                ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError, "Run not found or already completed")
            }
        }
        Err(_) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid parameters"),
    }
}