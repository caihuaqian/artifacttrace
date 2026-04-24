//! Tool execution context.
//!
//! ToolContext is the unified context for tool execution.
//! - Foreground: created, executed, then dropped
//! - Background: created, registered to Registry, long-running

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use artifacttrace_core::{ToolCallStatus, ToolCallInfo};

/// Maximum output buffer size (64KB)
pub const MAX_OUTPUT_BUFFER_SIZE: usize = 64 * 1024;

/// Tool context event callback type.
pub type ToolContextEventCallback = Box<dyn Fn(ToolContextEventType, &serde_json::Value) + Send + Sync>;

/// Tool context event types.
#[derive(Debug, Clone, Copy)]
pub enum ToolContextEventType {
    Started,
    OutputChunk,
    Progress,
    Completed,
    Failed,
    Cancelled,
}

/// Tool execution context.
pub struct ToolContext {
    // === 执行状态 (Mutex for &self mutability) ===

    pub id: String,
    pub tool_call_id: String,
    pub tool_name: String,
    pub status: Mutex<ToolCallStatus>,
    pub start_time: Instant,
    pub start_timestamp_ms: u64,
    pub cancel_flag: Arc<AtomicBool>,
    /// Flag to signal tool should switch to background mode (not cancel)
    pub switch_to_background_flag: Arc<AtomicBool>,
    pub cancel_callback: Option<Arc<dyn Fn(u32) + Send + Sync>>,
    pub pid: Mutex<Option<u32>>,
    pub output_buffer: Mutex<String>,
    pub error: Mutex<Option<String>>,
    pub result: Mutex<Option<serde_json::Value>>,
    pub command: Option<String>,
    pub arguments: Option<serde_json::Value>,
    pub permit: Option<Arc<tokio::sync::OwnedSemaphorePermit>>,

    // === Run 信息 ===

    pub run_id: String,
    pub agent_id: String,
    pub task_id: Option<String>,
    pub workspace_root: PathBuf,
    pub task_dir: Option<PathBuf>,

    // === Agent depth ===

    pub depth: u32,
    pub max_agent_depth: u32,
    pub root_run_id: Option<String>,
    pub history_mode: Option<String>,
    pub ui_context: Option<Arc<artifacttrace_core::RunStartContext>>,
    pub mode: Option<String>,

    // === 事件 ===

    pub event_callback: Option<Arc<ToolContextEventCallback>>,
}

impl Clone for ToolContext {
    fn clone(&self) -> Self {
        Self {
            id: self.id.clone(),
            tool_call_id: self.tool_call_id.clone(),
            tool_name: self.tool_name.clone(),
            status: Mutex::new(*self.status.lock().unwrap()),
            start_time: self.start_time,
            start_timestamp_ms: self.start_timestamp_ms,
            cancel_flag: Arc::clone(&self.cancel_flag),
            switch_to_background_flag: Arc::clone(&self.switch_to_background_flag),
            cancel_callback: self.cancel_callback.clone(),
            pid: Mutex::new(*self.pid.lock().unwrap()),
            output_buffer: Mutex::new(self.output_buffer.lock().unwrap().clone()),
            error: Mutex::new(self.error.lock().unwrap().clone()),
            result: Mutex::new(self.result.lock().unwrap().clone()),
            command: self.command.clone(),
            arguments: self.arguments.clone(),
            permit: None, // permit cannot be cloned, always None for cloned contexts
            run_id: self.run_id.clone(),
            agent_id: self.agent_id.clone(),
            task_id: self.task_id.clone(),
            workspace_root: self.workspace_root.clone(),
            task_dir: self.task_dir.clone(),
            depth: self.depth,
            max_agent_depth: self.max_agent_depth,
            root_run_id: self.root_run_id.clone(),
            history_mode: self.history_mode.clone(),
            ui_context: self.ui_context.clone(),
            mode: self.mode.clone(),
            event_callback: self.event_callback.clone(),
        }
    }
}

