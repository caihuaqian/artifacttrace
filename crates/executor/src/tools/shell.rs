//! Shell command execution tool with PTY support.
//!
//! Uses portable-pty for cross-platform pseudo terminal support:
//! - Unix: PTY/PTY multiplexer
//! - Windows: ConPTY
//!
//! Benefits:
//! - Supports interactive commands (vim, python REPL, gdb)
//! - Preserves ANSI escape codes (colors, progress bars)
//! - Real-time output streaming to WebSocket/web terminal
//! - Supports stdin input and terminal resize

use std::time::Instant;
use std::sync::Arc;
use std::io::{Read, Write};
use std::collections::HashMap;

use async_trait::async_trait;
use portable_pty::{PtySize, CommandBuilder, native_pty_system, Child, ExitStatus};

use crate::tool::{Tool, ToolError, ToolOutput, require_str, optional_str};
use crate::tool_context::ToolContext;
use crate::tool_context_registry::get_tool_context_registry;

/// Maximum output buffer size (64KB total)
const MAX_OUTPUT_SIZE: usize = 64 * 1024;
/// History buffer size: first 32KB + latest 32KB (for WebSocket reconnect)
const HISTORY_HEAD_SIZE: usize = 32 * 1024;
const HISTORY_TAIL_SIZE: usize = 32 * 1024;
/// Maximum background timeout (24 hours)
const MAX_BACKGROUND_TIMEOUT_SECS: u64 = 24 * 3600;
/// Default foreground timeout (60 seconds)
const DEFAULT_FOREGROUND_TIMEOUT_SECS: u64 = 60;

