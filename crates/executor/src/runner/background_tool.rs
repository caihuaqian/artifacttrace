//! Background tool context for long-running tools.
//!
//! BackgroundTool has independent lifecycle, not tied to RunContext.
//! Used when a tool exceeds observe timeout and needs to run in background.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tokio::sync::{RwLock, Semaphore, OwnedSemaphorePermit};

// Import types from core
use artifacttrace_core::{ToolCallStatus, ToolCallInfo};

/// Maximum output buffer size (64KB)
const MAX_OUTPUT_BUFFER_SIZE: usize = 64 * 1024;

/// Background tool event callback type.
/// Called when background tool emits events (output, progress, completion).
pub type BackgroundToolEventCallback = Box<dyn Fn(BackgroundToolEventType, &serde_json::Value) + Send + Sync>;

/// Background tool event types (internal, for callback).
#[derive(Debug, Clone, Copy)]
pub enum BackgroundToolEventType {
    /// Tool started.
    Started,
    /// Output chunk (stdout/stderr).
    OutputChunk,
    /// Progress update.
    Progress,
    /// Completed successfully.
    Completed,
    /// Failed with error.
    Failed,
    /// Cancelled by user.
    Cancelled,
}

/// Background tool context (runtime state).
pub struct BackgroundTool {
    /// Unique background tool ID.
    pub id: String,

    /// Original tool_call_id from LLM request.
    pub tool_call_id: String,

    /// Tool name (shell, http, etc).
    pub tool_name: String,

    /// Run ID that started this tool.
    pub run_id: String,

    /// Task ID.
    pub task_id: String,

    /// Agent ID.
    pub agent_id: String,

    /// Current status.
    pub status: ToolCallStatus,

    /// Start time (for duration calculation).
    pub start_time: Instant,

    /// Start timestamp in UTC milliseconds (absolute time).
    pub start_timestamp_ms: u64,

    /// Event callback (push to RunRegistry).
    pub event_callback: Option<Arc<BackgroundToolEventCallback>>,

    /// Cancel flag.
    pub cancel_flag: Arc<AtomicBool>,

    /// Process PID (for shell).
    pub pid: Option<u32>,

    /// Error message (if failed).
    pub error: Option<String>,

    /// Result (if completed).
    pub result: Option<serde_json::Value>,

    /// Output buffer (limited to MAX_OUTPUT_BUFFER_SIZE).
    /// Keeps most recent output when buffer is full.
    pub output_buffer: String,

    /// Semaphore permit (released on completion/cancellation).
    /// Owned permit that will be automatically released when dropped.
    pub permit: Option<Arc<OwnedSemaphorePermit>>,

    /// Command or arguments (for display).
    pub command: Option<String>,
}

impl BackgroundTool {
    /// Check if cancelled.
    pub fn is_cancelled(&self) -> bool {
        self.cancel_flag.load(Ordering::SeqCst)
    }

    /// Get duration so far.
    pub fn duration_ms(&self) -> u64 {
        self.start_time.elapsed().as_millis() as u64
    }

    /// Emit event through callback.
    fn emit_event(&self, event_type: BackgroundToolEventType, data: &serde_json::Value) {
        if let Some(callback) = &self.event_callback {
            callback(event_type, data);
        }
    }

    /// Emit output chunk and append to buffer (with size limit).
    pub fn emit_output(&mut self, stream: &str, data: &str) {
        // Append to buffer with size limit
        self.append_output(data);

        // Emit event through callback with full context
        if let Some(callback) = &self.event_callback {
            callback(BackgroundToolEventType::OutputChunk, &serde_json::json!({
                "background_tool_id": self.id,
                "run_id": self.run_id,
                "task_id": self.task_id,
                "agent_id": self.agent_id,
                "tool_name": self.tool_name,
                "stream": stream,
                "data": data,
            }));
        }
    }

