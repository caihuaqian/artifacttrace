//! Run Executor - Executes a complete Run.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use artifacttrace_core::{RunStartContext, RunStatus, ToolPermissions};

use super::{
    AgenticLoop, EventCallback, LlmProvider, LoopConfig, LoopExecutionSummary, LoopOutcome,
    RunnerContext, ToolRegistry, ToolStep,
};
use crate::error::ExecutorError;

/// Run execution result.
#[derive(Debug, Clone)]
pub struct RunResult {
    /// Final output text.
    pub output: String,
    /// Run status after execution.
    pub status: RunStatus,
    /// Error message if failed.
    pub error: Option<String>,
    /// Tool steps executed during this run.
    pub tool_steps: Vec<ToolStep>,
    /// Total input tokens used.
    pub total_input_tokens: u64,
    /// Total output tokens used.
    pub total_output_tokens: u64,
}

/// Run executor configuration.
#[derive(Debug, Clone)]
pub struct RunExecutorConfig {
    /// Maximum iterations for the agentic loop.
    pub max_iterations: usize,
    /// Tool execution timeout.
    pub tool_timeout: Duration,
    /// Enable trace recording.
    pub enable_trace: bool,
    /// Maximum content truncation length in characters.
    pub max_content_trunc: usize,
    /// Tool result size threshold for logging a warning (~10K tokens).
    pub tool_result_warn_threshold: usize,
    /// Tool result size threshold for persisting to disk (~25K tokens).
    pub tool_result_persist_threshold: usize,
    /// Run timeout (total execution time limit).
    pub run_timeout: Duration,
}

impl Default for RunExecutorConfig {
    fn default() -> Self {
        Self {
            max_iterations: 50,
            tool_timeout: Duration::from_secs(60),
            enable_trace: true,
            max_content_trunc: 100_000,
            tool_result_warn_threshold: 40_000,
            tool_result_persist_threshold: 100_000,
            run_timeout: Duration::from_secs(600),
        }
    }
}

/// Run executor that coordinates the execution of a Run.
pub struct RunExecutor {
    llm: Arc<dyn LlmProvider>,
    tools: Arc<ToolRegistry>,
    config: RunExecutorConfig,
    /// Event callback for main events (tool_call_started/completed, etc.)
    /// Goes through mpsc channel → forwarder → registry.publish()
    event_callback: Option<Arc<EventCallback>>,
    /// Streaming callback for tool output (shell stdout/stderr)
    /// Goes directly to registry.publish_to_task() (independent path)
    streaming_callback: Option<Arc<crate::tool_context::ToolContextEventCallback>>,
    file_memory: Option<Arc<artifacttrace_file_memory::FileMemoryService>>,
}

impl RunExecutor {
    /// Create a new RunExecutor.
    pub fn new(llm: Arc<dyn LlmProvider>, tools: Arc<ToolRegistry>) -> Self {
        Self {
            llm,
            tools,
            config: RunExecutorConfig::default(),
            event_callback: None,
            streaming_callback: None,
            file_memory: None,
        }
    }

    /// Set the file-memory service shared by this executor's tools and loops.
    pub fn with_file_memory(
        mut self,
        file_memory: Option<Arc<artifacttrace_file_memory::FileMemoryService>>,
    ) -> Self {
        self.file_memory = file_memory;
        self
    }

    /// Set configuration.
    pub fn with_config(mut self, config: RunExecutorConfig) -> Self {
        self.config = config;
        self
    }

    /// Set event callback for main events.
    pub fn with_event_callback(mut self, callback: EventCallback) -> Self {
        self.event_callback = Some(Arc::new(callback));
        self
    }

    /// Set streaming callback for tool output (independent path).
    pub fn with_streaming_callback(
        mut self,
        callback: crate::tool_context::ToolContextEventCallback,
    ) -> Self {
        self.streaming_callback = Some(Arc::new(callback));
        self
    }

    /// Emit an event through the callback if set.
    fn emit_event(&self, event_type: &str, data: &str) {
        if let Some(callback) = &self.event_callback {
            callback(event_type, data);
        }
    }

