//! WebSocket message definitions module.
//!
//! JSON-RPC style message protocol:
//! - Request: { type: "tasks.list", id: "uuid", payload: {...} }
//! - Response: { type: "tasks.list", id: "uuid", success: true, payload: {...} }
//! - Event: { type: "run.started", payload: {...} }  // No id, proactive push

mod constants;
mod error;
mod params;
mod response;

use serde::{Deserialize, Serialize};

pub use constants::*;
pub use error::{ErrorCode, ErrorInfo};
pub use params::*;
pub use response::ServerMessage;

// Re-export from core for convenience
pub use artifacttrace_core::{RunStartContext, TextSelection};

/// Client request message
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientMessage {
    /// Message type / method name
    #[serde(rename = "type")]
    pub msg_type: String,
    /// Request ID for matching response
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Parameters
    #[serde(default)]
    pub payload: serde_json::Value,
}

impl ClientMessage {
    /// Create new request
    pub fn new(msg_type: &str, id: Option<String>, payload: serde_json::Value) -> Self {
        Self {
            msg_type: msg_type.to_string(),
            id,
            payload,
        }
    }

    /// Parse payload as specific type
    pub fn parse_payload<T: serde::de::DeserializeOwned>(&self) -> Result<T, ErrorCode> {
        serde_json::from_value(self.payload.clone())
            .map_err(|_| ErrorCode::InvalidParams)
    }
}