    /// Append output to buffer with size limit (head 32KB + tail 32KB).
    /// If buffer exceeds MAX_OUTPUT_BUFFER_SIZE, keep head and tail portions.
    fn append_output(&mut self, data: &str) {
        self.output_buffer.push_str(data);

        // Check size limit
        if self.output_buffer.len() > MAX_OUTPUT_BUFFER_SIZE {
            // Keep head 32KB and tail 32KB
            let head_size = MAX_OUTPUT_BUFFER_SIZE / 2;
            let tail_size = MAX_OUTPUT_BUFFER_SIZE / 2;

            // Find valid UTF-8 boundary for head
            let mut head_end = head_size;
            while head_end < self.output_buffer.len() && !self.output_buffer.is_char_boundary(head_end) {
                head_end += 1;
            }

            // Find valid UTF-8 boundary for tail start
            let tail_start = self.output_buffer.len() - tail_size;
            let mut tail_boundary = tail_start;
            while tail_boundary < self.output_buffer.len() && !self.output_buffer.is_char_boundary(tail_boundary) {
                tail_boundary += 1;
            }

            // Calculate truncated size
            let truncated_size = self.output_buffer.len() - head_end - (self.output_buffer.len() - tail_boundary);

            // Combine head + truncation note + tail
            let truncated_note = format!("\n\n... [truncated {} bytes] ...\n\n", truncated_size);
            self.output_buffer = self.output_buffer[..head_end].to_string()
                + &truncated_note
                + &self.output_buffer[tail_boundary..];
        }
    }

    /// Get current output buffer.
    pub fn get_output(&self) -> &str {
        &self.output_buffer
    }

    /// Emit progress.
    pub fn emit_progress(&self, message: &str, percent: Option<u8>) {
        self.emit_event(BackgroundToolEventType::Progress, &serde_json::json!({
            "background_tool_id": self.id,
            "message": message,
            "percent": percent,
        }));
    }

    /// Mark as completed.
    pub fn complete(&mut self, result: serde_json::Value) {
        // Check if already cancelled/completed/failed to prevent duplicate events
        if self.status != ToolCallStatus::Running {
            return;
        }

        self.status = ToolCallStatus::Completed;
        self.result = Some(result.clone());

        // Release semaphore permit immediately
        self.permit = None;

        // Include output buffer in result
        let final_result = if !self.output_buffer.is_empty() {
            serde_json::json!({
                "output_buffer": self.output_buffer,
                "result": result,
                "duration_ms": self.duration_ms(),
            })
        } else {
            result
        };

        self.emit_event(BackgroundToolEventType::Completed, &serde_json::json!({
            "background_tool_id": self.id,
            "run_id": self.run_id,
            "task_id": self.task_id,
            "agent_id": self.agent_id,
            "result": final_result,
            "duration_ms": self.duration_ms(),
        }));
    }

    /// Mark as failed.
    pub fn fail(&mut self, error: String) {
        // Check if already cancelled/completed/failed to prevent duplicate events
        if self.status != ToolCallStatus::Running {
            return;
        }

        self.status = ToolCallStatus::Failed;
        self.error = Some(error.clone());

        // Release semaphore permit immediately
        self.permit = None;

        self.emit_event(BackgroundToolEventType::Failed, &serde_json::json!({
            "background_tool_id": self.id,
            "run_id": self.run_id,
            "task_id": self.task_id,
            "agent_id": self.agent_id,
            "error": error,
            "output_buffer": self.output_buffer,
            "duration_ms": self.duration_ms(),
        }));
    }

    /// Mark as cancelled.
    pub fn cancel(&mut self) {
        // Check if already cancelled/completed/failed to prevent duplicate events
        if self.status != ToolCallStatus::Running {
            return;
        }

        self.cancel_flag.store(true, Ordering::SeqCst);
        self.status = ToolCallStatus::Cancelled;

        // Release semaphore permit immediately
        self.permit = None;

        // Include output_buffer in cancelled event
        self.emit_event(BackgroundToolEventType::Cancelled, &serde_json::json!({
            "background_tool_id": self.id,
            "run_id": self.run_id,
            "task_id": self.task_id,
            "agent_id": self.agent_id,
            "output_buffer": self.output_buffer,
            "duration_ms": self.duration_ms(),
        }));
    }

    /// Convert to ToolCallInfo (lightweight).
    pub fn to_info(&self) -> ToolCallInfo {
        ToolCallInfo::background(
            self.tool_call_id.clone(),
            self.id.clone(),
            self.tool_name.clone(),
            self.run_id.clone(),
            self.task_id.clone(),
            Some(self.agent_id.clone()),
            self.start_timestamp_ms,
            self.pid,
            self.command.clone(),
        )
    }
}

