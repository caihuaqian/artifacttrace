//! Shell command execution tool (V3).
//!
//! V3: Dynamic execution mode with BackgroundTool support.
//! - Background: Known long commands - use BackgroundTool immediately
//! - Observe: Unknown commands - wait 1500ms, then use BackgroundTool if still running
//!
//! Key: When observe timeout, tool returns immediately with background_tool_id,
//! while process continues in background, emitting events via BackgroundToolRegistry.

use std::time::Instant;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use tokio::io::{AsyncBufReadExt, BufReader as AsyncBufReader};

use crate::runner::tool::{Tool, ToolError, ToolOutput, require_str, optional_str};
use crate::runner::RunnerContext;
use crate::runner::background_tool::{get_background_tool_registry, stream_output};

/// Maximum output size (64KB)
const MAX_OUTPUT_SIZE: usize = 64 * 1024;

/// Maximum timeout for long-running commands (24 hours)
const MAX_LONG_TIMEOUT_SECS: u64 = 24 * 3600;

/// Default timeout for short commands
const DEFAULT_TIMEOUT_SECS: u64 = 30;

/// Long-running command keywords (直接切为 Background，不等待)
const LONG_COMMAND_KEYWORDS: [&str; 19] = [
    // 下载/安装
    "git clone",
    "npm install",
    "yarn install",
    "pnpm install",
    "brew install",
    "pip install",
    "pip3 install",
    "cargo install",
    // 编译/构建
    "cargo build",
    "cargo test",
    "make",
    "docker build",
    "npm run build",
    "pnpm build",
    // 服务器/守护进程
    "npm start",
    "pnpm start",
    "docker run",
    "docker compose up",
    "pytest",
];

/// Tool for executing shell commands.
pub struct ShellTool {
    /// Current running process PID (for killing on cancel)
    current_pid: Arc<Mutex<Option<u32>>>,
}

impl ShellTool {
    pub fn new() -> Self {
        Self {
            current_pid: Arc::new(Mutex::new(None)),
        }
    }

    /// Classify shell command execution mode (V3)
    fn classify_command(command: &str) -> ShellExecutionMode {
        // 如果命令包含 `&` 后台符号，shell 命令本身会立即返回
        // 例如: `pnpm dev > log.txt 2>&1 &` 会快速返回
        // 这种情况用 Observe 模式，等 1500ms 确认是否真的结束了
        if command.trim().ends_with('&') || command.contains(" & ") {
            return ShellExecutionMode::Observe { timeout_ms: 1500 };
        }

        // Check for long-running keywords -> Background
        for kw in LONG_COMMAND_KEYWORDS {
            if command.contains(kw) {
                return ShellExecutionMode::Background;
            }
        }
        // Default: Observe mode with 1500ms window
        ShellExecutionMode::Observe { timeout_ms: 1500 }
    }

    /// Kill the current process
    #[cfg(unix)]
    fn kill_current_process(&self) {
        let pid_guard = self.current_pid.lock().unwrap();
        if let Some(pid) = *pid_guard {
            tracing::info!("Killing shell process with PID {}", pid);
            // Use kill command to terminate the process group
            // This kills the shell and all its child processes
            std::process::Command::new("kill")
                .arg("-TERM")
                .arg("-".to_string() + &pid.to_string())  // Kill process group
                .spawn()
                .ok();
        }
    }

    /// Kill the current process (Windows - simple kill)
    #[cfg(windows)]
    fn kill_current_process(&self) {
        // On Windows, we rely on tokio's child.kill() which handles process termination
        tracing::info!("Requesting shell process termination");
    }
}

impl Default for ShellTool {
    fn default() -> Self {
        Self::new()
    }
}

/// Shell execution mode (V2)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ShellExecutionMode {
    /// Background execution - known long commands, stream immediately
    Background,
    /// Observe mode - uncertain, wait then switch to streaming if needed
    Observe {
        /// Observation window in milliseconds
        timeout_ms: u32,
    },
}

impl Default for ShellExecutionMode {
    fn default() -> Self {
        ShellExecutionMode::Observe { timeout_ms: 1500 }
    }
}