impl ToolContext {
    pub fn is_cancelled(&self) -> bool {
        self.cancel_flag.load(Ordering::SeqCst)
    }

    pub fn duration_ms(&self) -> u64 {
        self.start_time.elapsed().as_millis() as u64
    }

    pub fn emit_output(&self, stream: &str, data: &str) {
        tracing::info!("emit_output: stream={}, data_len={}, has_callback={}", stream, data.len(), self.event_callback.is_some());
        {
            let mut buf = self.output_buffer.lock().unwrap();
            append_with_limit(&mut buf, data);
        }

        if let Some(callback) = &self.event_callback {
            tracing::info!("emit_output: calling callback with tool_context_id={}", self.id);
            callback(ToolContextEventType::OutputChunk, &serde_json::json!({
                "tool_context_id": self.id,
                "tool_call_id": self.tool_call_id,
                "run_id": self.run_id,
                "task_id": self.task_id,
                "agent_id": self.agent_id,
                "tool_name": self.tool_name,
                "stream": stream,
                "data": data,
            }));
        } else {
            tracing::warn!("emit_output: no callback set!");
        }
    }

    pub fn get_output(&self) -> String {
        self.output_buffer.lock().unwrap().clone()
    }

    pub fn emit_progress(&self, message: &str, percent: Option<u8>) {
        if let Some(callback) = &self.event_callback {
            callback(ToolContextEventType::Progress, &serde_json::json!({
                "tool_context_id": self.id,
                "message": message,
                "percent": percent,
            }));
        }
    }

    pub fn update_pid(&self, pid: u32) {
        let mut p = self.pid.lock().unwrap();
        *p = Some(pid);
    }

    pub fn complete(&self, result: serde_json::Value) {
        {
            let mut status = self.status.lock().unwrap();
            if *status != ToolCallStatus::Running {
                return;
            }
            *status = ToolCallStatus::Completed;
        }

        {
            let mut r = self.result.lock().unwrap();
            *r = Some(result.clone());
        }

        // If in async mode, emit tool_context_completed to trace.background.jsonl
        if self.switch_to_background_flag.load(Ordering::SeqCst) {
            let registry = crate::tool_context_registry::get_tool_context_registry();
            if let Some(reg) = registry {
                reg.handle_tool_completed(&Arc::new(self.clone()), &result);
            }
        }

        let output = self.get_output();
        let final_result = if !output.is_empty() {
            serde_json::json!({
                "output_buffer": output,
                "result": result,
                "duration_ms": self.duration_ms(),
            })
        } else {
            result
        };

        if let Some(callback) = &self.event_callback {
            callback(ToolContextEventType::Completed, &serde_json::json!({
                "tool_context_id": self.id,
                "run_id": self.run_id,
                "task_id": self.task_id,
                "agent_id": self.agent_id,
                "result": final_result,
                "duration_ms": self.duration_ms(),
            }));
        }
    }

    /// Mark as running in background - sets result but keeps status Running.
    /// Used for background tools to return result to agentic_loop while
    /// allowing ToolContextRegistry to continue tracking the tool.
    pub fn running_in_background(&self, info: serde_json::Value) {
        // Set result so agentic_loop can get it, but keep status as Running
        {
            let mut r = self.result.lock().unwrap();
            *r = Some(info.clone());
        }

        // Emit event for frontend
        if let Some(callback) = &self.event_callback {
            callback(ToolContextEventType::OutputChunk, &serde_json::json!({
                "tool_context_id": self.id,
                "run_id": self.run_id,
                "task_id": self.task_id,
                "agent_id": self.agent_id,
                "tool_name": self.tool_name,
                "stream": "status",
                "data": serde_json::to_string(&info).unwrap_or_default(),
            }));
        }
    }

