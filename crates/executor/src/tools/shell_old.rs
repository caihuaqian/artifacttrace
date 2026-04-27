//! Shell command execution tool.

use std::time::Instant;
use std::sync::Arc;

use async_trait::async_trait;
use tokio::io::{AsyncBufReadExt, BufReader as AsyncBufReader};

use crate::tool::{Tool, ToolError, ToolOutput, require_str, optional_str};
use crate::tool_context::ToolContext;
use crate::tool_context_registry::get_tool_context_registry;

const MAX_OUTPUT_SIZE: usize = 64 * 1024;
const MAX_BACKGROUND_TIMEOUT_SECS: u64 = 24 * 3600;
const DEFAULT_FOREGROUND_TIMEOUT_SECS: u64 = 60;

pub struct ShellTool;

impl ShellTool {
    pub fn new() -> Self { Self }

    fn is_background_command(command: &str) -> bool {
        let trimmed = command.trim();
        trimmed.ends_with('&') && !trimmed.ends_with("&&")
    }
}

impl Default for ShellTool {
    fn default() -> Self { Self::new() }
}

#[async_trait]
impl Tool for ShellTool {
    fn name(&self) -> &str { "shell" }

    fn description(&self) -> &str {
        "Execute a shell command. Long-running commands are supported. If a command should keep running (for example `tail -f`, `pnpm run dev`, servers, watchers, or training jobs), it can be run as a managed background tool by adding `&` at the end, or by moving the running tool execution to background from the UI. Background tools do not block the agent loop, and their output continues to be captured by the framework. Do not avoid commands like `tail -f` or `pnpm run dev` just because they are long-running."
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

                // SIGTERM
                Command::new("kill")
                    .arg("-TERM")
                    .arg(format!("-{}", pid))
                    .spawn()
                    .ok();

                thread::sleep(Duration::from_secs(3));

                // SIGKILL if still alive
                Command::new("kill")
                    .arg("-0")
                    .arg(pid.to_string())
                    .status()
                    .map(|s| if s.success() {
                        Command::new("kill")
                            .arg("-KILL")
                            .arg(format!("-{}", pid))
                            .spawn()
                            .ok();
                    })
                    .ok();
            }
            #[cfg(windows)]
            {
                use std::process::Command;
                Command::new("taskkill")
                    .args(["/F", "/T", "/PID", &pid.to_string()])
                    .spawn()
                    .ok();
            }
        }))
    }

    fn execution_timeout(&self) -> std::time::Duration {
        std::time::Duration::from_secs(MAX_BACKGROUND_TIMEOUT_SECS)
    }

    async fn execute(&self, params: serde_json::Value, ctx: Arc<ToolContext>) {
        tracing::info!("ShellTool.execute() called");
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

        if is_background {
            tracing::info!("ShellTool: executing as background");
            self.execute_background(command, &working_dir, timeout_secs, ctx, start).await;
        } else {
            tracing::info!("ShellTool: executing as foreground");
            self.execute_foreground(command, &working_dir, timeout_secs, ctx, start).await;
        }
        tracing::info!("ShellTool.execute() finished");
    }
}