#[async_trait]
impl Tool for ShellTool {
    fn name(&self) -> &str {
        "shell"
    }

    fn description(&self) -> &str {
        "Execute a shell command.\n\
         \n\
         **Important limitations:**\n\
         - Any command that runs longer than a few seconds will be **automatically backgrounded**\n\
         - You **will not receive the output synchronously** — it comes later via separate notification\n\
         - This includes: `sleep`, `tail -f`, development servers, `&` background processes, or any long-running pipelines\n\
         \n\
         **Use for:**\n\
         - Build/test/install (`npm run build`, `pytest`, `cargo check`)\n\
         - Quick one-shot commands (`git status`, `date`, `echo`)\n\
         - Commands that complete within ~2 seconds\n\
         \n\
         **Do NOT use for:**\n\
         - Waiting with `sleep N && check_something` → entire pipeline gets backgrounded\n\
         - Real-time monitoring (`tail -f`, `watch`)\n\
         \n\
         **Recommended pattern:**\n\
         1. Start service in background: `pnpm start > log.txt 2>&1 &`\n\
         2. Read results from file: `cat log.txt` (separate call)\n\
         3. Check port: `lsof -i :3000` (separate call)"
    }

    fn parameters_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "command": {
                    "type": "string",
                    "description": "The shell command to execute"
                },
                "timeout": {
                    "type": "integer",
                    "description": "Optional completion timeout in seconds. Usually leave unset and let the runtime choose a suitable default. Do not set this manually for install, download, clone, build, or other long-running commands unless a specific limit is required."
                },
                "cwd": {
                    "type": "string",
                    "description": "Working directory for the command (optional)"
                }
            },
            "required": ["command"]
        })
    }

    fn execution_timeout(&self) -> std::time::Duration {
        std::time::Duration::from_secs(MAX_LONG_TIMEOUT_SECS)
    }

    fn cancel(&self) {
        self.kill_current_process();
    }

    async fn execute(
        &self,
        params: serde_json::Value,
        ctx: &RunnerContext,
    ) -> Result<ToolOutput, ToolError> {
        let start = Instant::now();

        let command = require_str(&params, "command")?;

        // Classify command mode
        let mode = Self::classify_command(command);

        // Determine timeout: Background uses max, Observe starts with default but may extend
        let default_timeout = match mode {
            ShellExecutionMode::Background => MAX_LONG_TIMEOUT_SECS,
            ShellExecutionMode::Observe { .. } => DEFAULT_TIMEOUT_SECS,
        };

        let timeout_secs = optional_str(&params, "timeout")
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(default_timeout)
            .min(MAX_LONG_TIMEOUT_SECS);

        let working_dir = if let Some(cwd) = optional_str(&params, "cwd") {
            ctx.resolve_path(cwd)
        } else {
            ctx.task_dir.clone().unwrap_or_else(|| ctx.workspace_root.clone())
        };

        tracing::info!(command, cwd = %working_dir.display(), timeout = timeout_secs, mode = ?mode, "Executing shell command (V2)");

        match mode {
            ShellExecutionMode::Background => {
                // Known long command: acquire slot, stream immediately
                Self::execute_background(command, &working_dir, timeout_secs, ctx, &self.current_pid, start).await
            }
            ShellExecutionMode::Observe { timeout_ms } => {
                // Unknown: observe window, then switch to streaming if needed
                Self::execute_with_observe(command, &working_dir, timeout_secs, timeout_ms, ctx, &self.current_pid, start).await
            }
        }
    }
}

