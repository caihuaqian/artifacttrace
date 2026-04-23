//! tools.cancel handler (legacy tool_call_id support).

use crate::run_registry::get_run_registry;
use crate::ws::message::*;

/// tools.cancel using tool_call_id (legacy, for compatibility).
/// Called by tools.rs when background_tool_id is not provided.
pub async fn handle_tools_cancel_by_tool_call_id(msg: &ClientMessage, tool_call_id: &str) -> ServerMessage {
    let registry = get_run_registry();

    match registry.cancel_by_tool_call_id(tool_call_id).await {
        Some(run_id) => {
            ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                "cancelled": true,
                "tool_call_id": tool_call_id,
                "run_id": run_id
            }))
        }
        None => {
            ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError, "Tool not found or not running")
        }
    }
}