    pub fn fail(&self, error: String) {
        {
            let mut status = self.status.lock().unwrap();
            if *status != ToolCallStatus::Running {
                return;
            }
            *status = ToolCallStatus::Failed;
        }

        {
            let mut e = self.error.lock().unwrap();
            *e = Some(error.clone());
        }

        // If in async mode, emit tool_context_failed to trace.background.jsonl
        if self.switch_to_background_flag.load(Ordering::SeqCst) {
            let registry = crate::tool_context_registry::get_tool_context_registry();
            if let Some(reg) = registry {
                reg.handle_tool_failed(&Arc::new(self.clone()), &error);
            }
        }

        let output = self.get_output();

        if let Some(callback) = &self.event_callback {
            callback(ToolContextEventType::Failed, &serde_json::json!({
                "tool_context_id": self.id,
                "run_id": self.run_id,
                "task_id": self.task_id,
                "agent_id": self.agent_id,
                "error": error,
                "output_buffer": output,
                "duration_ms": self.duration_ms(),
            }));
        }
    }

    /// Cancel this tool context - sends event (for background tools).
    pub fn cancel(&self) {
        self.cancel_internal(true);
    }

    /// Cancel this tool context without sending event (for foreground tools).
    /// agentic_loop will handle event emission.
    pub fn cancel_without_event(&self) {
        self.cancel_internal(false);
    }

    /// Internal cancel implementation.
    fn cancel_internal(&self, emit_event: bool) {
        {
            let mut status = self.status.lock().unwrap();
            if *status != ToolCallStatus::Running {
                return;
            }
            *status = ToolCallStatus::Cancelled;
        }

        self.cancel_flag.store(true, Ordering::SeqCst);

        // Call cancel_callback with pid (kill process)
        if let Some(callback) = &self.cancel_callback {
            let pid = self.pid.lock().unwrap();
            if let Some(p) = *pid {
                callback(p);
            }
        }

        // Only emit event for background tools
        if emit_event {
            let output = self.get_output();

            if let Some(callback) = &self.event_callback {
                callback(ToolContextEventType::Cancelled, &serde_json::json!({
                    "tool_context_id": self.id,
                    "run_id": self.run_id,
                    "task_id": self.task_id,
                    "agent_id": self.agent_id,
                    "output_buffer": output,
                    "duration_ms": self.duration_ms(),
                }));
            }
        }
    }

    pub fn resolve_path(&self, path: &str) -> PathBuf {
        if path.starts_with("workspace://") {
            self.workspace_root.join(path.trim_start_matches("workspace://"))
        } else if path.starts_with("task://") {
            self.task_dir.as_ref()
                .map(|d| d.join(path.trim_start_matches("task://")))
                .unwrap_or_else(|| self.workspace_root.join(path.trim_start_matches("task://")))
        } else if std::path::Path::new(path).is_absolute() {
            PathBuf::from(path)
        } else {
            self.task_dir.as_ref()
                .map(|d| d.join(path))
                .unwrap_or_else(|| self.workspace_root.join(path))
        }
    }

    /// Check if a file is an artifact (protected from overwrite).
    /// Returns the relative path if it's an artifact, None otherwise.
    pub fn check_artifact(&self, path: &str) -> Option<String> {
        // Need task_id to check artifacts
        let _task_id = self.task_id.as_ref()?;

        // Get the relative path
        let relative_path = if path.starts_with("workspace://") ||
                             path.starts_with("task://") ||
                             path.starts_with("run://") ||
                             std::path::Path::new(path).is_absolute() {
            // For absolute paths, check if it's within the task directory
            let resolved = self.resolve_path(path);
            if let Some(task_dir) = &self.task_dir {
                resolved.strip_prefix(task_dir).ok()?.to_string_lossy().to_string()
            } else {
                return None; // Not within task directory
            }
        } else {
            path.to_string()
        };

        // Check using the global artifact registry
        // This uses a blocking call to check the artifact status
        // For async context, we use try_read to avoid blocking
        let is_artifact = artifacttrace_workspace::ArtifactRegistry::new(
            self.task_dir.as_ref()?.clone()
        ).ok()?.is_artifact(&relative_path);

        if is_artifact {
            Some(relative_path)
        } else {
            None
        }
    }