    /// Execute a Run.
    ///
    /// # Arguments
    /// * `run_id` - The Run ID
    /// * `task_id` - The Task ID (for events)
    /// * `agent_id` - The Agent ID
    /// * `system_prompt` - System prompt for the LLM
    /// * `user_message` - The user's request/message
    /// * `task_dir` - Task directory path (for file operations)
    /// * `tool_permissions` - Tool permissions from agent configuration
    /// * `history_messages` - Previous conversation history (from earlier runs)
    /// * `cancelled` - Cancellation flag (checked during execution)
    /// * `depth` - Current delegation depth (0 = user, 1 = coordinator, etc.)
    /// * `root_run_id` - Root run ID of the delegation chain
    /// * `parent_run_id` - Parent run ID (who delegated this run)
    /// * `max_agent_depth` - Maximum allowed delegation depth
    /// * `max_callagent_per_run` - Maximum callagent calls per run
    /// * `run_mode` - Run mode: None / "delegate" / "return"
    /// * `caller_agent_id` - Caller agent ID (for message formatting)
    /// * `history_mode` - History loading mode: "one_on_one" / "workgroup"
    /// * `ui_context` - UI context (focused file, selection)
    /// * `mode` - Run mode: "task" / "agent"
    /// * `injection_plan` - Injection plan for context files
    ///
    /// # Returns
    /// The execution result with output, status, and tool steps.
    pub async fn execute(
        &self,
        run_id: &str,
        task_id: &str,
        agent_id: &str,
        system_prompt: &str,
        user_message: &str,
        task_dir: Option<PathBuf>,
        workspace_root: PathBuf,
        tool_permissions: ToolPermissions,
        history_messages: Vec<artifacttrace_llm::ChatMessage>,
        cancelled: Option<Arc<AtomicBool>>,
        // Multi-agent scheduling parameters
        depth: u32,
        root_run_id: Option<String>,
        parent_run_id: Option<String>,
        max_agent_depth: u32,
        max_callagent_per_run: u32,
        // Call source parameters
        run_mode: Option<String>,
        caller_agent_id: Option<String>,
        // Inheritance parameters (for call_agent)
        history_mode: Option<String>,
        ui_context: Option<RunStartContext>,
        mode: Option<String>,
        injection_plan: Option<Arc<artifacttrace_core::InjectionPlan>>,
    ) -> Result<RunResult, ExecutorError> {
        // Emit run_started event
        self.emit_event(
            "run_started",
            &serde_json::json!({
                "run_id": run_id,
                "agent_id": agent_id,
                "task_id": task_id,
                "depth": depth,
                "root_run_id": root_run_id,
                "parent_run_id": parent_run_id,
            })
            .to_string(),
        );

        // Build runner context with tool permissions and multi-agent fields
        let ctx = RunnerContext::new(run_id, agent_id, workspace_root.clone())
            .with_task_dir(task_dir.clone().unwrap_or_default())
            .with_task_id(task_id)
            .with_tool_permissions(tool_permissions)
            .with_depth(depth)
            .with_root_run_id(root_run_id.unwrap_or_else(|| run_id.to_string()))
            .with_parent_run_id(parent_run_id.unwrap_or_default())
            .with_max_agent_depth(max_agent_depth)
            .with_max_callagent_per_run(max_callagent_per_run)
            .with_run_mode(run_mode)
            .with_caller_agent_id(caller_agent_id)
            .with_history_mode(history_mode)
            .with_ui_context(ui_context)
            .with_mode(mode)
            .with_injection_plan(injection_plan)
            .with_user_message(Some(user_message.to_string()));

        // Create agentic loop
        let loop_config = LoopConfig {
            max_iterations: self.config.max_iterations,
            tool_timeout: self.config.tool_timeout,
            max_content_trunc: self.config.max_content_trunc,
            tool_result_warn_threshold: self.config.tool_result_warn_threshold,
            tool_result_persist_threshold: self.config.tool_result_persist_threshold,
        };

        let agentic_loop = AgenticLoop::new(Arc::clone(&self.llm), Arc::clone(&self.tools))
            .with_file_memory(self.file_memory.clone())
            .with_config(loop_config)
            .with_cancelled(cancelled);

        // Set streaming callback for tool output if available
        let agentic_loop = if let Some(callback) = self.streaming_callback.clone() {
            agentic_loop.with_streaming_callback(callback)
        } else {
            agentic_loop
        };

        // Create activity tracker for activity-based timeout
        let last_activity = Arc::new(AtomicI64::new(chrono::Utc::now().timestamp_millis()));
        let timeout = self.config.run_timeout;
        let run_id_for_timeout = run_id.to_string();

        // Set event callback if available - clone the Arc to satisfy 'static
        // Also update activity tracker on each event (model_call_chunk, tool_call_chunk etc.)
        let last_activity_for_callback = Arc::clone(&last_activity);
        let agentic_loop = if let Some(callback) = self.event_callback.clone() {
            agentic_loop.with_event_callback(Box::new(move |event_type, data| {
                // Update last activity time on any event
                last_activity_for_callback
                    .store(chrono::Utc::now().timestamp_millis(), Ordering::Relaxed);
                callback(event_type, data);
            }))
        } else {
            // Still update activity tracker even without external callback
            let last_activity_for_callback = Arc::clone(&last_activity);
            agentic_loop.with_event_callback(Box::new(move |_event_type, _data| {
                last_activity_for_callback
                    .store(chrono::Utc::now().timestamp_millis(), Ordering::Relaxed);
            }))
        };

        // Execute the loop with activity-based timeout using a timeout checker task
        let (timeout_tx, timeout_rx) = tokio::sync::oneshot::channel();
        let last_activity_for_checker = Arc::clone(&last_activity);

        // Spawn timeout checker that monitors activity
        let timeout_checker = tokio::spawn(async move {
            let check_interval = Duration::from_secs(10); // Check every 10 seconds
            loop {
                tokio::time::sleep(check_interval).await;

                let now = chrono::Utc::now().timestamp_millis();
                let last = last_activity_for_checker.load(Ordering::Relaxed);
                let elapsed = Duration::from_millis((now - last) as u64);

                if elapsed > timeout {
                    tracing::warn!(
                        "Run {} timed out: no activity for {:?}",
                        run_id_for_timeout,
                        elapsed
                    );
                    let _ = timeout_tx.send(());
                    break;
                }
            }
        });

        // Run the agentic loop, timeout_rx will signal if no activity
        let run_future =
            agentic_loop.run_with_history(system_prompt, user_message, history_messages, &ctx);

        let summary = tokio::select! {
            result = run_future => {
                // Run completed normally, abort timeout checker
                timeout_checker.abort();
                result
            },
            _ = timeout_rx => {
                // Activity timeout exceeded
                Err(ExecutorError::Timeout(timeout))
            }
        };

        self.clear_file_memory_run(run_id).await;

        // Process result
        let result = match summary {
            Ok(exec_summary) => self.process_execution_result(Ok(exec_summary)),
            Err(ExecutorError::Timeout(d)) => RunResult {
                output: String::new(),
                status: RunStatus::Failed,
                error: Some(format!("Run timed out: no activity for {:?}", d)),
                tool_steps: vec![],
                total_input_tokens: 0,
                total_output_tokens: 0,
            },
            Err(e) => self.process_execution_result(Err(e)),
        };

        // Note: run_completed/run_failed events are emitted by the API layer (run.rs)
        // This ensures consistent event ordering through the channel

        Ok(result)
    }