/// Background tool registry (global singleton).
/// Initialized at server startup, similar to RunRegistry.
pub struct BackgroundToolRegistry {
    /// Active background tools.
    tools: RwLock<HashMap<String, Arc<RwLock<BackgroundTool>>>>,

    /// Global event callback (set by API layer).
    event_callback: RwLock<Option<Arc<BackgroundToolEventCallback>>>,

    /// Semaphore for concurrent limit (8 permits).
    /// When all permits are acquired, new requests wait in queue.
    semaphore: Arc<Semaphore>,
}

impl std::fmt::Debug for BackgroundToolRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BackgroundToolRegistry")
            .field("available_permits", &self.semaphore.available_permits())
            .finish()
    }
}

impl BackgroundToolRegistry {
    /// Create new registry with max concurrent limit.
    pub fn new(max_concurrent: usize) -> Self {
        Self {
            tools: RwLock::new(HashMap::new()),
            event_callback: RwLock::new(None),
            semaphore: Arc::new(Semaphore::new(max_concurrent)),
        }
    }

    /// Set global event callback (called by API layer at startup).
    pub async fn set_event_callback(&self, callback: BackgroundToolEventCallback) {
        let mut cb = self.event_callback.write().await;
        *cb = Some(Arc::new(callback));
    }

    /// Generate background tool ID.
    fn generate_id() -> String {
        format!("bg_{}", uuid::Uuid::new_v4().to_string().replace("-", "")[..12].to_string())
    }

    /// Register a new background tool.
    /// Waits for a slot if concurrent limit is reached (semaphore queueing).
    /// Returns Arc<RwLock<BackgroundTool>> for the caller to use.
    pub async fn register(
        &self,
        tool_call_id: &str,
        tool_name: &str,
        run_id: &str,
        task_id: &str,
        agent_id: &str,
        pid: Option<u32>,
        arguments: &serde_json::Value,
    ) -> Option<Arc<RwLock<BackgroundTool>>> {
        // Acquire permit (wait in queue if limit reached)
        let permit = match self.semaphore.clone().acquire_owned().await {
            Ok(permit) => Arc::new(permit),
            Err(_) => {
                tracing::warn!("Semaphore closed, cannot register background tool");
                return None;
            }
        };

        let id = Self::generate_id();
        let cancel_flag = Arc::new(AtomicBool::new(false));

        // Get event callback
        let event_callback = self.event_callback.read().await.clone();

        // Extract command from arguments for display
        let command = arguments.get("command")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());

        let tool = BackgroundTool {
            id: id.clone(),
            tool_call_id: tool_call_id.to_string(),
            tool_name: tool_name.to_string(),
            run_id: run_id.to_string(),
            task_id: task_id.to_string(),
            agent_id: agent_id.to_string(),
            status: ToolCallStatus::Running,
            start_time: Instant::now(),
            start_timestamp_ms: SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64,
            event_callback,
            cancel_flag: cancel_flag.clone(),
            pid,
            error: None,
            result: None,
            output_buffer: String::new(),
            permit: Some(permit),
            command,
        };

        // Emit started event
        if let Some(callback) = &tool.event_callback {
            callback(BackgroundToolEventType::Started, &serde_json::json!({
                "background_tool_id": id,
                "tool_call_id": tool_call_id,
                "tool_name": tool_name,
                "run_id": run_id,
                "task_id": task_id,
                "agent_id": agent_id,
                "arguments": arguments,
            }));
        }

        let tool_arc = Arc::new(RwLock::new(tool));

        // Register
        {
            let mut tools = self.tools.write().await;
            tools.insert(id.clone(), tool_arc.clone());
        }

        tracing::info!("Registered background tool {} ({}) - {} permits available", id, tool_name, self.semaphore.available_permits());

