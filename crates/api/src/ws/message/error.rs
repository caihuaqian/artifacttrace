//! Error code definitions.

use serde::{Deserialize, Serialize};

/// Error code enum
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ErrorCode {
    // General errors
    #[serde(rename = "INVALID_MESSAGE")]
    InvalidMessage,
    #[serde(rename = "INVALID_PARAMS")]
    InvalidParams,
    #[serde(rename = "METHOD_NOT_FOUND")]
    MethodNotFound,
    #[serde(rename = "INTERNAL_ERROR")]
    InternalError,

    // Task related
    #[serde(rename = "TASK_NOT_FOUND")]
    TaskNotFound,
    #[serde(rename = "TASK_ALREADY_EXISTS")]
    TaskAlreadyExists,

    // Agent related
    #[serde(rename = "AGENT_NOT_FOUND")]
    AgentNotFound,
    #[serde(rename = "AGENT_ALREADY_EXISTS")]
    AgentAlreadyExists,

    // Run related
    #[serde(rename = "RUN_NOT_FOUND")]
    RunNotFound,
    #[serde(rename = "RUN_ALREADY_RUNNING")]
    RunAlreadyRunning,
    #[serde(rename = "RUN_NOT_RUNNING")]
    RunNotRunning,
    #[serde(rename = "QUEUE_ITEM_NOT_FOUND")]
    QueueItemNotFound,

    // Workspace related
    #[serde(rename = "WORKSPACE_NOT_INITIALIZED")]
    WorkspaceNotInitialized,
    #[serde(rename = "WORKSPACE_ERROR")]
    WorkspaceError,
}

impl ErrorCode {
    pub fn as_str(&self) -> &'static str {
        match self {
            ErrorCode::InvalidMessage => "INVALID_MESSAGE",
            ErrorCode::InvalidParams => "INVALID_PARAMS",
            ErrorCode::MethodNotFound => "METHOD_NOT_FOUND",
            ErrorCode::InternalError => "INTERNAL_ERROR",
            ErrorCode::TaskNotFound => "TASK_NOT_FOUND",
            ErrorCode::TaskAlreadyExists => "TASK_ALREADY_EXISTS",
            ErrorCode::AgentNotFound => "AGENT_NOT_FOUND",
            ErrorCode::AgentAlreadyExists => "AGENT_ALREADY_EXISTS",
            ErrorCode::RunNotFound => "RUN_NOT_FOUND",
            ErrorCode::RunAlreadyRunning => "RUN_ALREADY_RUNNING",
            ErrorCode::RunNotRunning => "RUN_NOT_RUNNING",
            ErrorCode::QueueItemNotFound => "QUEUE_ITEM_NOT_FOUND",
            ErrorCode::WorkspaceNotInitialized => "WORKSPACE_NOT_INITIALIZED",
            ErrorCode::WorkspaceError => "WORKSPACE_ERROR",
        }
    }
}

/// Error info
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErrorInfo {
    /// Error code
    pub code: String,
    /// Error message
    pub message: String,
}