impl ShellTool {
    /// Execute as Background mode - known long command, use BackgroundTool immediately.
    async fn execute_background(
        command: &str,
        working_dir: &std::path::Path,
        timeout_secs: u64,
        ctx: &RunnerContext,
        current_pid: &Arc<Mutex<Option<u32>>>,
        start: Instant,
    ) -> Result<ToolOutput, ToolError> {
        // Spawn process
        #[cfg(unix)]
        let mut child = tokio::process::Command::new("sh")
            .arg("-c")
            .arg(command)
            .current_dir(working_dir)
            .process_group(0)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .map_err(|e| ToolError::ExecutionFailed(format!("Failed to spawn command: {}", e)))?;

        #[cfg(windows)]
        let mut child = tokio::process::Command::new("cmd")
            .args(["/C", command])
            .current_dir(working_dir)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .map_err(|e| ToolError::ExecutionFailed(format!("Failed to spawn command: {}", e)))?;

        // Store PID
        let pid = child.id();
        if let Some(pid) = pid {
            let mut pid_guard = current_pid.lock().unwrap();
            *pid_guard = Some(pid);
        }

        // Clear PID (BackgroundTool will manage it)
        {
            let mut pid_guard = current_pid.lock().unwrap();
            *pid_guard = None;
        }

        // Try to register with BackgroundToolRegistry
        let registry = get_background_tool_registry();
        if registry.is_none() {
            tracing::warn!("BackgroundToolRegistry not initialized, falling back to in-place streaming");
            return Self::execute_with_streaming(command, working_dir, timeout_secs, ctx, current_pid, start, true).await;
        }

        let registry = registry.unwrap();

        // Register background tool (will wait in queue if limit reached)
        let tool_call_id = ctx.tool_call_id.clone().unwrap_or_default();
        let task_id = ctx.task_id.clone().unwrap_or_default();
        let arguments = serde_json::json!({
            "command": command,
            "timeout": timeout_secs,
            "cwd": working_dir.to_string_lossy(),
        });
        let bg_tool = registry.register(
            &tool_call_id,
            "shell",
            &ctx.run_id,
            &task_id,
            &ctx.agent_id,
            pid,
            &arguments,
        ).await.expect("register should always succeed with semaphore");

        let background_tool_id = {
            let bg = bg_tool.read().await;
            bg.id.clone()
        };

        // Spawn background streaming task
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let cancel_flag = {
            let bg = bg_tool.read().await;
            bg.cancel_flag.clone()
        };

        let timeout_dur = std::time::Duration::from_secs(timeout_secs);

        tokio::spawn(Self::run_background_streaming(
            bg_tool.clone(),
            child,
            stdout,
            stderr,
            cancel_flag,
            command.to_string(),
            timeout_dur,
            start,
        ));

        // Return immediately with background_tool_id
        let duration = start.elapsed();
        Ok(ToolOutput::success(
            serde_json::json!({
                "command": command,
                "status": "running_in_background",
                "background_tool_id": background_tool_id,
                "message": "Command is running in background. Use tools.cancel to stop.",
                "duration_ms": duration.as_millis(),
            }),
            duration,
        ))
    }

