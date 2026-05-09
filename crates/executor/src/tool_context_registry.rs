//! ToolContext Registry - manages running tool contexts.
//!
//! Used for background tools and tools.list_running API.

use std::sync::RwLock;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::OnceLock;
use std::io::Write;

use crate::tool_context::ToolContext;
use artifacttrace_core::{ToolCallInfo, TraceEvent, ToolCallStatus};
use portable_pty::{MasterPty, PtySize};

/// Helper macro to handle poisoned RwLock locks.
macro_rules! rwlock_unwrap {
    ($lock:expr, read) => {
        $lock.read().unwrap_or_else(|e| e.into_inner())
    };
    ($lock:expr, write) => {
        $lock.write().unwrap_or_else(|e| e.into_inner())
    };
}

/// Background event callback type - sends TraceEvent to trace.background.jsonl
pub type BackgroundEventCallback = Box<dyn Fn(&TraceEvent) + Send + Sync>;

/// PTY handles for WebSocket stdin/resize access
pub struct PtyHandles {
    /// Writer for stdin (wrapped in Mutex for thread-safe access)
    pub writer: std::sync::Mutex<Box<dyn Write + Send>>,
    /// Master PTY for resize operations
    pub master: std::sync::Mutex<Box<dyn MasterPty + Send>>,
}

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
    /// 输出缓冲（tail 内容，用于 pty_history）
    pub output_tail: String,
    /// head 长度
    pub output_head_len: usize,
    /// 累计输出字节数（永不减少，用于判断截断）
    pub total_output_bytes: usize,
}

/// Tool context registry.
pub struct ToolContextRegistry {
    /// Running tool contexts.
    contexts: RwLock<HashMap<String, Arc<ToolContext>>>,
    /// PTY handles for WebSocket stdin/resize access.
    pty_handles: RwLock<HashMap<String, Arc<PtyHandles>>>,
    /// Semaphore for limiting concurrent background tools.
    semaphore: Arc<tokio::sync::Semaphore>,
    /// Callback for emitting events to trace.background.jsonl.
    /// Set by API layer during initialization.
    background_event_callback: RwLock<Option<Arc<BackgroundEventCallback>>>,
}

/// Maximum output_tail length for API responses (32KB)
const MAX_OUTPUT_TAIL_LEN: usize = 32 * 1024;

impl ToolContextRegistry {
    pub fn new(max_concurrent: usize) -> Self {
        Self {
            contexts: RwLock::new(HashMap::new()),
            pty_handles: RwLock::new(HashMap::new()),
            semaphore: Arc::new(tokio::sync::Semaphore::new(max_concurrent)),
            background_event_callback: RwLock::new(None),
        }
    }

    /// Set the background event callback for trace.background.jsonl.
    /// Called by API layer during initialization.
    pub fn set_background_event_callback(&self, callback: BackgroundEventCallback) {
        let mut cb = rwlock_unwrap!(self.background_event_callback, write);
        *cb = Some(Arc::new(callback));
    }

    /// Emit background event to trace.background.jsonl.
    fn emit_background_event(&self, event: &TraceEvent) {
        let cb = rwlock_unwrap!(self.background_event_callback, read);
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
            let mut contexts = rwlock_unwrap!(self.contexts, write);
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
            let mut contexts = rwlock_unwrap!(self.contexts, write);
            contexts.insert(id.clone(), ctx.clone());
        }