        Some(tool_arc)
    }

    /// Cancel a background tool.
    pub async fn cancel(&self, background_tool_id: &str) -> bool {
        let tools = self.tools.read().await;
        if let Some(tool) = tools.get(background_tool_id) {
            let mut tool = tool.write().await;
            if tool.status == ToolCallStatus::Running {
                tool.cancel();
                tracing::info!("Cancelled background tool {}", background_tool_id);
                return true;
            }
        }
        false
    }

    /// Get ToolCallInfo of a background tool.
    pub async fn get_info(&self, background_tool_id: &str) -> Option<ToolCallInfo> {
        let tools = self.tools.read().await;
        if let Some(tool) = tools.get(background_tool_id) {
            let t = tool.read().await;
            let mut info = t.to_info();
            info.status = t.status;
            info.error = t.error.clone();
            Some(info)
        } else {
            None
        }
    }

    /// Get detailed status info (with output_buffer) for API response.
    pub async fn get_status_info(&self, background_tool_id: &str) -> Option<BackgroundToolStatusInfo> {
        let tools = self.tools.read().await;
        if let Some(tool) = tools.get(background_tool_id) {
            let t = tool.read().await;
            Some(BackgroundToolStatusInfo {
                background_tool_id: t.id.clone(),
                tool_call_id: t.tool_call_id.clone(),
                tool_name: t.tool_name.clone(),
                run_id: t.run_id.clone(),
                task_id: t.task_id.clone(),
                status: t.status,
                start_time_ms: t.start_timestamp_ms,
                pid: t.pid,
                error: t.error.clone(),
                command: t.command.clone(),
                output_buffer: t.output_buffer.clone(),
            })
        } else {
            None
        }
    }

    /// List all running background tools as ToolCallInfo.
    pub async fn list_running(&self) -> Vec<ToolCallInfo> {
        let tools = self.tools.read().await;
        let mut result = Vec::new();
        for tool in tools.values() {
            let t = tool.read().await;
            if t.status == ToolCallStatus::Running {
                let mut info = t.to_info();
                info.status = t.status;
                result.push(info);
            }
        }
        result
    }

    /// List all running background tools as BackgroundToolStatusInfo (with output_buffer).
    pub async fn list_running_status(&self) -> Vec<BackgroundToolStatusInfo> {
        let tools = self.tools.read().await;
        let mut result = Vec::new();
        for tool in tools.values() {
            let t = tool.read().await;
            if t.status == ToolCallStatus::Running {
                result.push(BackgroundToolStatusInfo {
                    background_tool_id: t.id.clone(),
                    tool_call_id: t.tool_call_id.clone(),
                    tool_name: t.tool_name.clone(),
                    run_id: t.run_id.clone(),
                    task_id: t.task_id.clone(),
                    status: t.status,
                    start_time_ms: t.start_timestamp_ms,
                    pid: t.pid,
                    error: t.error.clone(),
                    command: t.command.clone(),
                    output_buffer: t.output_buffer.clone(),
                });
            }
        }
        result
    }

    /// Remove completed/failed/cancelled tools after retention period.
    pub async fn cleanup(&self, retention_ms: u64) {
        let mut to_remove = Vec::new();
        {
            let tools = self.tools.read().await;
            for (id, tool) in &*tools {
                let t = tool.read().await;
                if t.status != ToolCallStatus::Running
                    && t.start_time.elapsed().as_millis() as u64 > retention_ms {
                    to_remove.push(id.clone());
                }
            }
        }

        if !to_remove.is_empty() {
            let mut tools = self.tools.write().await;
            for id in to_remove {
                tools.remove(&id);
                tracing::debug!("Cleaned up background tool {}", id);
            }
        }
    }

    /// Get count of running tools.
    pub async fn running_count(&self) -> usize {
        let tools = self.tools.read().await;
        let mut count = 0;
        for tool in tools.values() {
            let t = tool.read().await;
            if t.status == ToolCallStatus::Running {
                count += 1;
            }
        }
        count
    }
}

/// Background tool status info for API response (with output_buffer).
#[derive(Debug, Clone, Serialize)]
pub struct BackgroundToolStatusInfo {
    pub background_tool_id: String,
    pub tool_call_id: String,
    pub tool_name: String,
    pub run_id: String,
    pub task_id: String,
    pub status: ToolCallStatus,
    pub start_time_ms: u64,
    pub pid: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub output_buffer: String,
}

impl BackgroundToolStatusInfo {
    /// Convert to lightweight ToolCallInfo (without output_buffer).
    pub fn to_info(&self) -> ToolCallInfo {
        ToolCallInfo::background(
            self.tool_call_id.clone(),
            self.background_tool_id.clone(),
            self.tool_name.clone(),
            self.run_id.clone(),
            self.task_id.clone(),
            None,
            self.start_time_ms,
            self.pid,
            self.command.clone(),
        )
    }
}

