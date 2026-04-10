//! Agentic loop types

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};

/// Event callback type for streaming events
pub type EventCallback = Box<dyn Fn(&str, &str) + Send + Sync>;

/// Tool step recorded during execution.
#[derive(Debug, Clone)]
pub struct ToolStep {
    /// Tool call ID.
    pub tool_call_id: String,
    /// Tool name.
    pub tool_name: String,
    /// Arguments.
    pub arguments: serde_json::Value,
    /// Result.
    pub result: String,
}

impl ToolStep {
    /// Create a new tool step.
    pub fn new(id: String, name: String, arguments: serde_json::Value, result: String) -> Self {
        Self { tool_call_id: id, tool_name: name, arguments, result }
    }
}

/// Result of executing tool calls with DPML info.
#[derive(Debug, Clone)]
pub struct ToolCallResult {
    /// Tool call ID.
    pub id: String,
    /// Tool name.
    pub name: String,
    /// Arguments.
    pub arguments: serde_json::Value,
    /// Execution result.
    pub result: Result<crate::runner::tool::ToolOutput, crate::runner::tool::ToolError>,
    /// Input files (for read_file).
    pub input_files: Vec<String>,
    /// Output files (for write_file).
    pub output_files: Vec<String>,
    /// Modified files (for apply_patch).
    pub modified_files: Vec<String>,
    /// Execution duration in ms.
    pub duration_ms: u64,
}

/// Outcome of the agentic loop.
#[derive(Debug, Clone)]
pub enum LoopOutcome {
    /// Completed with a text response.
    Response(String),
    /// Loop was stopped.
    Stopped,
    /// Max iterations exceeded.
    MaxIterations,
    /// Loop failed with an error.
    Failure(String),
}

/// Summary of loop execution including tool call history.
#[derive(Debug, Clone)]
pub struct LoopExecutionSummary {
    /// The outcome of the loop.
    pub outcome: LoopOutcome,
    /// Tool call steps executed during this run.
    pub tool_steps: Vec<ToolStep>,
    /// Number of iterations executed.
    pub iterations: usize,
    /// Total input tokens used.
    pub total_input_tokens: u64,
    /// Total output tokens used.
    pub total_output_tokens: u64,
}

impl LoopExecutionSummary {
    /// Create a new summary with the given outcome.
    pub fn new(outcome: LoopOutcome, tool_steps: Vec<ToolStep>, iterations: usize) -> Self {
        Self { outcome, tool_steps, iterations, total_input_tokens: 0, total_output_tokens: 0 }
    }

    /// Create a summary with token usage.
    pub fn with_tokens(mut self, input: u64, output: u64) -> Self {
        self.total_input_tokens = input;
        self.total_output_tokens = output;
        self
    }

    /// Add tokens to the summary.
    pub fn add_tokens(&mut self, input: u64, output: u64) {
        self.total_input_tokens += input;
        self.total_output_tokens += output;
    }

    /// Create a summary for a text response.
    pub fn response(text: String, tool_steps: Vec<ToolStep>, iterations: usize) -> Self {
        Self::new(LoopOutcome::Response(text), tool_steps, iterations)
    }

    /// Create a summary for max iterations.
    pub fn max_iterations(tool_steps: Vec<ToolStep>, iterations: usize) -> Self {
        Self::new(LoopOutcome::MaxIterations, tool_steps, iterations)
    }

    /// Create a summary for a failure.
    pub fn failure(msg: String, tool_steps: Vec<ToolStep>, iterations: usize) -> Self {
        Self::new(LoopOutcome::Failure(msg), tool_steps, iterations)
    }

    /// Create a summary for stopped.
    pub fn stopped(tool_steps: Vec<ToolStep>, iterations: usize) -> Self {
        Self::new(LoopOutcome::Stopped, tool_steps, iterations)
    }
}

/// Configuration for the agentic loop.
#[derive(Debug, Clone)]
pub struct LoopConfig {
    /// Maximum number of iterations.
    pub max_iterations: usize,
    /// Tool execution timeout.
    pub tool_timeout: Duration,
    /// Maximum content truncation length in characters for tool outputs and model responses.
    pub max_content_trunc: usize,
    /// Tool result size threshold for logging a warning (~10K tokens).
    pub tool_result_warn_threshold: usize,
    /// Tool result size threshold for persisting to disk (~25K tokens).
    /// Results exceeding this are saved to disk and replaced with a file reference
    /// plus a short preview in the LLM messages context.
    pub tool_result_persist_threshold: usize,
}

