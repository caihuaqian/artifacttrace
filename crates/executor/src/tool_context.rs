//! Tool execution context.
//!
//! ToolContext is the unified context for tool execution.
//! - Foreground: created, executed, then dropped
//! - Background: created, registered to Registry, long-running

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use artifacttrace_core::{InjectionPlan, ToolCallInfo, ToolCallStatus};

/// Helper macro to handle poisoned Mutex locks.
/// When a thread panics while holding a lock, the lock becomes "poisoned".
/// This macro recovers the data anyway, since the data is still valid.
macro_rules! lock_unwrap {
    ($lock:expr) => {
        $lock.lock().unwrap_or_else(|e| e.into_inner())
    };
}

/// Head buffer size (first 32KB preserved)
const OUTPUT_HEAD_SIZE: usize = 32 * 1024;
/// Tail buffer size (latest 256KB, circular)
const OUTPUT_TAIL_SIZE: usize = 256 * 1024;

/// Maximum output buffer size (8KB for debugging)
pub const MAX_OUTPUT_BUFFER_SIZE: usize = 8 * 1024;

/// Tool context event callback type.
pub type ToolContextEventCallback =
    Box<dyn Fn(ToolContextEventType, &serde_json::Value) + Send + Sync>;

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

/// Process source type - distinguishes where the process came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProcessSourceType {
    /// Agent shell command execution
    Shell,
    /// MCP stdio server process
    McpStdio,
    /// Chrome browser debugging process
    Chrome,
    /// Other daemon process (e.g., Memory Gateway)
    Daemon,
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
    /// 输出缓冲：最开始的 4KB（固定，不更新）
    pub output_head: Mutex<String>,
    /// 输出缓冲：最新的 4KB（循环队列，存储原始字节）
    pub output_tail: Mutex<VecDeque<u8>>,
    /// 累计输出字节数（永不减少，用于判断截断和定位）
    pub total_output_bytes: Mutex<usize>,
    pub error: Mutex<Option<String>>,
    pub result: Mutex<Option<serde_json::Value>>,
    /// File refs are mutex-protected because tools execute in spawned tasks.
    #[doc(hidden)]
    pub input_file_refs: Mutex<Vec<String>>,
    #[doc(hidden)]
    pub output_file_refs: Mutex<Vec<String>>,
    #[doc(hidden)]
    pub modified_file_refs: Mutex<Vec<String>>,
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
    pub injection_plan: Option<Arc<InjectionPlan>>,

    // === 事件 ===
    pub event_callback: Option<Arc<ToolContextEventCallback>>,

    // === 进程分类 ===
    /// 是否为常驻服务（persistent service）
    pub persistent: bool,
    /// 常驻服务名称（可选）
    pub persistent_name: Option<String>,
    /// 进程来源类型
    pub source_type: ProcessSourceType,
}