    /// Execute with Observe mode - wait for window, then switch to BackgroundTool if needed.
    async fn execute_with_observe(
        command: &str,
        working_dir: &std::path::Path,
        timeout_secs: u64,
        observe_ms: u32,
        ctx: &RunnerContext,
        current_pid: &Arc<Mutex<Option<u32>>>,
        start: Instant,
    ) -> Result<ToolOutput, ToolError> {
        // Spawn process first
        #[cfg(unix)]
        let mut child = tokio::process::Command::new("sh")
            .arg("-c")
            .arg(command)
            .current_dir(working_dir)
            .process_group(0)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .map_err(|e| ToolError::ExecutionFailed(format!("Failed to spawn command: {}", e)))?;

        #[cfg(windows)]
        let mut child = tokio::process::Command::new("cmd")
            .args(["/C", command])
            .current_dir(working_dir)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .map_err(|e| ToolError::ExecutionFailed(format!("Failed to spawn command: {}", e)))?;

        // Store PID
        let pid = child.id();
        if let Some(pid) = pid {
            let mut pid_guard = current_pid.lock().unwrap();
            *pid_guard = Some(pid);
        }

        let observe_dur = std::time::Duration::from_millis(observe_ms as u64);
        let timeout_dur = std::time::Duration::from_secs(timeout_secs);

        // Observation window: wait for completion or timeout
        let observe_result = tokio::time::timeout(observe_dur, child.wait()).await;

        match observe_result {
            Ok(Ok(status)) => {
                // Completed within window - fast command
                tracing::debug!("Command completed within observe window ({}ms)", observe_ms);

                // Clear PID
                {
                    let mut pid_guard = current_pid.lock().unwrap();
                    *pid_guard = None;
                }

                // Collect remaining output (process already finished)
                let stdout_content = Self::collect_output(child.stdout.take()).await;
                let stderr_content = Self::collect_output(child.stderr.take()).await;

                let duration = start.elapsed();
                return Ok(Self::build_result(command, status, stdout_content, stderr_content, duration));
            }
            Ok(Err(e)) => {
                // Process error
                {
                    let mut pid_guard = current_pid.lock().unwrap();
                    *pid_guard = None;
                }
                return Err(ToolError::ExecutionFailed(format!("Failed to wait for command: {}", e)));
            }
            Err(_) => {
                // Observe timeout - command still running, switch to BackgroundTool
                tracing::info!("Observe window exceeded ({}ms), switching to BackgroundTool mode", observe_ms);

                // Clear PID from local tracker (BackgroundTool will manage it)
                {
                    let mut pid_guard = current_pid.lock().unwrap();
                    *pid_guard = None;
                }

                // Try to register with BackgroundToolRegistry
                let registry = get_background_tool_registry();
                if registry.is_none() {
                    // Registry not initialized - fallback to in-place streaming
                    tracing::warn!("BackgroundToolRegistry not initialized, falling back to in-place streaming");
                    return Self::execute_with_streaming(command, working_dir, timeout_secs, ctx, current_pid, start, true).await;
                }

                let registry = registry.unwrap();

                // Register background tool (will wait in queue if limit reached)
                let tool_call_id = ctx.tool_call_id.clone().unwrap_or_default();
                let task_id = ctx.task_id.clone().unwrap_or_default();
                let arguments = serde_json::json!({
                    "command": command,
                    "timeout": timeout_secs,
                    "cwd": working_dir.to_string_lossy(),
                });
                let bg_tool = registry.register(
                    &tool_call_id,
                    "shell",
                    &ctx.run_id,
                    &task_id,
                    &ctx.agent_id,
                    pid,
                    &arguments,
                ).await.expect("register should always succeed with semaphore");

                let background_tool_id = {
                    let bg = bg_tool.read().await;
                    bg.id.clone()
                };

                // Spawn background streaming task
                let stdout = child.stdout.take();
                let stderr = child.stderr.take();
                let cancel_flag = {
                    let bg = bg_tool.read().await;
                    bg.cancel_flag.clone()
                };

                tokio::spawn(Self::run_background_streaming(
                    bg_tool.clone(),
                    child,
                    stdout,
                    stderr,
                    cancel_flag,
                    command.to_string(),
                    timeout_dur - observe_dur,
                    start,
                ));

                // Return immediately with background_tool_id
                let duration = start.elapsed();
                Ok(ToolOutput::success(
                    serde_json::json!({
                        "command": command,
                        "status": "running_in_background",
                        "background_tool_id": background_tool_id,
                        "message": "Command is running in background. Use tools.cancel to stop.",
                        "duration_ms": duration.as_millis(),
                    }),
                    duration,
                ))
            }
        }
    }