/// Load user's shell environment variables (PATH, etc.)
/// This is needed because GUI apps don't inherit shell profile settings.
/// Same algorithm as MCP stdio_transport::load_shell_env()
fn load_shell_env_for_pty() -> HashMap<String, String> {
    let mut env = HashMap::new();

    tracing::info!("=== ShellTool: Loading Shell Environment ===");

    // First, check for bundled Node.js in the app bundle
    // This is typically at: <app>/Contents/MacOS/node/
    let exe_path = std::env::current_exe().unwrap_or_else(|_| std::path::PathBuf::from("/"));
    let app_dir = exe_path.parent().unwrap_or(std::path::Path::new("/"));
    let bundled_node_path = app_dir.join("node");

    if bundled_node_path.exists() {
        tracing::info!("ShellTool: Found bundled Node.js at: {:?}", bundled_node_path);
        let bundled_npx = bundled_node_path.join("npx");
        let bundled_node_bin = bundled_node_path.join("node");

        if bundled_npx.exists() && bundled_node_bin.exists() {
            // Add bundled node to PATH
            let bundled_path = bundled_node_path.to_string_lossy().to_string();
            tracing::info!("ShellTool: Using bundled Node.js: {}", bundled_path);

            // Set PATH to include bundled node
            env.insert("PATH".to_string(), format!("{}:/usr/bin:/bin:/usr/sbin:/sbin", bundled_path));
            env.insert("NODE_PATH".to_string(), bundled_path);

            // Also set HOME
            let home = std::env::var("HOME").unwrap_or_else(|_| "/Users".to_string());
            env.insert("HOME".to_string(), home);

            tracing::info!("ShellTool: Bundled Node Environment Loaded, PATH: {}", env.get("PATH").unwrap());
            return env;
        }
    }

    tracing::info!("ShellTool: No bundled Node.js found, loading shell environment...");

    // Log the current minimal environment
    tracing::info!("ShellTool: Current minimal PATH: {}", std::env::var("PATH").unwrap_or_else(|_| "not set".to_string()));
    tracing::info!("ShellTool: Current HOME: {}", std::env::var("HOME").unwrap_or_else(|_| "not set".to_string()));
    tracing::info!("ShellTool: Current SHELL: {}", std::env::var("SHELL").unwrap_or_else(|_| "not set".to_string()));

    // Try to get shell environment using the user's default shell
    // This captures PATH and other variables from ~/.zshrc, ~/.bash_profile, etc.
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".to_string());
    tracing::info!("ShellTool: Attempting to load environment from shell: {}", shell);

    let shell_result = std::process::Command::new("sh")
        .arg("-c")
        .arg(format!("{} -l -c 'env'", shell))
        .output();

    if let Ok(output) = shell_result {
        if output.status.success() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            tracing::info!("ShellTool: Shell env output ({} bytes)", stdout.len());
            for line in stdout.lines() {
                if let Some((key, value)) = line.split_once('=') {
                    env.insert(key.to_string(), value.to_string());
                    // Log important variables
                    if key == "PATH" || key == "HOME" || key == "SHELL" || key == "NODE_PATH" || key == "NVM_DIR" {
                        tracing::info!("ShellTool: Loaded: {}={}", key, value);
                    }
                }
            }
            tracing::info!("ShellTool: Loaded {} environment variables from shell", env.len());
        } else {
            let stderr = String::from_utf8_lossy(&output.stderr);
            tracing::warn!("ShellTool: Failed to load shell env: {}", stderr);
        }
    } else {
        tracing::warn!("ShellTool: Could not execute shell to get environment");
    }

    // Also add common npm/node paths manually as fallback
    let current_path = env.get("PATH").cloned().unwrap_or_else(|| {
        std::env::var("PATH").unwrap_or_else(|_| "/usr/bin:/bin".to_string())
    });

    tracing::info!("ShellTool: PATH from shell (or fallback): {}", current_path);

    let npm_paths = [
        "/usr/local/bin",
        "/opt/homebrew/bin",
        "/opt/homebrew/sbin",
        "/opt/local/bin",
    ];

    // Expand $HOME in paths
    let home = std::env::var("HOME").unwrap_or_else(|_| {
        env.get("HOME").cloned().unwrap_or_else(|| "/Users".to_string())
    });

    // Also check common npm global locations in home
    let home_npm_paths = [
        format!("{}/.npm-global/bin", home),
        format!("{}/.local/bin", home),
        format!("{}/.nvm/versions/node/*/bin", home),  // nvm path pattern
    ];

    tracing::info!("ShellTool: Home directory: {}", home);

    // Combine paths - need to convert to owned Strings
    let mut all_paths: Vec<String> = current_path.split(':').map(|s| s.to_string()).collect();

    // Add system npm paths
    for p in npm_paths.iter() {
        if !all_paths.iter().any(|x| x == *p) {
            tracing::info!("ShellTool: Adding npm path: {}", p);
            all_paths.push(p.to_string());
        }
    }

    // Add home npm paths (check if they exist)
    for p in home_npm_paths.iter() {
        // For nvm pattern, try to expand
        if p.contains('*') {
            // Try to find actual nvm node versions
            if let Ok(entries) = std::fs::read_dir(format!("{}/.nvm/versions/node", home)) {
                for entry in entries.flatten() {
                    let bin_path = entry.path().join("bin").to_string_lossy().to_string();
                    if !all_paths.iter().any(|x| x == &bin_path) {
                        tracing::info!("ShellTool: Adding nvm path: {}", bin_path);
                        all_paths.push(bin_path);
                    }
                }
            }
        } else if std::path::Path::new(p).exists() {
            if !all_paths.iter().any(|x| x == p) {
                tracing::info!("ShellTool: Adding home npm path: {}", p);
                all_paths.push(p.clone());
            }
        }
    }

    let new_path = all_paths.join(":");
    tracing::info!("ShellTool: Final Combined PATH: {}", new_path);

    env.insert("PATH".to_string(), new_path);

    // Also ensure HOME is set
    if !env.contains_key("HOME") {
        env.insert("HOME".to_string(), home.clone());
        tracing::info!("ShellTool: Set HOME to: {}", home);
    }

    tracing::info!("ShellTool: Shell Environment Loaded");
    env
}