impl ShellTool {
    async fn execute_background(&self, command: &str, working_dir: &std::path::Path, _timeout_secs: u64, ctx: Arc<ToolContext>, start: Instant) {
        // Call registry.switch_async_mode() to:
        // 1. Set switch_to_background_flag = true (so registry.is_async() returns true)
        // 2. Emit tool_context_started event to trace.background.jsonl
        let registry = get_tool_context_registry();
        if let Some(reg) = registry {
            reg.switch_async_mode(&ctx.id);
        }

        #[cfg(unix)]
        let mut child = tokio::process::Command::new("sh")
            .arg("-c")
            .arg(command)
            .current_dir(working_dir)
            .process_group(0)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn();

        #[cfg(windows)]
        let mut child = tokio::process::Command::new("cmd")
            .args(["/C", command])
            .current_dir(working_dir)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn();

        let mut child = match child {
            Ok(c) => c,
            Err(e) => {
                ctx.fail(format!("Failed to spawn: {}", e));
                return;
            }
        };

        let pid = child.id();
        if let Some(p) = pid {
            ctx.update_pid(p);
        }

        // Clone Arc for the background task
        let ctx_arc = Arc::clone(&ctx);
        let cancel_flag = ctx.cancel_flag.clone();
        let command_str = command.to_string();

        // Spawn streaming tasks
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();

        if let Some(s) = stdout {
            tokio::spawn(crate::tool_context::stream_output(s, ctx_arc.clone(), "stdout"));
        }
        if let Some(s) = stderr {
            tokio::spawn(crate::tool_context::stream_output(s, ctx_arc.clone(), "stderr"));
        }

        // Spawn background wait task (独立运行，不阻塞)
        tokio::spawn(async move {
            loop {
                if cancel_flag.load(std::sync::atomic::Ordering::SeqCst) {
                    // Cancelled, kill the process
                    let _ = child.kill().await;
                    ctx_arc.fail("Cancelled".to_string());
                    return;
                }
                match tokio::time::timeout(std::time::Duration::from_millis(100), child.wait()).await {
                    Ok(Ok(status)) => {
                        // Process completed, now mark as Completed
                        ctx_arc.complete(serde_json::json!({
                            "command": command_str,
                            "exit_code": status.code().unwrap_or(-1),
                            "success": status.success(),
                        }));
                        return;
                    }
                    Ok(Err(e)) => {
                        ctx_arc.fail(format!("Process error: {}", e));
                        return;
                    }
                    Err(_) => continue,  // timeout, keep waiting
                }
            }
        });

        // 立即返回，告诉 LLM 工具已在后台启动（但 status 保持 Running）
        tracing::info!("ShellTool: background command spawned, returning immediately");
        ctx.running_in_background(serde_json::json!({
            "command": command,
            "status": "running_in_background",
            "tool_context_id": ctx.id,
            "pid": pid,
            "message": "Command is running in background. Use tools.status to check progress.",
        }));
    }

