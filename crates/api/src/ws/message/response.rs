//! Server response message.

use serde::{Deserialize, Serialize};

use super::constants::MSG_CONNECTED;
use super::error::{ErrorCode, ErrorInfo};

/// Server response message
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerMessage {
    /// Message type / method name
    #[serde(rename = "type")]
    pub msg_type: String,
    /// Request ID (if response)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Success flag (for response)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub success: Option<bool>,
    /// Result data
    #[serde(skip_serializing_if = "Option::is_none")]
    pub payload: Option<serde_json::Value>,
    /// Error info
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<ErrorInfo>,
    /// Timestamp (milliseconds)
    pub timestamp: i64,
}

impl ServerMessage {
    /// Create success response
    pub fn success(msg_type: &str, id: Option<String>, payload: serde_json::Value) -> Self {
        Self {
            msg_type: msg_type.to_string(),
            id,
            success: Some(true),
            payload: Some(payload),
            error: None,
            timestamp: chrono::Utc::now().timestamp_millis(),
        }
    }

    /// Create success response (no payload)
    pub fn success_empty(msg_type: &str, id: Option<String>) -> Self {
        Self {
            msg_type: msg_type.to_string(),
            id,
            success: Some(true),
            payload: None,
            error: None,
            timestamp: chrono::Utc::now().timestamp_millis(),
        }
    }

    /// Create error response
    pub fn error(msg_type: &str, id: Option<String>, code: ErrorCode, message: &str) -> Self {
        Self {
            msg_type: msg_type.to_string(),
            id,
            success: Some(false),
            payload: None,
            error: Some(ErrorInfo {
                code: code.as_str().to_string(),
                message: message.to_string(),
            }),
            timestamp: chrono::Utc::now().timestamp_millis(),
        }
    }

    /// Create error response (using string error code)
    pub fn error_str(msg_type: &str, id: Option<String>, code: &str, message: &str) -> Self {
        Self {
            msg_type: msg_type.to_string(),
            id,
            success: Some(false),
            payload: None,
            error: Some(ErrorInfo {
                code: code.to_string(),
                message: message.to_string(),
            }),
            timestamp: chrono::Utc::now().timestamp_millis(),
        }
    }

    /// Create event push (no request ID)
    pub fn event(msg_type: &str, payload: serde_json::Value) -> Self {
        Self {
            msg_type: msg_type.to_string(),
            id: None,
            success: None,
            payload: Some(payload),
            error: None,
            timestamp: chrono::Utc::now().timestamp_millis(),
        }
    }

    /// Create connected confirmation message
    pub fn connected(session_id: &str) -> Self {
        Self {
            msg_type: MSG_CONNECTED.to_string(),
            id: None,
            success: None,
            payload: Some(serde_json::json!({
                "sessionId": session_id,
                "serverVersion": env!("CARGO_PKG_VERSION")
            })),
            error: None,
            timestamp: chrono::Utc::now().timestamp_millis(),
        }
    }

    /// Convert to JSON string
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(self)
    }
}