// Global registry
static BACKGROUND_TOOL_REGISTRY: std::sync::OnceLock<Arc<BackgroundToolRegistry>> = std::sync::OnceLock::new();

/// Initialize global registry (at server startup).
pub fn init_background_tool_registry() -> Arc<BackgroundToolRegistry> {
    let registry = Arc::new(BackgroundToolRegistry::new(8));
    BACKGROUND_TOOL_REGISTRY.set(registry.clone()).expect("BackgroundToolRegistry already initialized");
    tracing::info!("BackgroundToolRegistry initialized");
    registry
}

/// Get global registry.
pub fn get_background_tool_registry() -> Option<Arc<BackgroundToolRegistry>> {
    BACKGROUND_TOOL_REGISTRY.get().cloned()
}

/// Check if registry is initialized.
pub fn is_background_tool_registry_initialized() -> bool {
    BACKGROUND_TOOL_REGISTRY.get().is_some()
}

// ========================================================================
// Streaming helpers for BackgroundTool
// ========================================================================

/// Stream output from a reader to BackgroundTool (chunked by size or time).
/// Sends chunks when:
/// - Buffer exceeds 100 bytes
/// - 100ms elapsed since last send (if buffer non-empty)
/// - Stream ends
pub async fn stream_output<S>(
    stream: S,
    bg_tool: Arc<RwLock<BackgroundTool>>,
    stream_name: &'static str,
) where S: tokio::io::AsyncRead + Unpin + Send {
    use tokio::io::{BufReader, AsyncReadExt};
    use tokio::time::{timeout, Duration, Instant};

    const CHUNK_SIZE: usize = 100;
    const FLUSH_INTERVAL_MS: u64 = 100;

    let mut reader = BufReader::new(stream);
    let mut chunk_buf = Vec::with_capacity(CHUNK_SIZE * 2);
    let mut byte_buf = [0u8; CHUNK_SIZE];
    let mut last_flush = Instant::now();

    let cancel_flag = {
        let bg = bg_tool.read().await;
        bg.cancel_flag.clone()
    };

    loop {
        if cancel_flag.load(Ordering::SeqCst) {
            // Send remaining before exit
            if !chunk_buf.is_empty() {
                let chunk = String::from_utf8_lossy(&chunk_buf).to_string();
                let mut bg = bg_tool.write().await;
                bg.emit_output(stream_name, &chunk);
            }
            break;
        }

        let read_result = timeout(Duration::from_millis(FLUSH_INTERVAL_MS), reader.read(&mut byte_buf)).await;

        match read_result {
            Ok(Ok(0)) => {
                // EOF - send remaining
                if !chunk_buf.is_empty() {
                    let chunk = String::from_utf8_lossy(&chunk_buf).to_string();
                    let mut bg = bg_tool.write().await;
                    bg.emit_output(stream_name, &chunk);
                }
                break;
            }
            Ok(Ok(n)) => {
                chunk_buf.extend_from_slice(&byte_buf[..n]);

                if chunk_buf.len() >= CHUNK_SIZE {
                    let chunk = String::from_utf8_lossy(&chunk_buf).to_string();
                    let mut bg = bg_tool.write().await;
                    bg.emit_output(stream_name, &chunk);
                    chunk_buf.clear();
                    last_flush = Instant::now();
                }
            }
            Ok(Err(e)) => {
                tracing::warn!("Error reading {}: {}", stream_name, e);
                if !chunk_buf.is_empty() {
                    let chunk = String::from_utf8_lossy(&chunk_buf).to_string();
                    let mut bg = bg_tool.write().await;
                    bg.emit_output(stream_name, &chunk);
                }
                break;
            }
            Err(_) => {
                // Timeout - flush if non-empty
                if !chunk_buf.is_empty() && last_flush.elapsed() >= Duration::from_millis(FLUSH_INTERVAL_MS) {
                    let chunk = String::from_utf8_lossy(&chunk_buf).to_string();
                    let mut bg = bg_tool.write().await;
                    bg.emit_output(stream_name, &chunk);
                    chunk_buf.clear();
                    last_flush = Instant::now();
                }
            }
        }
    }
}