impl Default for LoopConfig {
    fn default() -> Self {
        Self {
            max_iterations: 50,
            tool_timeout: Duration::from_secs(60),
            max_content_trunc: 100_000,
            tool_result_warn_threshold: 40_000,     // ~10K tokens
            tool_result_persist_threshold: 100_000,  // ~25K tokens
        }
    }
}

/// Agentic loop runner.
pub struct AgenticLoop {
    pub(super) llm: Arc<dyn artifacttrace_llm::LlmProvider>,
    pub(super) tools: Arc<crate::runner::registry::ToolRegistry>,
    pub(super) config: LoopConfig,
    /// Event callback for streaming (event_type, event_data as JSON)
    pub(super) event_callback: Option<Arc<EventCallback>>,
    /// Cancellation flag
    pub(super) cancelled: Option<Arc<AtomicBool>>,
    /// Summary LLM for file history generation
    pub(super) summary_llm: Option<Arc<dyn artifacttrace_llm::LlmProvider>>,
}

impl AgenticLoop {
    /// Create a new agentic loop runner.
    pub fn new(llm: Arc<dyn artifacttrace_llm::LlmProvider>, tools: Arc<crate::runner::registry::ToolRegistry>) -> Self {
        Self {
            llm,
            tools,
            config: LoopConfig::default(),
            event_callback: None,
            cancelled: None,
            summary_llm: None,
        }
    }

    /// Set the configuration.
    pub fn with_config(mut self, config: LoopConfig) -> Self {
        self.config = config;
        self
    }

    /// Set event callback for streaming events.
    pub fn with_event_callback(mut self, callback: EventCallback) -> Self {
        self.event_callback = Some(Arc::new(callback));
        self
    }

    /// Set cancellation flag.
    pub fn with_cancelled(mut self, cancelled: Option<Arc<AtomicBool>>) -> Self {
        self.cancelled = cancelled;
        self
    }

    /// Set summary LLM for file history generation.
    pub fn with_summary_llm(mut self, llm: Option<Arc<dyn artifacttrace_llm::LlmProvider>>) -> Self {
        self.summary_llm = llm;
        self
    }

    /// Check if the run has been cancelled.
    pub(super) fn is_cancelled(&self) -> bool {
        self.cancelled.as_ref().map_or(false, |c| c.load(Ordering::SeqCst))
    }

    /// Wait for cancellation flag to be set.
    pub(super) async fn wait_for_cancel(&self) {
        if let Some(flag) = &self.cancelled {
            while !flag.load(Ordering::SeqCst) {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        } else {
            std::future::pending::<()>().await;
        }
    }

    /// Emit an event through the callback if set.
    pub(super) fn emit_event(&self, event_type: &str, data: &str) {
        if let Some(callback) = &self.event_callback {
            callback(event_type, data);
        }
    }

    /// Extract file references from tool arguments based on tool type.
    pub(super) fn extract_file_refs(&self, tool_name: &str, arguments: &serde_json::Value) -> (Vec<String>, Vec<String>, Vec<String>) {
        let path = arguments.get("path").and_then(|v| v.as_str()).map(|s| s.to_string());

        let source = arguments.get("source").and_then(|v| v.as_str()).map(|s| s.to_string());
        let destination = arguments.get("destination").and_then(|v| v.as_str()).map(|s| s.to_string());

        match tool_name {
            "read_file" => (path.into_iter().collect(), vec![], vec![]),
            "write_file" => (vec![], path.into_iter().collect(), vec![]),
            "apply_patch" => (vec![], vec![], path.into_iter().collect()),
            "delete_file" => (vec![], path.into_iter().collect(), vec![]),
            "move_file" => (source.into_iter().collect(), destination.into_iter().collect(), vec![]),
            "copy_file" => (vec![], destination.into_iter().collect(), vec![]),
            _ => (vec![], vec![], vec![])
        }
    }
}