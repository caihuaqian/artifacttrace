//! WebSocket 模块
//!
//! 提供 WebSocket 接口，支持实时事件推送和用户交互

pub mod handler;
pub mod message;
pub mod methods;
pub mod terminal;

pub use handler::ws_index;
pub use terminal::terminal_ws_index;
pub use message::{ClientMessage, ServerMessage, ErrorCode, MSG_HELLO, MSG_PING, MSG_CONNECTED};