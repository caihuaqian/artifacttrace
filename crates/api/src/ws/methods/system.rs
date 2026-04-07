//! 系统方法实现

use crate::ws::message::*;

/// 处理系统消息 (hello, ping 等)
pub async fn handle_system(msg: &ClientMessage) -> ServerMessage {
    match msg.msg_type.as_str() {
        MSG_HELLO => handle_hello(msg),
        MSG_PING => handle_ping(msg),
        _ => ServerMessage::error_str(&msg.msg_type, msg.id.clone(), ErrorCode::MethodNotFound.as_str(), "Unknown system method"),
    }
}

/// hello - 测试接口
fn handle_hello(msg: &ClientMessage) -> ServerMessage {
    let name = msg.payload.get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("World");

    ServerMessage::success(MSG_HELLO, msg.id.clone(), serde_json::json!({
        "message": format!("Hello, {}!", name),
        "greeting": "Welcome to ArtifactTrace WebSocket API!"
    }))
}

/// ping - 心跳
fn handle_ping(msg: &ClientMessage) -> ServerMessage {
    ServerMessage::success(MSG_PING, msg.id.clone(), serde_json::json!({
        "pong": true
    }))
}