impl Clone for ToolContext {
    fn clone(&self) -> Self {
        Self {
            id: self.id.clone(),
            tool_call_id: self.tool_call_id.clone(),
            tool_name: self.tool_name.clone(),
            status: Mutex::new(*lock_unwrap!(self.status)),
            start_time: self.start_time,
            start_timestamp_ms: self.start_timestamp_ms,
            cancel_flag: Arc::clone(&self.cancel_flag),
            switch_to_background_flag: Arc::clone(&self.switch_to_background_flag),
            cancel_callback: self.cancel_callback.clone(),
            pid: Mutex::new(*lock_unwrap!(self.pid)),
            output_head: Mutex::new(lock_unwrap!(self.output_head).clone()),
            output_tail: Mutex::new(lock_unwrap!(self.output_tail).clone()),
            total_output_bytes: Mutex::new(*lock_unwrap!(self.total_output_bytes)),
            error: Mutex::new(lock_unwrap!(self.error).clone()),
            result: Mutex::new(lock_unwrap!(self.result).clone()),
            input_file_refs: Mutex::new(lock_unwrap!(self.input_file_refs).clone()),
            output_file_refs: Mutex::new(lock_unwrap!(self.output_file_refs).clone()),
            modified_file_refs: Mutex::new(lock_unwrap!(self.modified_file_refs).clone()),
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
            injection_plan: self.injection_plan.clone(),
            event_callback: self.event_callback.clone(),
            persistent: self.persistent,
            persistent_name: self.persistent_name.clone(),
            source_type: self.source_type,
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
        // 累加总输出字节数
        {
            let mut total = self
                .total_output_bytes
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            *total += data.len();
        }

        // 写入 head（如果还没满）
        {
            let mut head = self.output_head.lock().unwrap_or_else(|e| e.into_inner());
            if head.len() < OUTPUT_HEAD_SIZE {
                let remaining = OUTPUT_HEAD_SIZE - head.len();
                let to_write = data.len().min(remaining);
                let safe = data.floor_char_boundary(to_write);
                head.push_str(&data[..safe]);
            }
        }

        // 写入 tail（循环队列，始终写入字节）
        {
            let mut tail = self.output_tail.lock().unwrap_or_else(|e| e.into_inner());
            for b in data.bytes() {
                if tail.len() >= OUTPUT_TAIL_SIZE {
                    tail.pop_front(); // 移除最老的字节
                }
                tail.push_back(b);
            }
        }

        if let Some(callback) = &self.event_callback {
            callback(
                ToolContextEventType::OutputChunk,
                &serde_json::json!({
                    "tool_context_id": self.id,
                    "tool_call_id": self.tool_call_id,
                    "run_id": self.run_id,
                    "task_id": self.task_id,
                    "agent_id": self.agent_id,
                    "tool_name": self.tool_name,
                    "stream": stream,
                    "data": data,
                }),
            );
        }
    }

    /// Emit raw bytes output (for PTY ANSI data)
    /// Stores raw ANSI data in output buffers (lossy UTF-8 conversion for ANSI escape codes)
    pub fn emit_output_raw(&self, stream: &str, data: &[u8]) {
        // 累加总输出字节数
        {
            let mut total = self
                .total_output_bytes
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            *total += data.len();
        }

        // Convert bytes to string using lossy UTF-8 (ANSI escape codes are ASCII-compatible)
        let ansi_string = String::from_utf8_lossy(data).to_string();

        // 写入 head（如果还没满）
        {
            let mut head = self.output_head.lock().unwrap_or_else(|e| e.into_inner());
            if head.len() < OUTPUT_HEAD_SIZE {
                let remaining = OUTPUT_HEAD_SIZE - head.len();
                let to_write = ansi_string.len().min(remaining);
                let safe = ansi_string.floor_char_boundary(to_write);
                head.push_str(&ansi_string[..safe]);
            }
        }

        // 写入 tail（循环队列，直接存字节）
        {
            let mut tail = self.output_tail.lock().unwrap_or_else(|e| e.into_inner());
            for b in data.iter() {
                if tail.len() >= OUTPUT_TAIL_SIZE {
                    tail.pop_front();
                }
                tail.push_back(*b);
            }
        }

        if let Some(callback) = &self.event_callback {
            callback(
                ToolContextEventType::OutputChunk,
                &serde_json::json!({
                    "tool_context_id": self.id,
                    "tool_call_id": self.tool_call_id,
                    "run_id": self.run_id,
                    "task_id": self.task_id,
                    "agent_id": self.agent_id,
                    "tool_name": self.tool_name,
                    "stream": stream,
                    "data": ansi_string,
                }),
            );
        }
    }

    /// 获取输出（返回 tail 内容，用于 pty_history）
    pub fn get_output(&self) -> String {
        let bytes: Vec<u8> = lock_unwrap!(self.output_tail).iter().copied().collect();
        String::from_utf8_lossy(&bytes).to_string()
    }

    /// 获取输出（返回 tail 内容）
    pub fn get_output_tail(&self) -> String {
        let bytes: Vec<u8> = lock_unwrap!(self.output_tail).iter().copied().collect();
        String::from_utf8_lossy(&bytes).to_string()
    }

    /// 从指定 offset 获取增量输出
    /// - offset < OUTPUT_HEAD_SIZE: 从 head 取增量
    /// - offset >= OUTPUT_HEAD_SIZE: 从 tail 取（tail 存的是 [total - OUTPUT_TAIL_SIZE, total] 范围）
    pub fn get_output_from(&self, offset: usize) -> Option<String> {
        let total = *lock_unwrap!(self.total_output_bytes);

        if offset >= total {
            return None; // 没有新内容
        }

        if offset < OUTPUT_HEAD_SIZE {
            // 从 head 取
            let head = lock_unwrap!(self.output_head);
            if offset < head.len() {
                let off = head.ceil_char_boundary(offset);
                return Some(head[off..].to_string());
            }
            // head 已满，继续从 tail 取剩余部分
        }

        // 从 tail 取
        // tail 存的是 [total - OUTPUT_TAIL_SIZE, total] 范围的数据
        let tail = lock_unwrap!(self.output_tail);
        let tail_start = if total > OUTPUT_TAIL_SIZE {
            total - OUTPUT_TAIL_SIZE
        } else {
            0
        };

        if offset < tail_start {
            // offset 在 tail 之前（数据已被覆盖），返回全部 tail
            let bytes: Vec<u8> = tail.iter().copied().collect();
            return Some(String::from_utf8_lossy(&bytes).to_string());
        }

        // offset 在 tail 范围内
        let tail_offset = offset - tail_start;
        if tail_offset >= tail.len() {
            return None;
        }

        let bytes: Vec<u8> = tail.iter().skip(tail_offset).copied().collect();
        Some(String::from_utf8_lossy(&bytes).to_string())
    }

    /// 获取 head 长度
    pub fn get_head_len(&self) -> usize {
        lock_unwrap!(self.output_head).len()
    }

    /// 获取 tail 长度
    pub fn get_tail_len(&self) -> usize {
        lock_unwrap!(self.output_tail).len()
    }

    pub fn emit_progress(&self, message: &str, percent: Option<u8>) {
        if let Some(callback) = &self.event_callback {
            callback(
                ToolContextEventType::Progress,
                &serde_json::json!({
                    "tool_context_id": self.id,
                    "message": message,
                    "percent": percent,
                }),
            );
        }
    }

    pub fn update_pid(&self, pid: u32) {
        let mut p = lock_unwrap!(self.pid);
        *p = Some(pid);
    }

    fn record_file_ref(refs: &Mutex<Vec<String>>, path: impl Into<String>) {
        let path = path.into();
        let mut refs = lock_unwrap!(refs);
        if !refs.contains(&path) {
            refs.push(path);
        }
    }

    /// Record an input file used by this tool call, preserving first-seen order.
    pub fn record_input_file_ref(&self, path: impl Into<String>) {
        Self::record_file_ref(&self.input_file_refs, path);
    }

    /// Record a file created by this tool call, preserving first-seen order.
    pub fn record_output_file_ref(&self, path: impl Into<String>) {
        Self::record_file_ref(&self.output_file_refs, path);
    }

    /// Record a file modified by this tool call, preserving first-seen order.
    pub fn record_modified_file_ref(&self, path: impl Into<String>) {
        Self::record_file_ref(&self.modified_file_refs, path);
    }

    /// Return a snapshot of files used as input by this tool call.
    pub fn input_file_refs(&self) -> Vec<String> {
        lock_unwrap!(self.input_file_refs).clone()
    }

    /// Return a snapshot of files created by this tool call.
    pub fn output_file_refs(&self) -> Vec<String> {
        lock_unwrap!(self.output_file_refs).clone()
    }

    /// Return a snapshot of files modified by this tool call.
    pub fn modified_file_refs(&self) -> Vec<String> {
        lock_unwrap!(self.modified_file_refs).clone()
    }

    pub fn complete(&self, result: serde_json::Value) {
        {
            let mut status = lock_unwrap!(self.status);
            if *status != ToolCallStatus::Running {
                return;
            }
            *status = ToolCallStatus::Completed;
        }

        {
            let mut r = lock_unwrap!(self.result);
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
            callback(
                ToolContextEventType::Completed,
                &serde_json::json!({
                    "tool_context_id": self.id,
                    "run_id": self.run_id,
                    "task_id": self.task_id,
                    "agent_id": self.agent_id,
                    "result": final_result,
                    "duration_ms": self.duration_ms(),
                }),
            );
        }
    }

    /// Mark as running in background - sets result but keeps status Running.
    /// Used for background tools to return result to agentic_loop while
    /// allowing ToolContextRegistry to continue tracking the tool.
    pub fn running_in_background(&self, info: serde_json::Value) {
        // Set result so agentic_loop can get it, but keep status as Running
        {
            let mut r = lock_unwrap!(self.result);
            *r = Some(info.clone());
        }

        // Emit event for frontend
        if let Some(callback) = &self.event_callback {
            callback(
                ToolContextEventType::OutputChunk,
                &serde_json::json!({
                    "tool_context_id": self.id,
                    "run_id": self.run_id,
                    "task_id": self.task_id,
                    "agent_id": self.agent_id,
                    "tool_name": self.tool_name,
                    "stream": "status",
                    "data": serde_json::to_string(&info).unwrap_or_default(),
                }),
            );
        }
    }

    pub fn fail(&self, error: String) {
        {
            let mut status = lock_unwrap!(self.status);
            if *status != ToolCallStatus::Running {
                return;
            }
            *status = ToolCallStatus::Failed;
        }

        {
            let mut e = lock_unwrap!(self.error);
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
            callback(
                ToolContextEventType::Failed,
                &serde_json::json!({
                    "tool_context_id": self.id,
                    "run_id": self.run_id,
                    "task_id": self.task_id,
                    "agent_id": self.agent_id,
                    "error": error,
                    "output_buffer": output,
                    "duration_ms": self.duration_ms(),
                }),
            );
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
        tracing::info!(
            "cancel_internal called for tool_context_id={}, emit_event={}",
            self.id,
            emit_event
        );
        {
            let mut status = lock_unwrap!(self.status);
            if *status != ToolCallStatus::Running {
                tracing::info!(
                    "Tool context {} already not running (status={:?})",
                    self.id,
                    *status
                );
                return;
            }
            *status = ToolCallStatus::Cancelled;
            tracing::info!("Tool context {} status set to Cancelled", self.id);
        }

        self.cancel_flag.store(true, Ordering::SeqCst);
        tracing::info!("Tool context {} cancel_flag set to true", self.id);

        // Call cancel_callback with pid (kill process)
        if let Some(callback) = &self.cancel_callback {
            let pid = lock_unwrap!(self.pid);
            if let Some(p) = *pid {
                tracing::info!(
                    "Tool context {} calling cancel_callback with pid={}",
                    self.id,
                    p
                );
                callback(p);
            } else {
                tracing::info!("Tool context {} has cancel_callback but no pid", self.id);
            }
        } else {
            tracing::info!("Tool context {} has no cancel_callback", self.id);
        }

        // Only emit event for background tools
        if emit_event {
            let output = self.get_output();

            if let Some(callback) = &self.event_callback {
                callback(
                    ToolContextEventType::Cancelled,
                    &serde_json::json!({
                        "tool_context_id": self.id,
                        "run_id": self.run_id,
                        "task_id": self.task_id,
                        "agent_id": self.agent_id,
                        "output_buffer": output,
                        "duration_ms": self.duration_ms(),
                    }),
                );
            }
        }
    }

    pub fn resolve_path(&self, path: &str) -> PathBuf {
        if path.starts_with("workspace://") {
            self.workspace_root
                .join(path.trim_start_matches("workspace://"))
        } else if path.starts_with("task://") {
            self.task_dir
                .as_ref()
                .map(|d| d.join(path.trim_start_matches("task://")))
                .unwrap_or_else(|| self.workspace_root.join(path.trim_start_matches("task://")))
        } else if std::path::Path::new(path).is_absolute() {
            PathBuf::from(path)
        } else {
            self.task_dir
                .as_ref()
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
        let relative_path = if path.starts_with("workspace://")
            || path.starts_with("task://")
            || path.starts_with("run://")
            || std::path::Path::new(path).is_absolute()
        {
            // For absolute paths, check if it's within the task directory
            let resolved = self.resolve_path(path);
            if let Some(task_dir) = &self.task_dir {
                resolved
                    .strip_prefix(task_dir)
                    .ok()?
                    .to_string_lossy()
                    .to_string()
            } else {
                return None; // Not within task directory
            }
        } else {
            path.to_string()
        };

        // Check using the global artifact registry
        // This uses a blocking call to check the artifact status
        // For async context, we use try_read to avoid blocking
        let is_artifact =
            artifacttrace_workspace::ArtifactRegistry::new(self.task_dir.as_ref()?.clone())
                .ok()?
                .is_artifact(&relative_path);

        if is_artifact {
            Some(relative_path)
        } else {
            None
        }
    }

    /// Create a ToolContext for MCP stdio server (no PTY, just tracking).
    /// This is a "lightweight" context that doesn't manage stdin/stdout.
    /// The StdioTransport handles JSON-RPC communication directly.
    pub fn new_for_mcp_stdio(
        server_name: &str,
        pid: Option<u32>,
        command: &str,
        args: Vec<String>,
        workspace_root: Option<PathBuf>,
    ) -> Self {
        use std::time::SystemTime;

        Self {
            id: format!("mcp_stdio_{}", uuid::Uuid::new_v4()),
            tool_call_id: format!("mcp_{}", server_name),
            tool_name: format!("mcp_server_{}", server_name),
            status: Mutex::new(ToolCallStatus::Running),
            start_time: Instant::now(),
            start_timestamp_ms: SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_millis() as u64,
            cancel_flag: Arc::new(AtomicBool::new(false)),
            switch_to_background_flag: Arc::new(AtomicBool::new(false)),
            cancel_callback: None, // MCP shutdown is handled by StdioTransport
            pid: Mutex::new(pid),
            output_head: Mutex::new(String::new()),
            output_tail: Mutex::new(VecDeque::new()),
            total_output_bytes: Mutex::new(0),
            error: Mutex::new(None),
            result: Mutex::new(None),
            input_file_refs: Mutex::new(Vec::new()),
            output_file_refs: Mutex::new(Vec::new()),
            modified_file_refs: Mutex::new(Vec::new()),
            command: Some(command.to_string()),
            arguments: Some(serde_json::json!(args)),
            permit: None,
            run_id: "_builtin_".to_string(),
            agent_id: "_system_".to_string(),
            task_id: None,
            workspace_root: workspace_root.unwrap_or_default(),
            task_dir: None,
            depth: 0,
            max_agent_depth: 0,
            root_run_id: None,
            history_mode: None,
            ui_context: None,
            mode: None,
            injection_plan: None,
            event_callback: None, // MCP doesn't need event callback
            persistent: true,
            persistent_name: Some(server_name.to_string()), // 直接用 server_name，与 persistent_services.json 一致
            source_type: ProcessSourceType::McpStdio,
        }
    }

    /// Create a ToolContext for Chrome browser (CDP debugging).
    /// Chrome is managed via Chrome DevTools Protocol, not PTY.
    pub fn new_for_chrome(port: u16, pid: Option<u32>, workspace_root: Option<PathBuf>) -> Self {
        use std::time::SystemTime;

        Self {
            id: format!("chrome_{}", uuid::Uuid::new_v4()),
            tool_call_id: format!("chrome_debug_{}", port),
            tool_name: format!("Chrome (port {})", port),
            status: Mutex::new(ToolCallStatus::Running),
            start_time: Instant::now(),
            start_timestamp_ms: SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_millis() as u64,
            cancel_flag: Arc::new(AtomicBool::new(false)),
            switch_to_background_flag: Arc::new(AtomicBool::new(false)),
            cancel_callback: None,
            pid: Mutex::new(pid),
            output_head: Mutex::new(String::new()),
            output_tail: Mutex::new(VecDeque::new()),
            total_output_bytes: Mutex::new(0),
            error: Mutex::new(None),
            result: Mutex::new(None),
            input_file_refs: Mutex::new(Vec::new()),
            output_file_refs: Mutex::new(Vec::new()),
            modified_file_refs: Mutex::new(Vec::new()),
            command: Some(format!("chrome --remote-debugging-port={}", port)),
            arguments: Some(serde_json::json!({"port": port})),
            permit: None,
            run_id: "_builtin_".to_string(),
            agent_id: "_system_".to_string(),
            task_id: None,
            workspace_root: workspace_root.unwrap_or_default(),
            task_dir: None,
            depth: 0,
            max_agent_depth: 0,
            root_run_id: None,
            history_mode: None,
            ui_context: None,
            mode: None,
            injection_plan: None,
            event_callback: None,
            persistent: true,
            persistent_name: Some("chrome_browser".to_string()),
            source_type: ProcessSourceType::Chrome,
        }
    }

    #[cfg(test)]
    pub(crate) fn new_for_test(workspace_root: PathBuf) -> Self {
        use std::time::SystemTime;

        Self {
            id: "test_context".to_string(),
            tool_call_id: "test_tool_call".to_string(),
            tool_name: "test_tool".to_string(),
            status: Mutex::new(ToolCallStatus::Running),
            start_time: Instant::now(),
            start_timestamp_ms: SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_millis() as u64,
            cancel_flag: Arc::new(AtomicBool::new(false)),
            switch_to_background_flag: Arc::new(AtomicBool::new(false)),
            cancel_callback: None,
            pid: Mutex::new(None),
            output_head: Mutex::new(String::new()),
            output_tail: Mutex::new(VecDeque::new()),
            total_output_bytes: Mutex::new(0),
            error: Mutex::new(None),
            result: Mutex::new(None),
            input_file_refs: Mutex::new(Vec::new()),
            output_file_refs: Mutex::new(Vec::new()),
            modified_file_refs: Mutex::new(Vec::new()),
            command: None,
            arguments: None,
            permit: None,
            run_id: "test_run".to_string(),
            agent_id: "test_agent".to_string(),
            task_id: None,
            workspace_root,
            task_dir: None,
            depth: 0,
            max_agent_depth: 4,
            root_run_id: None,
            history_mode: None,
            ui_context: None,
            mode: None,
            injection_plan: None,
            event_callback: None,
            persistent: false,
            persistent_name: None,
            source_type: ProcessSourceType::Shell,
        }
    }

    pub fn to_info(&self) -> ToolCallInfo {
        let pid = *lock_unwrap!(self.pid);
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

/// Base64 encode raw bytes (for PTY output)
fn base64_encode(data: &[u8]) -> String {
    use base64::{engine::general_purpose::STANDARD, Engine as _};
    STANDARD.encode(data)
}

fn append_with_limit(buffer: &mut String, data: &str) {
    buffer.push_str(data);

    if buffer.len() > MAX_OUTPUT_BUFFER_SIZE {
        let head_size = MAX_OUTPUT_BUFFER_SIZE / 2;

        let head_end = buffer.ceil_char_boundary(head_size);
        let tail_boundary = buffer.ceil_char_boundary(buffer.len() - head_size);

        let truncated_size = buffer.len() - head_end - (buffer.len() - tail_boundary);
        let truncated_note = format!("\n\n... [truncated {} bytes] ...\n\n", truncated_size);

        *buffer = buffer[..head_end].to_string() + &truncated_note + &buffer[tail_boundary..];
    }
}

/// Stream output helper.
pub async fn stream_output<S>(stream: S, ctx: Arc<ToolContext>, stream_name: &'static str)
where
    S: tokio::io::AsyncRead + Unpin + Send,
{
    use tokio::io::{AsyncReadExt, BufReader};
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

        match timeout(
            Duration::from_millis(FLUSH_INTERVAL_MS),
            reader.read(&mut byte_buf),
        )
        .await
        {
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
                if !chunk_buf.is_empty()
                    && last_flush.elapsed() >= Duration::from_millis(FLUSH_INTERVAL_MS)
                {
                    ctx.emit_output(stream_name, &String::from_utf8_lossy(&chunk_buf));
                    chunk_buf.clear();
                    last_flush = Instant::now();
                }
            }
        }
    }
}
