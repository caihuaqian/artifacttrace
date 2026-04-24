//! ToolContext Registry - manages running tool contexts.
//!
//! Used for background tools and tools.list_running API.

use std::sync::RwLock;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::OnceLock;

use crate::tool_context::ToolContext;
use artifacttrace_core::{ToolCallInfo, TraceEvent};

/// Background event callback type - sends TraceEvent to trace.background.jsonl
pub type BackgroundEventCallback = Box<dyn Fn(&TraceEvent) + Send + Sync>;

static TOOL_CONTEXT_REGISTRY: OnceLock<ToolContextRegistry> = OnceLock::new();

/// Initialize the tool context registry.
pub fn init_tool_context_registry(max_concurrent: usize) {
    let _ = TOOL_CONTEXT_REGISTRY.set(ToolContextRegistry::new(max_concurrent));
}

/// Get the tool context registry.
pub fn get_tool_context_registry() -> Option<&'static ToolContextRegistry> {
    TOOL_CONTEXT_REGISTRY.get()
}

/// Tool context status info (for API).
#[derive(Debug, Clone, serde::Serialize)]
pub struct ToolContextStatusInfo {
    /// Tool context ID (was background_tool_id)
    pub tool_context_id: String,
    pub tool_call_id: String,
    pub tool_name: String,
    pub run_id: String,
    pub task_id: Option<String>,
    pub agent_id: String,
    pub status: String,
    pub pid: Option<u32>,
    pub command: Option<String>,
    pub arguments: Option<serde_json::Value>,
    pub start_time_ms: u64,
    pub duration_ms: u64,
    pub output_buffer: String,
}

/// Tool context registry.
pub struct ToolContextRegistry {
    /// Running tool contexts.
    contexts: RwLock<HashMap<String, Arc<ToolContext>>>,
    /// Semaphore for limiting concurrent background tools.
    semaphore: Arc<tokio::sync::Semaphore>,
    /// Callback for emitting events to trace.background.jsonl.
    /// Set by API layer during initialization.
    background_event_callback: RwLock<Option<Arc<BackgroundEventCallback>>>,
}

impl ToolContextRegistry {
    pub fn new(max_concurrent: usize) -> Self {
        Self {
            contexts: RwLock::new(HashMap::new()),
            semaphore: Arc::new(tokio::sync::Semaphore::new(max_concurrent)),
            background_event_callback: RwLock::new(None),
        }
    }

    /// Set the background event callback for trace.background.jsonl.
    /// Called by API layer during initialization.
    pub fn set_background_event_callback(&self, callback: BackgroundEventCallback) {
        let mut cb = self.background_event_callback.write().unwrap();
        *cb = Some(Arc::new(callback));
    }

    /// Emit background event to trace.background.jsonl.
    fn emit_background_event(&self, event: &TraceEvent) {
        let cb = self.background_event_callback.read().unwrap();
        if let Some(callback) = &*cb {
            callback(event);
        } else {
            tracing::warn!("background_event_callback not set, event not emitted");
        }
    }

    /// Emit tool_context_cancelled event to trace.background.jsonl.
    fn emit_tool_context_cancelled(&self, ctx: &Arc<ToolContext>) {
        let task_id = ctx.task_id.clone().unwrap_or_default();
        let event = TraceEvent::tool_context_cancelled(
            &ctx.run_id,
            &ctx.agent_id,
            &task_id,
            &ctx.tool_call_id,
            &ctx.id,
            &ctx.tool_name,
            ctx.duration_ms(),
        );

        self.emit_background_event(&event);
    }

    /// Emit tool_context_completed event to trace.background.jsonl.
    fn emit_tool_context_completed(&self, ctx: &Arc<ToolContext>, result: &serde_json::Value) {
        let task_id = ctx.task_id.clone().unwrap_or_default();
        let event = TraceEvent::tool_context_completed(
            &ctx.run_id,
            &ctx.agent_id,
            &task_id,
            &ctx.tool_call_id,
            &ctx.id,
            &ctx.tool_name,
            result.clone(),
            ctx.duration_ms(),
        );

        self.emit_background_event(&event);
    }