    pub fn to_info(&self) -> ToolCallInfo {
        let pid = *self.pid.lock().unwrap();
        ToolCallInfo::background(
            self.tool_call_id.clone(),
            self.id.clone(),
            self.tool_name.clone(),
            self.run_id.clone(),
            self.task_id.clone().unwrap_or_default(),
            Some(self.agent_id.clone()),
            self.start_timestamp_ms,
            pid,
            self.command.clone(),
        )
    }
}

fn append_with_limit(buffer: &mut String, data: &str) {
    buffer.push_str(data);

    if buffer.len() > MAX_OUTPUT_BUFFER_SIZE {
        let head_size = MAX_OUTPUT_BUFFER_SIZE / 2;

        let mut head_end = head_size;
        while head_end < buffer.len() && !buffer.is_char_boundary(head_end) {
            head_end += 1;
        }

        let tail_start = buffer.len() - head_size;
        let mut tail_boundary = tail_start;
        while tail_boundary < buffer.len() && !buffer.is_char_boundary(tail_boundary) {
            tail_boundary += 1;
        }

        let truncated_size = buffer.len() - head_end - (buffer.len() - tail_boundary);
        let truncated_note = format!("\n\n... [truncated {} bytes] ...\n\n", truncated_size);

        *buffer = buffer[..head_end].to_string() + &truncated_note + &buffer[tail_boundary..];
    }
}

/// Stream output helper.
pub async fn stream_output<S>(stream: S, ctx: Arc<ToolContext>, stream_name: &'static str)
where S: tokio::io::AsyncRead + Unpin + Send {
    use tokio::io::{BufReader, AsyncReadExt};
    use tokio::time::{timeout, Duration, Instant};

    const CHUNK_SIZE: usize = 100;
    const FLUSH_INTERVAL_MS: u64 = 100;

    let mut reader = BufReader::new(stream);
    let mut chunk_buf = Vec::with_capacity(CHUNK_SIZE * 2);
    let mut byte_buf = [0u8; CHUNK_SIZE];
    let mut last_flush = Instant::now();

    let cancel_flag = ctx.cancel_flag.clone();

    loop {
        if cancel_flag.load(Ordering::SeqCst) {
            if !chunk_buf.is_empty() {
                ctx.emit_output(stream_name, &String::from_utf8_lossy(&chunk_buf));
            }
            break;
        }

        match timeout(Duration::from_millis(FLUSH_INTERVAL_MS), reader.read(&mut byte_buf)).await {
            Ok(Ok(0)) => {
                if !chunk_buf.is_empty() {
                    ctx.emit_output(stream_name, &String::from_utf8_lossy(&chunk_buf));
                }
                break;
            }
            Ok(Ok(n)) => {
                chunk_buf.extend_from_slice(&byte_buf[..n]);
                if chunk_buf.len() >= CHUNK_SIZE {
                    ctx.emit_output(stream_name, &String::from_utf8_lossy(&chunk_buf));
                    chunk_buf.clear();
                    last_flush = Instant::now();
                }
            }
            Ok(Err(e)) => {
                tracing::warn!("Error reading {}: {}", stream_name, e);
                if !chunk_buf.is_empty() {
                    ctx.emit_output(stream_name, &String::from_utf8_lossy(&chunk_buf));
                }
                break;
            }
            Err(_) => {
                if !chunk_buf.is_empty() && last_flush.elapsed() >= Duration::from_millis(FLUSH_INTERVAL_MS) {
                    ctx.emit_output(stream_name, &String::from_utf8_lossy(&chunk_buf));
                    chunk_buf.clear();
                    last_flush = Instant::now();
                }
            }
        }
    }
}