/// History buffer for PTY output (head + tail)
/// Used when WebSocket reconnects to restore terminal state
pub struct PtyHistoryBuffer {
    /// First 32KB of output (terminal initialization, early output)
    head: Vec<u8>,
    /// Latest 32KB of output (current state)
    tail: Vec<u8>,
    /// Total bytes seen (for knowing if output fits in buffer)
    total_seen: usize,
}

impl PtyHistoryBuffer {
    pub fn new() -> Self {
        Self {
            head: Vec::with_capacity(HISTORY_HEAD_SIZE),
            tail: Vec::with_capacity(HISTORY_TAIL_SIZE),
            total_seen: 0,
        }
    }

    /// Add output data to buffer
    pub fn append(&mut self, data: &[u8]) {
        self.total_seen += data.len();

        // Fill head buffer first (up to 32KB)
        if self.head.len() < HISTORY_HEAD_SIZE {
            let remaining_head = HISTORY_HEAD_SIZE - self.head.len();
            let to_add = data.len().min(remaining_head);
            self.head.extend_from_slice(&data[..to_add]);
        }

        // Always update tail buffer (latest 32KB)
        // If data fits entirely, append
        // If data exceeds tail capacity, keep only latest tail_size
        if data.len() <= HISTORY_TAIL_SIZE {
            self.tail.extend_from_slice(data);
            // Trim to tail_size if exceeded
            if self.tail.len() > HISTORY_TAIL_SIZE {
                let excess = self.tail.len() - HISTORY_TAIL_SIZE;
                self.tail.drain(0..excess);
            }
        } else {
            // Data larger than tail buffer - keep only latest portion
            let start = data.len() - HISTORY_TAIL_SIZE;
            self.tail.clear();
            self.tail.extend_from_slice(&data[start..]);
        }
    }

    /// Get combined history for WebSocket reconnect
    /// Returns head + tail (may overlap if total < 64KB)
    pub fn get_history(&self) -> Vec<u8> {
        // If total seen fits in buffer, return all we have
        if self.total_seen <= MAX_OUTPUT_SIZE {
            // head contains everything (or everything fits in head+tail)
            return self.head.clone();
        }

        // Otherwise, return head + tail
        let mut result = self.head.clone();
        result.extend_from_slice(&self.tail);
        result
    }

    /// Get total bytes seen
    pub fn total_seen(&self) -> usize {
        self.total_seen
    }
}

pub struct ShellTool;

impl ShellTool {
    pub fn new() -> Self { Self }

    fn is_background_command(command: &str) -> bool {
        let trimmed = command.trim();
        trimmed.ends_with('&') && !trimmed.ends_with("&&")
    }

    /// 去掉命令末尾的 &（用于后台执行）
    /// PTY 需要进程在前台运行才能追踪 stdout/stderr
    fn strip_background_marker(command: &str) -> &str {
        let trimmed = command.trim();
        if trimmed.ends_with('&') && !trimmed.ends_with("&&") {
            // 去掉末尾的 &，保留前面的内容
            let without_marker = trimmed.trim_end_matches('&').trim_end();
            without_marker
        } else {
            command
        }
    }
}

impl Default for ShellTool {
    fn default() -> Self { Self::new() }
}

#[async_trait]
impl Tool for ShellTool {
    fn name(&self) -> &str { "shell" }

    fn description(&self) -> &str {
        "Execute a shell command in a PTY (pseudo terminal). Supports interactive commands like vim, python REPL, and gdb. Preserves terminal colors and formatting. Long-running commands can be run as background tools by adding `&` at the end, or by moving to background from UI."
    }