    /// Emit tool_context_failed event to trace.background.jsonl.
    fn emit_tool_context_failed(&self, ctx: &Arc<ToolContext>, error: &str) {
        let task_id = ctx.task_id.clone().unwrap_or_default();
        let event = TraceEvent::tool_context_failed(
            &ctx.run_id,
            &ctx.agent_id,
            &task_id,
            &ctx.tool_call_id,
            &ctx.id,
            &ctx.tool_name,
            error,
            ctx.duration_ms(),
        );

        self.emit_background_event(&event);
    }

    /// Handle tool context completion - emit event if is_async=true.
    /// Called by ToolContext.complete() when the tool finishes successfully.
    pub fn handle_tool_completed(&self, ctx: &Arc<ToolContext>, result: &serde_json::Value) {
        if ctx.switch_to_background_flag.load(std::sync::atomic::Ordering::SeqCst) {
            tracing::info!("Async tool completed, emitting tool_context_completed event");
            self.emit_tool_context_completed(ctx, result);
        }
    }

    /// Handle tool context failure - emit event if is_async=true.
    /// Called by ToolContext.fail() when the tool fails.
    pub fn handle_tool_failed(&self, ctx: &Arc<ToolContext>, error: &str) {
        if ctx.switch_to_background_flag.load(std::sync::atomic::Ordering::SeqCst) {
            tracing::info!("Async tool failed, emitting tool_context_failed event");
            self.emit_tool_context_failed(ctx, error);
        }
    }

    /// Register a tool context (for background execution).
    pub async fn register(&self, ctx: ToolContext) -> Result<Arc<ToolContext>, String> {
        // Acquire semaphore permit
        let permit = self.semaphore.clone()
            .acquire_owned()
            .await
            .map_err(|_| "Too many concurrent background tools")?;

        let ctx = Arc::new(ctx);
        let id = ctx.id.clone();

        // Store in registry
        {
            let mut contexts = self.contexts.write().unwrap();
            contexts.insert(id.clone(), ctx.clone());
        }

        tracing::info!("Registered tool context: {} ({})", ctx.tool_name, id);
        Ok(ctx)
    }

    /// Register a tool context synchronously (for foreground tools that may switch to background).
    /// Does not acquire semaphore permit - used for tracking purposes.
    pub fn register_sync(&self, ctx: ToolContext) -> Arc<ToolContext> {
        let ctx = Arc::new(ctx);
        let id = ctx.id.clone();

        // Store in registry without semaphore (for tracking/cancel/background switch)
        {
            let mut contexts = self.contexts.write().unwrap();
            contexts.insert(id.clone(), ctx.clone());
        }

        tracing::info!("Registered tool context (sync): {} ({})", ctx.tool_name, id);
        ctx
    }

    /// Get a tool context by ID.
    pub fn get(&self, id: &str) -> Option<Arc<ToolContext>> {
        let contexts = self.contexts.read().unwrap();
        contexts.get(id).cloned()
    }

    /// Get a tool context by tool_call_id.
    pub fn get_by_tool_call_id(&self, tool_call_id: &str) -> Option<Arc<ToolContext>> {
        let contexts = self.contexts.read().unwrap();
        contexts.values()
            .find(|ctx| ctx.tool_call_id == tool_call_id)
            .cloned()
    }