    /// Execute a Run with pre-built messages (5-layer architecture).
    ///
    /// This method accepts messages that have already been constructed with proper
    /// layer separation (Layer 1-5) using `PromptBuilder.build_all_layers()`.
    ///
    /// # Arguments
    /// * `run_id` - The Run ID
    /// * `task_id` - The Task ID (for events)
    /// * `agent_id` - The Agent ID
    /// * `messages` - Pre-built messages array (Layer 1-5 from PromptBuilder)
    /// * `task_dir` - Task directory path (for file operations)
    /// * `workspace_root` - Workspace root directory (for external_agents registry etc.)
    /// * `tool_permissions` - Tool permissions from agent configuration
    /// * `cancelled` - Cancellation flag (checked during execution)
    /// * `depth` - Current delegation depth (0 = user, 1 = coordinator, etc.)
    /// * `root_run_id` - Root run ID of the delegation chain
    /// * `parent_run_id` - Parent run ID (who delegated this run)
    /// * `max_agent_depth` - Maximum allowed delegation depth
    /// * `max_callagent_per_run` - Maximum callagent calls per run
    /// * `run_mode` - Run mode: None / "delegate" / "return"
    /// * `caller_agent_id` - Caller agent ID (for message formatting)
    /// * `history_mode` - History loading mode: "one_on_one" / "workgroup"
    /// * `ui_context` - UI context (focused file, selection)
    /// * `mode` - Run mode: "task" / "agent"
    ///
    /// # Returns
    /// The execution result with output, status, and tool steps.
    pub async fn execute_with_messages(
        &self,
        run_id: &str,
        task_id: &str,
        agent_id: &str,
        messages: Vec<artifacttrace_llm::ChatMessage>,
        task_dir: Option<PathBuf>,
        workspace_root: PathBuf,
        tool_permissions: ToolPermissions,
        cancelled: Option<Arc<AtomicBool>>,
        // Multi-agent scheduling parameters
        depth: u32,
        root_run_id: Option<String>,
        parent_run_id: Option<String>,
        max_agent_depth: u32,
        max_callagent_per_run: u32,
        // Call source parameters
        run_mode: Option<String>,
        caller_agent_id: Option<String>,
        // Inheritance parameters (for call_agent)
        history_mode: Option<String>,
        ui_context: Option<RunStartContext>,
        mode: Option<String>,
        // User message (for version tracking commit_message)
        user_message: Option<String>,
        // Injection plan
        injection_plan: Option<Arc<artifacttrace_core::InjectionPlan>>,
    ) -> Result<RunResult, ExecutorError> {
        // Emit run_started event
        self.emit_event(
            "run_started",
            &serde_json::json!({
                "run_id": run_id,
                "agent_id": agent_id,
                "task_id": task_id,
                "depth": depth,
                "root_run_id": root_run_id,
                "parent_run_id": parent_run_id,
            })
            .to_string(),
        );

        // Build runner context with tool permissions and multi-agent fields
        let ctx = RunnerContext::new(run_id, agent_id, workspace_root.clone())
            .with_task_dir(task_dir.clone().unwrap_or_default())
            .with_task_id(task_id)
            .with_tool_permissions(tool_permissions)
            .with_depth(depth)
            .with_root_run_id(root_run_id.unwrap_or_else(|| run_id.to_string()))
            .with_parent_run_id(parent_run_id.unwrap_or_default())
            .with_max_agent_depth(max_agent_depth)
            .with_max_callagent_per_run(max_callagent_per_run)
            .with_run_mode(run_mode)
            .with_caller_agent_id(caller_agent_id)
            .with_history_mode(history_mode)
            .with_ui_context(ui_context)
            .with_mode(mode)
            .with_user_message(user_message)
            .with_injection_plan(injection_plan);

        // Create agentic loop
        let loop_config = LoopConfig {
            max_iterations: self.config.max_iterations,
            tool_timeout: self.config.tool_timeout,
            max_content_trunc: self.config.max_content_trunc,
            tool_result_warn_threshold: self.config.tool_result_warn_threshold,
            tool_result_persist_threshold: self.config.tool_result_persist_threshold,
        };

        let agentic_loop = AgenticLoop::new(Arc::clone(&self.llm), Arc::clone(&self.tools))
            .with_file_memory(self.file_memory.clone())
            .with_config(loop_config)
            .with_cancelled(cancelled);

        // Set streaming callback for tool output if available
        let agentic_loop = if let Some(callback) = self.streaming_callback.clone() {
            agentic_loop.with_streaming_callback(callback)
        } else {
            agentic_loop
        };

        // Create activity tracker for activity-based timeout
        let last_activity = Arc::new(AtomicI64::new(chrono::Utc::now().timestamp_millis()));
        let timeout = self.config.run_timeout;
        let run_id_for_timeout = run_id.to_string();

        // Set event callback if available - also update activity tracker
        let last_activity_for_callback = Arc::clone(&last_activity);
        let agentic_loop = if let Some(callback) = self.event_callback.clone() {
            agentic_loop.with_event_callback(Box::new(move |event_type, data| {
                last_activity_for_callback
                    .store(chrono::Utc::now().timestamp_millis(), Ordering::Relaxed);
                callback(event_type, data);
            }))
        } else {
            let last_activity_for_callback = Arc::clone(&last_activity);
            agentic_loop.with_event_callback(Box::new(move |_event_type, _data| {
                last_activity_for_callback
                    .store(chrono::Utc::now().timestamp_millis(), Ordering::Relaxed);
            }))
        };

        // Execute with activity-based timeout
        let (timeout_tx, timeout_rx) = tokio::sync::oneshot::channel();
        let last_activity_for_checker = Arc::clone(&last_activity);

        let timeout_checker = tokio::spawn(async move {
            let check_interval = Duration::from_secs(10);
            loop {
                tokio::time::sleep(check_interval).await;

                let now = chrono::Utc::now().timestamp_millis();
                let last = last_activity_for_checker.load(Ordering::Relaxed);
                let elapsed = Duration::from_millis((now - last) as u64);

                if elapsed > timeout {
                    tracing::warn!(
                        "Run {} timed out: no activity for {:?}",
                        run_id_for_timeout,
                        elapsed
                    );
                    let _ = timeout_tx.send(());
                    break;
                }
            }
        });

        let run_future = agentic_loop.run_with_messages(messages, &ctx);

        let summary = tokio::select! {
            result = run_future => {
                timeout_checker.abort();
                result
            },
            _ = timeout_rx => {
                Err(ExecutorError::Timeout(timeout))
            }
        };

        self.clear_file_memory_run(run_id).await;

        // Process result
        tracing::info!("[EXECUTOR] Processing result for run {}", run_id);
        let result = match summary {
            Ok(exec_summary) => self.process_execution_result(Ok(exec_summary)),
            Err(ExecutorError::Timeout(d)) => RunResult {
                output: String::new(),
                status: RunStatus::Failed,
                error: Some(format!("Run timed out: no activity for {:?}", d)),
                tool_steps: vec![],
                total_input_tokens: 0,
                total_output_tokens: 0,
            },
            Err(e) => self.process_execution_result(Err(e)),
        };

        tracing::info!(
            "[EXECUTOR] Returning result for run {} with status {:?}",
            run_id,
            result.status
        );
        Ok(result)
    }