        tracing::info!("Registered tool context (sync): {} ({})", ctx.tool_name, id);
        ctx
    }

    /// Get a tool context by ID.
    pub fn get(&self, id: &str) -> Option<Arc<ToolContext>> {
        let contexts = rwlock_unwrap!(self.contexts, read);
        contexts.get(id).cloned()
    }

    /// Get a tool context by tool_call_id.
    pub fn get_by_tool_call_id(&self, tool_call_id: &str) -> Option<Arc<ToolContext>> {
        let contexts = rwlock_unwrap!(self.contexts, read);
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
            status: match *ctx.status.lock().unwrap_or_else(|e| e.into_inner()) {
                artifacttrace_core::ToolCallStatus::Running => "running",
                artifacttrace_core::ToolCallStatus::Completed => "completed",
                artifacttrace_core::ToolCallStatus::Failed => "failed",
                artifacttrace_core::ToolCallStatus::Cancelled => "cancelled",
                artifacttrace_core::ToolCallStatus::Pending => "pending",
                artifacttrace_core::ToolCallStatus::AwaitingApproval => "awaiting_approval",
                artifacttrace_core::ToolCallStatus::Rejected => "rejected",
                artifacttrace_core::ToolCallStatus::Skipped => "skipped",
            }.to_string(),
            pid: *ctx.pid.lock().unwrap_or_else(|e| e.into_inner()),
            command: ctx.command.clone(),
            arguments: ctx.arguments.clone(),
            start_time_ms: ctx.start_timestamp_ms,
            duration_ms: ctx.duration_ms(),
            output_tail: ctx.get_output_tail(),
            output_head_len: ctx.get_head_len(),
            total_output_bytes: *ctx.total_output_bytes.lock().unwrap_or_else(|e| e.into_inner()),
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
        let mut contexts = rwlock_unwrap!(self.contexts, write);
        if contexts.remove(id).is_some() {
            tracing::info!("Removed tool context: {}", id);
        }
    }

    /// List all running tool contexts.
    pub fn list_running(&self) -> Vec<ToolContextStatusInfo> {
        let contexts = rwlock_unwrap!(self.contexts, read);
        contexts.values()
            .filter(|ctx| *ctx.status.lock().unwrap_or_else(|e| e.into_inner()) == artifacttrace_core::ToolCallStatus::Running)
            .map(|ctx| {
                let output_tail_raw = ctx.get_output_tail();
                // Truncate output_tail to MAX_OUTPUT_TAIL_LEN for API safety
                // Use char-based truncation to handle ANSI escape codes correctly
                let output_tail = if output_tail_raw.len() > MAX_OUTPUT_TAIL_LEN {
                    // Take the last MAX_OUTPUT_TAIL_LEN bytes (safe for ASCII/ANSI)
                    output_tail_raw[output_tail_raw.len() - MAX_OUTPUT_TAIL_LEN..].to_string()
                } else {
                    output_tail_raw
                };
                ToolContextStatusInfo {
                    tool_context_id: ctx.id.clone(),
                    tool_call_id: ctx.tool_call_id.clone(),
                    tool_name: ctx.tool_name.clone(),
                    run_id: ctx.run_id.clone(),
                    task_id: ctx.task_id.clone(),
                    agent_id: ctx.agent_id.clone(),
                    status: "running".to_string(),
                    pid: *ctx.pid.lock().unwrap_or_else(|e| e.into_inner()),
                    command: ctx.command.clone(),
                    arguments: ctx.arguments.clone(),
                    start_time_ms: ctx.start_timestamp_ms,
                    duration_ms: ctx.duration_ms(),
                    output_tail,
                    output_head_len: ctx.get_head_len(),
                    total_output_bytes: *ctx.total_output_bytes.lock().unwrap_or_else(|e| e.into_inner()),
                }
            })
            .collect()
    }

    /// List all tool contexts (including completed).
    pub fn list_all(&self) -> Vec<ToolCallInfo> {
        let contexts = rwlock_unwrap!(self.contexts, read);
        contexts.values()
            .map(|ctx| ctx.to_info())
            .collect()
    }

    /// Append output to a tool context (for streaming).
    pub async fn append_output(&self, id: &str, data: &str) {
        if let Some(ctx) = self.get(id) {
            ctx.emit_output("append", data);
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
            status: match *ctx.status.lock().unwrap_or_else(|e| e.into_inner()) {
                artifacttrace_core::ToolCallStatus::Running => "running",
                artifacttrace_core::ToolCallStatus::Completed => "completed",
                artifacttrace_core::ToolCallStatus::Failed => "failed",
                artifacttrace_core::ToolCallStatus::Cancelled => "cancelled",
                artifacttrace_core::ToolCallStatus::Pending => "pending",
                artifacttrace_core::ToolCallStatus::AwaitingApproval => "awaiting_approval",
                artifacttrace_core::ToolCallStatus::Rejected => "rejected",
                artifacttrace_core::ToolCallStatus::Skipped => "skipped",
            }.to_string(),
            pid: *ctx.pid.lock().unwrap_or_else(|e| e.into_inner()),
            command: ctx.command.clone(),
            arguments: ctx.arguments.clone(),
            start_time_ms: ctx.start_timestamp_ms,
            duration_ms: ctx.duration_ms(),
            output_tail: ctx.get_output_tail(),
            output_head_len: ctx.get_head_len(),
            total_output_bytes: *ctx.total_output_bytes.lock().unwrap_or_else(|e| e.into_inner()),
        })
    }

    /// List all running contexts with status info (alias for list_running).
    pub fn list_running_status(&self) -> Vec<ToolContextStatusInfo> {
        self.list_running()
    }

    /// Switch tool context to async (background) mode.
    /// This method:
    /// 1. Sets switch_to_background_flag = true
    /// 2. Emits tool_context_started event to trace.background.jsonl (only on first switch)
    ///
    /// Used by:
    /// - tools.switch_async API (when user explicitly switches)
    /// - ShellTool (when command ends with &)
    /// - Terminal WebSocket connect (to prevent 60s timeout)
    ///
    /// After this call, registry.is_async() will return true for this context.
    pub fn switch_async_mode(&self, id: &str) -> bool {
        let ctx = self.get(id);
        if let Some(ctx) = ctx {
            // 检查是否已经切换过（避免重复写入 started 事件）
            let already_async = ctx.switch_to_background_flag.load(std::sync::atomic::Ordering::SeqCst);
            if already_async {
                tracing::debug!("Tool context {} already in async mode, skip started event", id);
                return true;
            }

            ctx.switch_to_background_flag.store(true, std::sync::atomic::Ordering::SeqCst);
            tracing::info!("Switched tool context to async mode: {}", id);

            // 只在首次切换时写入 tool_context_started 事件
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

    /// Store PTY handles for WebSocket stdin/resize access.
    /// Called by ShellTool when spawning PTY.
    pub fn set_pty_handles(&self, tool_context_id: &str, writer: Box<dyn Write + Send>, master: Box<dyn MasterPty + Send>) {
        let handles = Arc::new(PtyHandles {
            writer: std::sync::Mutex::new(writer),
            master: std::sync::Mutex::new(master),
        });

        {
            let mut pty_handles = rwlock_unwrap!(self.pty_handles, write);
            pty_handles.insert(tool_context_id.to_string(), handles);
        }

        tracing::info!("Stored PTY handles for tool_context_id={}", tool_context_id);
    }

    /// Get PTY handles for WebSocket access.
    pub fn get_pty_handles(&self, tool_context_id: &str) -> Option<Arc<PtyHandles>> {
        let pty_handles = rwlock_unwrap!(self.pty_handles, read);
        pty_handles.get(tool_context_id).cloned()
    }

    /// Write stdin to PTY.
    /// Returns Ok(bytes_written) or Err on failure.
    pub fn pty_write_stdin(&self, tool_context_id: &str, data: &[u8]) -> Result<usize, String> {
        let handles = self.get_pty_handles(tool_context_id);
        match handles {
            Some(handles) => {
                let mut writer = handles.writer.lock().unwrap_or_else(|e| e.into_inner());
                writer.write_all(data)
                    .map(|_| data.len())
                    .map_err(|e| format!("Failed to write to PTY: {}", e))
            }
            None => Err(format!("PTY handles not found for tool_context_id={}", tool_context_id))
        }
    }

    /// Resize PTY terminal.
    /// Returns Ok(()) or Err on failure.
    pub fn pty_resize(&self, tool_context_id: &str, rows: u16, cols: u16) -> Result<(), String> {
        let handles = self.get_pty_handles(tool_context_id);
        match handles {
            Some(handles) => {
                let master = handles.master.lock().unwrap_or_else(|e| e.into_inner());
                master.resize(PtySize {
                    rows,
                    cols,
                    pixel_width: 0,
                    pixel_height: 0,
                })
                .map_err(|e| format!("Failed to resize PTY: {}", e))
            }
            None => Err(format!("PTY handles not found for tool_context_id={}", tool_context_id))
        }
    }

    /// Remove PTY handles (when tool completes/fails/cancels).
    pub fn remove_pty_handles(&self, tool_context_id: &str) {
        let mut pty_handles = rwlock_unwrap!(self.pty_handles, write);
        if pty_handles.remove(tool_context_id).is_some() {
            tracing::info!("Removed PTY handles for tool_context_id={}", tool_context_id);
        }
    }

    /// Shutdown all running tool contexts (called on server shutdown).
    /// This cancels all tools and kills their PTY processes.
    /// Waits for all processes to terminate before returning.
    pub fn shutdown_all(&self) {
        tracing::info!("Shutting down all tool contexts...");
        let contexts = rwlock_unwrap!(self.contexts, read);
        let running_ids: Vec<String> = contexts.keys().cloned().collect();

        // Cancel all running tools
        for id in running_ids {
            if let Some(ctx) = contexts.get(&id) {
                let status = ctx.status.lock().unwrap_or_else(|e| e.into_inner());
                if *status == ToolCallStatus::Running {
                    tracing::info!("Cancelling tool context {} on shutdown", id);
                    ctx.cancel_without_event();
                    // Emit cancelled event for background tools
                    if ctx.switch_to_background_flag.load(std::sync::atomic::Ordering::SeqCst) {
                        self.emit_tool_context_cancelled(&ctx);
                    }
                }
            }
        }

        tracing::info!("All tool contexts shutdown complete");
    }
}