    /// Get status info by tool_call_id.
    pub fn get_status_info_by_tool_call_id(&self, tool_call_id: &str) -> Option<ToolContextStatusInfo> {
        self.get_by_tool_call_id(tool_call_id).map(|ctx| ToolContextStatusInfo {
            tool_context_id: ctx.id.clone(),
            tool_call_id: ctx.tool_call_id.clone(),
            tool_name: ctx.tool_name.clone(),
            run_id: ctx.run_id.clone(),
            task_id: ctx.task_id.clone(),
            agent_id: ctx.agent_id.clone(),
            status: match *ctx.status.lock().unwrap() {
                artifacttrace_core::ToolCallStatus::Running => "running",
                artifacttrace_core::ToolCallStatus::Completed => "completed",
                artifacttrace_core::ToolCallStatus::Failed => "failed",
                artifacttrace_core::ToolCallStatus::Cancelled => "cancelled",
                artifacttrace_core::ToolCallStatus::Pending => "pending",
                artifacttrace_core::ToolCallStatus::AwaitingApproval => "awaiting_approval",
                artifacttrace_core::ToolCallStatus::Rejected => "rejected",
                artifacttrace_core::ToolCallStatus::Skipped => "skipped",
            }.to_string(),
            pid: *ctx.pid.lock().unwrap(),
            command: ctx.command.clone(),
            arguments: ctx.arguments.clone(),
            start_time_ms: ctx.start_timestamp_ms,
            duration_ms: ctx.duration_ms(),
            output_buffer: ctx.get_output(),
        })
    }

    /// Cancel a tool context directly (for background tools only).
    /// Returns Ok(true) if cancelled successfully.
    /// Returns Err if tool not found or not in async mode.
    /// Also emits tool_context_cancelled event to trace.background.jsonl.
    pub fn cancel_async(&self, id: &str) -> Result<bool, String> {
        let ctx = self.get(id);
        match ctx {
            Some(ctx) => {
                // Check if in async mode
                if !ctx.switch_to_background_flag.load(std::sync::atomic::Ordering::SeqCst) {
                    return Err("Tool is not in async mode, use tools.cancel instead".to_string());
                }
                ctx.cancel();  // 发送 WebSocket 事件
                self.emit_tool_context_cancelled(&ctx);  // 发送 trace.background.jsonl 事件
                tracing::info!("Cancelled async tool context: {}", id);
                Ok(true)
            }
            None => Err(format!("Tool context not found: {}", id)),
        }
    }

    /// Cancel foreground tool (without emitting event).
    /// Returns Ok(true) if cancelled successfully.
    /// Returns Err if tool not found or already in async mode.
    pub fn cancel_foreground(&self, id: &str) -> Result<bool, String> {
        let ctx = self.get(id);
        match ctx {
            Some(ctx) => {
                // Check if NOT in async mode
                if ctx.switch_to_background_flag.load(std::sync::atomic::Ordering::SeqCst) {
                    return Err("Tool is in async mode, use tools.async_cancel instead".to_string());
                }
                ctx.cancel_without_event();  // 不发送事件，让 agentic_loop 处理
                tracing::info!("Cancelled foreground tool context: {}", id);
                Ok(true)
            }
            None => Err(format!("Tool context not found: {}", id)),
        }
    }

    /// Check if tool context is in async (background) mode.
    pub fn is_async(&self, id: &str) -> Option<bool> {
        let ctx = self.get(id);
        ctx.map(|ctx| ctx.switch_to_background_flag.load(std::sync::atomic::Ordering::SeqCst))
    }

    /// Remove a tool context (after completion/failure/cancellation).
    pub fn remove(&self, id: &str) {
        let mut contexts = self.contexts.write().unwrap();
        if contexts.remove(id).is_some() {
            tracing::info!("Removed tool context: {}", id);
        }
    }

    /// List all running tool contexts.
    pub fn list_running(&self) -> Vec<ToolContextStatusInfo> {
        let contexts = self.contexts.read().unwrap();
        contexts.values()
            .filter(|ctx| *ctx.status.lock().unwrap() == artifacttrace_core::ToolCallStatus::Running)
            .map(|ctx| ToolContextStatusInfo {
                tool_context_id: ctx.id.clone(),
                tool_call_id: ctx.tool_call_id.clone(),
                tool_name: ctx.tool_name.clone(),
                run_id: ctx.run_id.clone(),
                task_id: ctx.task_id.clone(),
                agent_id: ctx.agent_id.clone(),
                status: "running".to_string(),
                pid: *ctx.pid.lock().unwrap(),
                command: ctx.command.clone(),
                arguments: ctx.arguments.clone(),
                start_time_ms: ctx.start_timestamp_ms,
                duration_ms: ctx.duration_ms(),
                output_buffer: ctx.get_output(),
            })
            .collect()
    }

