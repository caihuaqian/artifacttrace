//! ToolCall info - lightweight structure for API and events.
//!
//! Unified for both sync ToolCall and background BackgroundTool.

use serde::{Deserialize, Serialize};
use super::ToolCallStatus;

/// Execution mode - distinguishes sync vs background.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExecutionMode {
    /// Synchronous execution - wait for result, tied to Run lifecycle.
    Sync,
    /// Background execution - async streaming, independent lifecycle.
    Background,
}

/// Tool call info - lightweight structure for API response and event pushing.
/// Used by both sync ToolCall and background BackgroundTool.
#[derive(Debug, Clone, Serialize)]
pub struct ToolCallInfo {
    /// Tool call ID from LLM request.
    pub tool_call_id: String,
    /// Background tool ID (only for background mode, same as tool_call_id for sync).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_tool_id: Option<String>,
    /// Tool name (shell, read_file, write_file, etc).
    pub tool_name: String,
    /// Run ID that started this tool.
    pub run_id: String,
    /// Task ID.
    pub task_id: String,
    /// Agent ID.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    /// Current status.
    pub status: ToolCallStatus,
    /// Execution mode (sync or background).
    pub execution_mode: ExecutionMode,
    /// Start timestamp in UTC milliseconds.
    pub start_time_ms: u64,
    /// Process PID (only for shell background).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    /// Error message (if failed).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Command that was executed (only for shell).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
}

impl ToolCallInfo {
    /// Create for sync execution.
    pub fn sync(
        tool_call_id: String,
        tool_name: String,
        run_id: String,
        task_id: String,
        agent_id: Option<String>,
        start_time_ms: u64,
    ) -> Self {
        Self {
            tool_call_id,
            background_tool_id: None,
            tool_name,
            run_id,
            task_id,
            agent_id,
            status: ToolCallStatus::Running,
            execution_mode: ExecutionMode::Sync,
            start_time_ms,
            pid: None,
            error: None,
            command: None,
        }
    }

    /// Create for background execution.
    pub fn background(
        tool_call_id: String,
        background_tool_id: String,
        tool_name: String,
        run_id: String,
        task_id: String,
        agent_id: Option<String>,
        start_time_ms: u64,
        pid: Option<u32>,
        command: Option<String>,
    ) -> Self {
        Self {
            tool_call_id,
            background_tool_id: Some(background_tool_id),
            tool_name,
            run_id,
            task_id,
            agent_id,
            status: ToolCallStatus::Running,
            execution_mode: ExecutionMode::Background,
            start_time_ms,
            pid,
            error: None,
            command,
        }
    }

    /// Mark as completed.
    pub fn completed(&mut self) {
        self.status = ToolCallStatus::Completed;
    }

    /// Mark as failed.
    pub fn failed(&mut self, error: String) {
        self.status = ToolCallStatus::Failed;
        self.error = Some(error);
    }

    /// Mark as cancelled (only for background).
    pub fn cancelled(&mut self) {
        self.status = ToolCallStatus::Cancelled;
    }

    /// Check if running.
    pub fn is_running(&self) -> bool {
        self.status == ToolCallStatus::Running
    }

    /// Check if background mode.
    pub fn is_background(&self) -> bool {
        self.execution_mode == ExecutionMode::Background
    }
}