    fn parameters_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "command": { "type": "string", "description": "Command to execute" },
                "timeout": { "type": "integer", "description": "Timeout in seconds" },
                "cwd": { "type": "string", "description": "Working directory" }
            },
            "required": ["command"]
        })
    }

    fn cancel_callback(&self) -> Option<Arc<dyn Fn(u32) + Send + Sync>> {
        Some(Arc::new(|pid: u32| {
            #[cfg(unix)]
            {
                use std::process::Command;
                use std::thread;
                use std::time::Duration;

                tracing::info!("ShellTool cancel_callback: killing process group {}", pid);

                // SIGTERM to process group (wait for completion)
                Command::new("kill")
                    .arg("-TERM")
                    .arg(format!("-{}", pid))
                    .status()
                    .ok();

                // Wait up to 2 seconds for processes to die
                for _ in 0..20 {
                    thread::sleep(Duration::from_millis(100));
                    // Check if process is still alive
                    let alive = Command::new("kill")
                        .arg("-0")
                        .arg(pid.to_string())
                        .status()
                        .map(|s| s.success())
                        .unwrap_or(false);
                    if !alive {
                        tracing::info!("ShellTool cancel_callback: process {} terminated", pid);
                        return;
                    }
                }

                // SIGKILL if still alive after 2 seconds
                tracing::info!("ShellTool cancel_callback: process {} still alive, sending SIGKILL", pid);
                Command::new("kill")
                    .arg("-KILL")
                    .arg(format!("-{}", pid))
                    .status()
                    .ok();

                // Wait another 500ms for SIGKILL to take effect
                thread::sleep(Duration::from_millis(500));
                tracing::info!("ShellTool cancel_callback: process group {} killed", pid);
            }
            #[cfg(windows)]
            {
                use std::process::Command;
                Command::new("taskkill")
                    .args(["/F", "/T", "/PID", &pid.to_string()])
                    .status()
                    .ok();
            }
        }))
    }

    fn execution_timeout(&self) -> std::time::Duration {
        std::time::Duration::from_secs(MAX_BACKGROUND_TIMEOUT_SECS)
    }

    async fn execute(&self, params: serde_json::Value, ctx: Arc<ToolContext>) {
        tracing::info!("ShellTool (PTY).execute() called");
        let start = Instant::now();

        let command = match require_str(&params, "command") {
            Ok(c) => c,
            Err(e) => {
                tracing::error!("ShellTool: missing command param");
                ctx.fail(e.to_string());
                return;
            }
        };

        tracing::info!("ShellTool: command={}", command);
        let is_background = Self::is_background_command(command);

        let timeout_secs = if is_background {
            MAX_BACKGROUND_TIMEOUT_SECS
        } else {
            optional_str(&params, "timeout")
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(DEFAULT_FOREGROUND_TIMEOUT_SECS)
                .min(MAX_BACKGROUND_TIMEOUT_SECS)
        };

        let working_dir = if let Some(cwd) = optional_str(&params, "cwd") {
            ctx.resolve_path(cwd)
        } else {
            ctx.task_dir.clone().unwrap_or_else(|| ctx.workspace_root.clone())
        };

        tracing::info!("ShellTool: working_dir={}, is_background={}", working_dir.display(), is_background);

        // Execute with PTY
        self.execute_pty(command, &working_dir, timeout_secs, ctx, start, is_background).await;
        tracing::info!("ShellTool.execute() finished");
    }
}