    /// Execute with streaming mode (Background or after observe timeout).
    async fn execute_with_streaming(
        command: &str,
        working_dir: &std::path::Path,
        timeout_secs: u64,
        ctx: &RunnerContext,
        current_pid: &Arc<Mutex<Option<u32>>>,
        start: Instant,
        _stream_immediately: bool,
    ) -> Result<ToolOutput, ToolError> {
        #[cfg(unix)]
        let mut child = tokio::process::Command::new("sh")
            .arg("-c")
            .arg(command)
            .current_dir(working_dir)
            .process_group(0)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .map_err(|e| ToolError::ExecutionFailed(format!("Failed to spawn command: {}", e)))?;

        #[cfg(windows)]
        let mut child = tokio::process::Command::new("cmd")
            .args(["/C", command])
            .current_dir(working_dir)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .map_err(|e| ToolError::ExecutionFailed(format!("Failed to spawn command: {}", e)))?;

        // Store PID
        if let Some(pid) = child.id() {
            let mut pid_guard = current_pid.lock().unwrap();
            *pid_guard = Some(pid);
        }

        let stdout = child.stdout.take();
        let stderr = child.stderr.take();

        // Start streaming tasks
        let stdout_task = Self::spawn_streaming_task(stdout, ctx, "stdout");
        let stderr_task = Self::spawn_streaming_task(stderr, ctx, "stderr");

        // Wait with timeout
        let timeout_dur = std::time::Duration::from_secs(timeout_secs);
        let wait_result = tokio::time::timeout(timeout_dur, child.wait()).await;

        // Clear PID
        {
            let mut pid_guard = current_pid.lock().unwrap();
            *pid_guard = None;
        }

        // Collect output
        let stdout_content = if let Some(task) = stdout_task {
            task.await.unwrap_or_default()
        } else {
            String::new()
        };
        let stderr_content = if let Some(task) = stderr_task {
            task.await.unwrap_or_default()
        } else {
            String::new()
        };

        let status = match wait_result {
            Ok(Ok(status)) => status,
            Ok(Err(e)) => return Err(ToolError::ExecutionFailed(format!("Failed to wait: {}", e))),
            Err(_) => {
                // Timeout - kill process
                if let Err(e) = child.kill().await {
                    tracing::warn!("Failed to kill timed-out process: {}", e);
                }
                return Err(ToolError::Timeout(timeout_dur));
            }
        };

        let duration = start.elapsed();
        Ok(Self::build_result(command, status, stdout_content, stderr_content, duration))
    }