    /// List all tool contexts (including completed).
    pub fn list_all(&self) -> Vec<ToolCallInfo> {
        let contexts = self.contexts.read().unwrap();
        contexts.values()
            .map(|ctx| ctx.to_info())
            .collect()
    }

    /// Append output to a tool context (for streaming).
    pub async fn append_output(&self, id: &str, data: &str) {
        if let Some(ctx) = self.get(id) {
            let mut buf = ctx.output_buffer.lock().unwrap();
            buf.push_str(data);
        }
    }

    /// Get status info for a specific tool context.
    pub fn get_status_info(&self, id: &str) -> Option<ToolContextStatusInfo> {
        self.get(id).map(|ctx| ToolContextStatusInfo {
            tool_context_id: ctx.id.clone(),
            tool_call_id: ctx.tool_call_id.clone(),
            tool_name: ctx.tool_name.clone(),
            run_id: ctx.run_id.clone(),
            task_id: ctx.task_id.clone(),
            agent_id: ctx.agent_id.clone(),
            status: match *ctx.status.lock().unwrap() {
                artifacttrace_core::ToolCallStatus::Running => "running",
                artifacttrace_core::ToolCallStatus::Completed => "completed",
                artifacttrace_core::ToolCallStatus::Failed => "failed",
                artifacttrace_core::ToolCallStatus::Cancelled => "cancelled",
                artifacttrace_core::ToolCallStatus::Pending => "pending",
                artifacttrace_core::ToolCallStatus::AwaitingApproval => "awaiting_approval",
                artifacttrace_core::ToolCallStatus::Rejected => "rejected",
                artifacttrace_core::ToolCallStatus::Skipped => "skipped",
            }.to_string(),
            pid: *ctx.pid.lock().unwrap(),
            command: ctx.command.clone(),
            arguments: ctx.arguments.clone(),
            start_time_ms: ctx.start_timestamp_ms,
            duration_ms: ctx.duration_ms(),
            output_buffer: ctx.get_output(),
        })
    }

    /// List all running contexts with status info (alias for list_running).
    pub fn list_running_status(&self) -> Vec<ToolContextStatusInfo> {
        self.list_running()
    }

    /// Switch tool context to async (background) mode.
    /// This method:
    /// 1. Sets switch_to_background_flag = true
    /// 2. Emits tool_context_started event to trace.background.jsonl
    ///
    /// Used by:
    /// - tools.switch_async API (when user explicitly switches)
    /// - ShellTool (when command ends with &)
    ///
    /// After this call, registry.is_async() will return true for this context.
    pub fn switch_async_mode(&self, id: &str) -> bool {
        let ctx = self.get(id);
        if let Some(ctx) = ctx {
            ctx.switch_to_background_flag.store(true, std::sync::atomic::Ordering::SeqCst);
            tracing::info!("Switched tool context to async mode: {}", id);

            // Emit tool_context_started event to trace.background.jsonl
            self.emit_tool_context_started(&ctx);

            true
        } else {
            tracing::warn!("Tool context not found for switch_async_mode: {}", id);
            false
        }
    }

    /// Emit tool_context_started event to trace.background.jsonl.
    fn emit_tool_context_started(&self, ctx: &Arc<ToolContext>) {
        let task_id = ctx.task_id.clone().unwrap_or_default();
        let event = TraceEvent::tool_context_started(
            &ctx.run_id,
            &ctx.agent_id,
            &task_id,
            &ctx.tool_call_id,
            &ctx.id,
            &ctx.tool_name,
            ctx.arguments.clone().unwrap_or(serde_json::json!({})),
        );

        self.emit_background_event(&event);
    }

    /// Switch a foreground tool to background mode.
    /// DEPRECATED: Use switch_async_mode() instead (which also emits event).
    pub fn switch_to_background(&self, id: &str) -> bool {
        self.switch_async_mode(id)
    }
}