impl ShellTool {
    /// Execute command with PTY
    async fn execute_pty(
        &self,
        command: &str,
        working_dir: &std::path::Path,
        timeout_secs: u64,
        ctx: Arc<ToolContext>,
        start: Instant,
        is_background: bool,
    ) {
        // Create PTY system
        let pty_system = native_pty_system();

        // Create PTY pair with default size (will be resized when WebSocket connects)
        let pair = match pty_system.openpty(PtySize {
            rows: 24,
            cols: 80,
            pixel_width: 0,
            pixel_height: 0,
        }) {
            Ok(p) => p,
            Err(e) => {
                tracing::error!("ShellTool: failed to openpty: {}", e);
                ctx.fail(format!("Failed to create PTY: {}", e));
                return;
            }
        };

        tracing::info!("ShellTool: PTY created");

        // For background commands, strip & so PTY can track stdout/stderr
        // The shell would put the process in background if &, breaking PTY output tracking
        let actual_command = if is_background {
            Self::strip_background_marker(command)
        } else {
            command
        };
        tracing::info!("ShellTool: actual_command='{}' (is_background={})", actual_command, is_background);

        // Build command with proper environment (PATH from shell)
        #[cfg(unix)]
        let mut cmd = CommandBuilder::new("sh");
        #[cfg(unix)]
        {
            cmd.arg("-c");
            cmd.arg(actual_command);
            cmd.cwd(working_dir);

            // Load shell environment for proper PATH (npx, node, etc.)
            let shell_env = load_shell_env_for_pty();
            for (key, value) in shell_env.iter() {
                cmd.env(key, value);
            }
        }

        #[cfg(windows)]
        let mut cmd = CommandBuilder::new("cmd");
        #[cfg(windows)]
        {
            cmd.args(["/C", actual_command]);
            cmd.cwd(working_dir);

            // Windows: also load environment
            let shell_env = load_shell_env_for_pty();
            for (key, value) in shell_env.iter() {
                cmd.env(key, value);
            }
        }

        // Spawn command in PTY slave - this gives us the Child handle
        let mut child = match pair.slave.spawn_command(cmd) {
            Ok(c) => c,
            Err(e) => {
                tracing::error!("ShellTool: failed to spawn command: {}", e);
                ctx.fail(format!("Failed to spawn command: {}", e));
                return;
            }
        };

        // Get PID
        let pid = child.process_id();
        if let Some(p) = pid {
            tracing::info!("ShellTool: child spawned with pid={}", p);
            ctx.update_pid(p);
        }

        // Get PTY reader (for output) and writer (for stdin)
        let mut reader = match pair.master.try_clone_reader() {
            Ok(r) => r,
            Err(e) => {
                tracing::error!("ShellTool: failed to clone reader: {}", e);
                ctx.fail(format!("Failed to clone PTY reader: {}", e));
                return;
            }
        };

        let writer = match pair.master.take_writer() {
            Ok(w) => w,
            Err(e) => {
                tracing::error!("ShellTool: failed to take writer: {}", e);
                ctx.fail(format!("Failed to take PTY writer: {}", e));
                return;
            }
        };

        tracing::info!("ShellTool: PTY reader/writer ready");

        // Store PTY handles in ToolContext registry for WebSocket access
        // The registry will hold the writer and master for stdin/resize
        let registry = get_tool_context_registry();
        if let Some(reg) = registry {
            reg.set_pty_handles(&ctx.id, writer, pair.master);
        }

        // If background, switch to async mode
        if is_background {
            let registry = get_tool_context_registry();
            if let Some(reg) = registry {
                reg.switch_async_mode(&ctx.id);
            }
        }

        // Create completion channel (signal from blocking read task)
        let (completion_tx, completion_rx) = tokio::sync::oneshot::channel::<Option<portable_pty::ExitStatus>>();

        // Spawn output reader task (blocking -> async)
        let ctx_clone = Arc::clone(&ctx);
        let history_buffer = Arc::new(std::sync::Mutex::new(PtyHistoryBuffer::new()));
        let cancel_flag = ctx.cancel_flag.clone();
        let command_str = command.to_string();
        let tx = completion_tx;

        // Move child into a Mutex for try_wait access from blocking task
        let child_mutex = Arc::new(std::sync::Mutex::new(child));
        // Clone for spawn_blocking (child_mutex is used by wait_for_completion)
        let child_mutex_for_blocking = Arc::clone(&child_mutex);

        tokio::spawn(async move {
            tracing::info!("[ShellTool-ASYNC] tokio::spawn STARTED");
            // Use spawn_blocking for PTY read (portable-pty is sync)
            let ctx_for_blocking = Arc::clone(&ctx_clone);
            let hb_for_blocking = Arc::clone(&history_buffer);
            let cancel_for_blocking = cancel_flag.clone();
            let tx_for_blocking = tx;

            tokio::task::spawn_blocking(move || {
                tracing::info!("[ShellTool-PTY] spawn_blocking STARTED");
                let mut buf = [0u8; 4096];
                let mut last_read_time = std::time::Instant::now();
                const NO_OUTPUT_TIMEOUT_MS: u64 = 100; // Check child status if no output for 100ms

                loop {
                    // Check cancel
                    if cancel_for_blocking.load(std::sync::atomic::Ordering::SeqCst) {
                        tracing::info!("ShellTool: PTY reader cancelled");
                        // Try to kill the child
                        if let Ok(mut c) = child_mutex_for_blocking.lock() {
                            use portable_pty::ChildKiller;
                            c.kill();
                        }
                        tx_for_blocking.send(None).ok();
                        return;
                    }

                    // Read from PTY with timeout check
                    // Use a small timeout on read so we can check child status periodically
                    match reader.read(&mut buf) {
                        Ok(0) => {
                            tracing::info!("ShellTool: PTY EOF");
                            // Process exited, get exit status
                            let status = if let Ok(mut c) = child_mutex_for_blocking.lock() {
                                c.try_wait().ok().flatten()
                            } else {
                                None
                            };
                            tx_for_blocking.send(status).ok();
                            return;
                        }
                        Ok(n) => {
                            last_read_time = std::time::Instant::now();
                            let data = &buf[..n];
                            tracing::debug!("[ShellTool-PTY] read {} bytes", n);

                            // Update history buffer
                            {
                                let mut hb = hb_for_blocking.lock().unwrap_or_else(|e| e.into_inner());
                                hb.append(data);
                            }

                            // Emit output (ANSI data)
                            // Try to convert to UTF-8, if not valid, emit as raw bytes
                            if let Ok(s) = std::str::from_utf8(data) {
                                ctx_for_blocking.emit_output("pty", s);
                            } else {
                                // Emit as base64 for raw ANSI bytes
                                ctx_for_blocking.emit_output_raw("pty", data);
                            }
                        }
                        Err(e) => {
                            // Check if it's a timeout/error that indicates process ended
                            if e.kind() == std::io::ErrorKind::WouldBlock {
                                // No data available right now, check if process has exited
                                if last_read_time.elapsed().as_millis() > NO_OUTPUT_TIMEOUT_MS as u128 {
                                    let status = if let Ok(mut c) = child_mutex_for_blocking.lock() {
                                        c.try_wait().ok().flatten()
                                    } else {
                                        None
                                    };
                                    if status.is_some() {
                                        tracing::info!("ShellTool: child exited (detected via try_wait)");
                                        tx_for_blocking.send(status).ok();
                                        return;
                                    }
                                }
                                // Sleep briefly and continue
                                std::thread::sleep(std::time::Duration::from_millis(10));
                                continue;
                            }
                            tracing::warn!("ShellTool: PTY read error: {}", e);
                            tx_for_blocking.send(None).ok();
                            return;
                        }
                    }
                }
                tracing::info!("[ShellTool-PTY] spawn_blocking ENDING");
            }).await;
            tracing::info!("[ShellTool-ASYNC] tokio::spawn ENDING");
        });

        // Wait for process completion
        if is_background {
            // Background: spawn a task to wait for completion and update ToolContext
            tracing::info!("ShellTool: background PTY spawned, spawning completion watcher");
            let ctx_bg = Arc::clone(&ctx);
            let command_bg = command.to_string();
            let start_bg = start;
            tokio::spawn(async move {
                // Wait for completion signal (no timeout for background)
                match completion_rx.await {
                    Ok(status) => {
                        tracing::info!("ShellTool (background): process exited with status={:?}", status);
                        let output = ctx_bg.get_output();
                        let exit_code = status.as_ref().map(|s| s.exit_code() as i32).unwrap_or(-1);
                        let success = status.as_ref().map(|s| s.success()).unwrap_or(false);
                        // Call complete() - this will emit tool_context_completed to trace.background.jsonl
                        ctx_bg.complete(serde_json::json!({
                            "command": command_bg,
                            "exit_code": exit_code,
                            "output_buffer": output,
                            "success": success,
                            "duration_ms": start_bg.elapsed().as_millis(),
                            "background": true,
                        }));
                    }
                    Err(_) => {
                        tracing::info!("ShellTool (background): completion channel closed");
                        let output = ctx_bg.get_output();
                        ctx_bg.complete(serde_json::json!({
                            "command": command_bg,
                            "exit_code": -1,
                            "output_buffer": output,
                            "success": false,
                            "duration_ms": start_bg.elapsed().as_millis(),
                            "background": true,
                            "error": "channel_closed",
                        }));
                    }
                }
            });
            ctx.running_in_background(serde_json::json!({
                "command": command,
                "status": "running_in_background",
                "tool_context_id": ctx.id,
                "pty": true,
                "pid": pid,
                "message": "Command is running in background PTY. Terminal Tab available.",
            }));
        } else {
            // Foreground: wait for completion with timeout
            self.wait_for_completion(ctx, timeout_secs, start, command, completion_rx, child_mutex).await;
        }
    }