    /// Spawn a streaming task for stdout/stderr.
    fn spawn_streaming_task<S: tokio::io::AsyncRead + Unpin + Send + 'static>(
        stream: Option<S>,
        ctx: &RunnerContext,
        stream_name: &'static str,
    ) -> Option<tokio::task::JoinHandle<String>> {
        stream.map(|s| {
            let mut reader = AsyncBufReader::new(s);
            let ctx_clone = ctx.clone();
            let tool_call_id = ctx.tool_call_id.clone();

            tokio::spawn(async move {
                let mut buf = String::new();
                let mut output_buffer = String::new();
                loop {
                    buf.clear();
                    match reader.read_line(&mut buf).await {
                        Ok(0) => break,
                        Ok(_) => {
                            output_buffer.push_str(&buf);

                            // Emit tool_output_chunk if tool_call_id is set
                            if !buf.is_empty() && tool_call_id.is_some() {
                                ctx_clone.emit_event("tool_output_chunk", &serde_json::json!({
                                    "run_id": ctx_clone.run_id,
                                    "agent_id": ctx_clone.agent_id,
                                    "task_id": ctx_clone.task_id,
                                    "tool_call_id": tool_call_id,
                                    "tool_name": "shell",
                                    "stream": stream_name,
                                    "data": buf,
                                }).to_string());
                            }
                        }
                        Err(e) => {
                            tracing::warn!("Error reading {}: {}", stream_name, e);
                            break;
                        }
                    }
                }
                output_buffer
            })
        })
    }

    /// Collect output from a stream without streaming events (for fast commands).
    async fn collect_output<S: tokio::io::AsyncRead + Unpin>(stream: Option<S>) -> String {
        if let Some(s) = stream {
            let mut reader = AsyncBufReader::new(s);
            let mut output = String::new();
            let mut buf = String::new();
            loop {
                buf.clear();
                match reader.read_line(&mut buf).await {
                    Ok(0) => break,
                    Ok(_) => output.push_str(&buf),
                    Err(_) => break,
                }
            }
            output
        } else {
            String::new()
        }
    }

    /// Build the result output.
    fn build_result(
        command: &str,
        status: std::process::ExitStatus,
        stdout: String,
        stderr: String,
        duration: std::time::Duration,
    ) -> ToolOutput {
        let stdout_truncated = truncate_output(&stdout);
        let stderr_truncated = truncate_output(&stderr);

        ToolOutput::success(
            serde_json::json!({
                "command": command,
                "exit_code": status.code().unwrap_or(-1),
                "stdout": stdout_truncated,
                "stderr": stderr_truncated,
                "success": status.success(),
                "duration_ms": duration.as_millis()
            }),
            duration,
        )
    }

    /// Run background streaming task - sends events through BackgroundTool.
    async fn run_background_streaming(
        bg_tool: Arc<tokio::sync::RwLock<crate::runner::background_tool::BackgroundTool>>,
        mut child: tokio::process::Child,
        stdout: Option<tokio::process::ChildStdout>,
        stderr: Option<tokio::process::ChildStderr>,
        cancel_flag: Arc<std::sync::atomic::AtomicBool>,
        command: String,
        remaining_timeout: std::time::Duration,
        start: Instant,
    ) {
        // Spawn stdout/stderr streaming tasks using background_tool::stream_output
        let stdout_task = stdout.map(|s| {
            tokio::spawn(stream_output(s, bg_tool.clone(), "stdout"))
        });
        let stderr_task = stderr.map(|s| {
            tokio::spawn(stream_output(s, bg_tool.clone(), "stderr"))
        });

        // Wait for completion or timeout/cancel
        let wait_result: Result<Result<std::process::ExitStatus, std::io::Error>, tokio::time::error::Elapsed> =
        if cancel_flag.load(std::sync::atomic::Ordering::SeqCst) {
            // Already cancelled
            if let Err(e) = child.kill().await {
                tracing::warn!("Failed to kill cancelled process: {}", e);
            }
            tokio::time::timeout(std::time::Duration::from_nanos(0), std::future::pending::<std::process::ExitStatus>()).await
                .map(|v| Ok(v))
        } else {
            tokio::time::timeout(remaining_timeout, async {
                loop {
                    if cancel_flag.load(std::sync::atomic::Ordering::SeqCst) {
                        return Err(std::io::Error::new(std::io::ErrorKind::Interrupted, "cancelled"));
                    }
                    match tokio::time::timeout(std::time::Duration::from_millis(100), child.wait()).await {
                        Ok(result) => return result,
                        Err(_) => continue,
                    }
                }
            }).await
        };

        // Wait for streaming tasks to complete
        if let Some(task) = stdout_task { let _ = task.await; }
        if let Some(task) = stderr_task { let _ = task.await; }

        // Update BackgroundTool status (output_buffer already populated by stream_output)
        let mut bg = bg_tool.write().await;
        match wait_result {
            Ok(Ok(status)) => {
                let result = serde_json::json!({
                    "command": command,
                    "exit_code": status.code().unwrap_or(-1),
                    "success": status.success(),
                    "duration_ms": start.elapsed().as_millis(),
                });
                bg.complete(result);
            }
            Ok(Err(e)) => {
                if e.kind() == std::io::ErrorKind::Interrupted {
                    bg.cancel();
                } else {
                    bg.fail(format!("Process error: {}", e));
                }
            }
            Err(_) => {
                if let Err(e) = child.kill().await {
                    tracing::warn!("Failed to kill timed-out process: {}", e);
                }
                bg.fail(format!("Timeout after {} seconds", remaining_timeout.as_secs()));
            }
        }
    }

    }

/// Truncate output preserving head and tail
fn truncate_output(s: &str) -> String {
    if s.len() <= MAX_OUTPUT_SIZE {
        s.to_string()
    } else {
        let half = MAX_OUTPUT_SIZE / 2; // 32KB each
        let head_end = find_char_boundary(s, half);
        let tail_start = find_char_boundary(s, s.len() - half);

        let truncated_bytes = s.len() - MAX_OUTPUT_SIZE;

        format!(
            "{}\n\n... [truncated {} bytes] ...\n\n{}",
            &s[..head_end],
            truncated_bytes,
            &s[tail_start..]
        )
    }
}

/// Find a valid UTF-8 character boundary near the target position
fn find_char_boundary(s: &str, target: usize) -> usize {
    let target = target.min(s.len());

    // Find the nearest valid char boundary
    let mut pos = target;
    while pos > 0 && !s.is_char_boundary(pos) {
        pos -= 1;
    }
    pos
}