    async fn execute_foreground(&self, command: &str, working_dir: &std::path::Path, timeout_secs: u64, ctx: Arc<ToolContext>, start: Instant) {
        tracing::info!("ShellTool.execute_foreground: spawning command='{}' in dir='{}'", command, working_dir.display());

        #[cfg(unix)]
        let mut child = tokio::process::Command::new("sh")
            .arg("-c")
            .arg(command)
            .current_dir(working_dir)
            .process_group(0)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn();

        #[cfg(windows)]
        let mut child = tokio::process::Command::new("cmd")
            .args(["/C", command])
            .current_dir(working_dir)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn();

        let mut child = match child {
            Ok(c) => {
                tracing::info!("ShellTool: child spawned successfully, pid={:?}", c.id());
                c
            }
            Err(e) => {
                tracing::error!("ShellTool: failed to spawn: {}", e);
                ctx.fail(format!("Failed to spawn: {}", e));
                return;
            }
        };

        if let Some(pid) = child.id() {
            ctx.update_pid(pid);
        }

        let stdout = child.stdout.take();
        let stderr = child.stderr.take();

        tracing::info!("ShellTool: stdout/stderr taken, spawning stream tasks");

        // Clone Arc (not ToolContext) to share the same instance across tasks
        let ctx_clone = Arc::clone(&ctx);

        // Spawn stream tasks (output goes to ctx.output_buffer via emit_output)
        if let Some(s) = stdout {
            tokio::spawn(Self::stream_foreground(s, ctx_clone.clone(), "stdout"));
        }
        if let Some(s) = stderr {
            tokio::spawn(Self::stream_foreground(s, ctx_clone.clone(), "stderr"));
        }

        tracing::info!("ShellTool: waiting for child process with timeout {}s", timeout_secs);
        let timeout_dur = std::time::Duration::from_secs(timeout_secs);
        let start_wait = Instant::now();

        // Polling loop: check for completion, timeout, cancel, and switch_to_background
        loop {
            // Check cancellation
            if ctx_clone.cancel_flag.load(std::sync::atomic::Ordering::SeqCst) {
                tracing::info!("ShellTool: cancelled, killing child");
                let _ = child.kill().await;
                ctx_clone.fail("Cancelled".to_string());
                return;
            }

            // Check switch to background
            if ctx_clone.switch_to_background_flag.load(std::sync::atomic::Ordering::SeqCst) {
                tracing::info!("ShellTool: switch_to_background requested");
                // Get pid before spawning (child will be moved)
                let pid = child.id();
                // Spawn background wait task
                let ctx_bg = Arc::clone(&ctx_clone);
                let command_str = command.to_string();
                tokio::spawn(async move {
                    loop {
                        if ctx_bg.cancel_flag.load(std::sync::atomic::Ordering::SeqCst) {
                            let _ = child.kill().await;
                            ctx_bg.fail("Cancelled".to_string());
                            return;
                        }
                        match tokio::time::timeout(std::time::Duration::from_millis(100), child.wait()).await {
                            Ok(Ok(status)) => {
                                ctx_bg.complete(serde_json::json!({
                                    "command": command_str,
                                    "exit_code": status.code().unwrap_or(-1),
                                    "success": status.success(),
                                }));
                                return;
                            }
                            Ok(Err(e)) => {
                                ctx_bg.fail(format!("Process error: {}", e));
                                return;
                            }
                            Err(_) => continue,
                        }
                    }
                });
                // Return immediately - tell LLM tool is now running in background
                ctx_clone.running_in_background(serde_json::json!({
                    "command": command,
                    "status": "switched_to_background",
                    "tool_context_id": ctx_clone.id,
                    "pid": pid,
                    "message": "Command switched to background mode.",
                }));
                tracing::info!("ShellTool: switched to background, returning immediately");
                return;
            }

            // Check timeout
            if start_wait.elapsed() >= timeout_dur {
                tracing::warn!("ShellTool: timeout, killing child");
                let _ = child.kill().await;
                ctx_clone.fail(format!("Timeout after {}s", timeout_secs));
                return;
            }

            // Try wait with short timeout
            match tokio::time::timeout(std::time::Duration::from_millis(100), child.wait()).await {
                Ok(Ok(status)) => {
                    // Process completed normally
                    tracing::info!("ShellTool: process exited with status={:?}", status);
                    // Output is already collected in ToolContext via emit_output()
                    let output = ctx_clone.get_output();
                    let stdout_truncated = truncate_output(&output);
                    ctx_clone.complete(serde_json::json!({
                        "command": command,
                        "exit_code": status.code().unwrap_or(-1),
                        "output_buffer": stdout_truncated,
                        "success": status.success(),
                        "duration_ms": start.elapsed().as_millis(),
                    }));
                    tracing::info!("ShellTool: ctx.complete() called");
                    return;
                }
                Ok(Err(e)) => {
                    tracing::error!("ShellTool: failed to wait: {}", e);
                    ctx_clone.fail(format!("Failed to wait: {}", e));
                    return;
                }
                Err(_) => {
                    // Timeout on wait - continue polling
                    // Sleep a bit to avoid busy loop
                    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                }
            }
        }
        tracing::info!("ShellTool.execute_foreground: finished");
    }

    async fn stream_foreground<S: tokio::io::AsyncRead + Unpin + Send>(stream: S, ctx: Arc<ToolContext>, stream_name: &'static str) -> String {
        tracing::info!("stream_foreground: started for {}", stream_name);
        let mut reader = AsyncBufReader::new(stream);
        let mut buf = String::new();
        let mut output = String::new();

        loop {
            buf.clear();
            match reader.read_line(&mut buf).await {
                Ok(0) => {
                    tracing::info!("stream_foreground: EOF for {}", stream_name);
                    break;
                }
                Ok(_) => {
                    tracing::info!("stream_foreground: read {} bytes from {}", buf.len(), stream_name);
                    output.push_str(&buf);
                    ctx.emit_output(stream_name, &buf);
                }
                Err(e) => {
                    tracing::warn!("stream_foreground: error reading {}: {}", stream_name, e);
                    break;
                }
            }
        }
        tracing::info!("stream_foreground: finished for {}, total output {} bytes", stream_name, output.len());
        output
    }
}

fn truncate_output(s: &str) -> String {
    if s.len() <= MAX_OUTPUT_SIZE {
        s.to_string()
    } else {
        let half = MAX_OUTPUT_SIZE / 2;
        let head_end = find_boundary(s, half);
        let tail_start = find_boundary(s, s.len() - half);
        format!("{}\n\n... [truncated] ...\n\n{}", &s[..head_end], &s[tail_start..])
    }
}

fn find_boundary(s: &str, target: usize) -> usize {
    let mut pos = target.min(s.len());
    while pos > 0 && !s.is_char_boundary(pos) { pos -= 1; }
    pos
}