    async fn clear_file_memory_run(&self, run_id: &str) {
        let Some(service) = self
            .file_memory
            .as_ref()
            .filter(|service| service.facets_enabled())
        else {
            return;
        };
        service.clear_run(run_id).await;
    }

    fn process_execution_result(
        &self,
        summary: Result<LoopExecutionSummary, ExecutorError>,
    ) -> RunResult {
        match summary {
            Ok(exec_summary) => {
                let input_tokens = exec_summary.total_input_tokens;
                let output_tokens = exec_summary.total_output_tokens;
                match exec_summary.outcome {
                    LoopOutcome::Response(text) => RunResult {
                        output: text,
                        status: RunStatus::Completed,
                        error: None,
                        tool_steps: exec_summary.tool_steps,
                        total_input_tokens: input_tokens,
                        total_output_tokens: output_tokens,
                    },
                    LoopOutcome::Stopped => RunResult {
                        output: String::new(),
                        status: RunStatus::Paused,
                        error: Some("Execution was stopped".to_string()),
                        tool_steps: exec_summary.tool_steps,
                        total_input_tokens: input_tokens,
                        total_output_tokens: output_tokens,
                    },
                    LoopOutcome::MaxIterations => RunResult {
                        output: String::new(),
                        status: RunStatus::Failed,
                        error: Some(format!(
                            "Max iterations ({}) reached",
                            self.config.max_iterations
                        )),
                        tool_steps: exec_summary.tool_steps,
                        total_input_tokens: input_tokens,
                        total_output_tokens: output_tokens,
                    },
                    LoopOutcome::Failure(msg) => RunResult {
                        output: String::new(),
                        status: RunStatus::Failed,
                        error: Some(msg),
                        tool_steps: exec_summary.tool_steps,
                        total_input_tokens: input_tokens,
                        total_output_tokens: output_tokens,
                    },
                }
            }
            Err(e) => RunResult {
                output: String::new(),
                status: RunStatus::Failed,
                error: Some(e.to_string()),
                tool_steps: vec![],
                total_input_tokens: 0,
                total_output_tokens: 0,
            },
        }
    }
}