    /// Wait for foreground process completion
    async fn wait_for_completion(
        &self,
        ctx: Arc<ToolContext>,
        timeout_secs: u64,
        start: Instant,
        command: &str,
        mut completion_rx: tokio::sync::oneshot::Receiver<Option<portable_pty::ExitStatus>>,
        child_mutex: Arc<std::sync::Mutex<Box<dyn Child + Send + Sync>>>,
    ) {
        let timeout_dur = std::time::Duration::from_secs(timeout_secs);
        let start_wait = Instant::now();

        loop {
            // Check cancellation
            if ctx.cancel_flag.load(std::sync::atomic::Ordering::SeqCst) {
                tracing::info!("ShellTool: cancelled");
                // Kill the child
                if let Ok(mut c) = child_mutex.lock() {
                    use portable_pty::ChildKiller;
                    c.kill();
                }
                ctx.fail("Cancelled".to_string());
                return;
            }

            // Check switch to background
            if ctx.switch_to_background_flag.load(std::sync::atomic::Ordering::SeqCst) {
                tracing::info!("[ShellTool-WFC] switch_to_background requested - RETURNING");
                ctx.running_in_background(serde_json::json!({
                    "command": command,
                    "status": "switched_to_background",
                    "tool_context_id": ctx.id,
                    "pty": true,
                    "message": "Command switched to background PTY mode.",
                }));
                return;
            }

            // Check timeout
            if start_wait.elapsed() >= timeout_dur {
                tracing::warn!("ShellTool: timeout after {}s", timeout_secs);
                // Kill the child
                if let Ok(mut c) = child_mutex.lock() {
                    use portable_pty::ChildKiller;
                    c.kill();
                }
                ctx.fail(format!("Timeout after {}s", timeout_secs));
                return;
            }

            // Wait for completion signal or timeout
            match tokio::time::timeout(std::time::Duration::from_millis(100), &mut completion_rx).await {
                Ok(Ok(status)) => {
                    // Process completed
                    tracing::info!("ShellTool: process exited with status={:?}", status);
                    let output = ctx.get_output();
                    let exit_code = status.as_ref().map(|s| s.exit_code() as i32).unwrap_or(-1);
                    let success = status.as_ref().map(|s| s.success()).unwrap_or(false);
                    ctx.complete(serde_json::json!({
                        "command": command,
                        "exit_code": exit_code,
                        "output_buffer": output,
                        "success": success,
                        "duration_ms": start.elapsed().as_millis(),
                    }));
                    return;
                }
                Ok(Err(_)) => {
                    // Channel closed without status (error/cancel)
                    tracing::info!("ShellTool: channel closed");
                    let output = ctx.get_output();
                    ctx.complete(serde_json::json!({
                        "command": command,
                        "exit_code": -1,
                        "output_buffer": output,
                        "success": false,
                        "duration_ms": start.elapsed().as_millis(),
                    }));
                    return;
                }
                Err(_) => {
                    // Timeout on channel - continue polling
                }
            }
        }
    }
}