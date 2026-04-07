//! Shell command execution tool.

use std::time::Instant;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;

use crate::runner::tool::{Tool, ToolError, ToolOutput, require_str, optional_str};
use crate::runner::RunnerContext;

/// Maximum output size (64KB)
const MAX_OUTPUT_SIZE: usize = 64 * 1024;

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

#[async_trait]
impl Tool for ShellTool {
    fn name(&self) -> &str {
        "shell"
    }

    fn description(&self) -> &str {
        "Execute a shell command. Use with caution as it can run any command on the system."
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
                    "description": "Timeout in seconds (default: 30, max: 300)"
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
        std::time::Duration::from_secs(300)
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
        let timeout_secs = optional_str(&params, "timeout")
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(30)
            .min(300);

        let working_dir = if let Some(cwd) = optional_str(&params, "cwd") {
            ctx.resolve_path(cwd)
        } else {
            // Default to task_dir if set, otherwise workspace_root
            ctx.task_dir.clone().unwrap_or_else(|| ctx.workspace_root.clone())
        };

        tracing::info!(command, cwd = %working_dir.display(), timeout = timeout_secs, "Executing shell command");

        // Spawn the process with process group for proper termination (Unix only)
        #[cfg(unix)]
        let mut child = tokio::process::Command::new("sh")
            .arg("-c")
            .arg(command)
            .current_dir(&working_dir)
            .process_group(0)  // Create new process group for proper termination
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .map_err(|e| ToolError::ExecutionFailed(format!("Failed to spawn command: {}", e)))?;

        #[cfg(windows)]
        let mut child = tokio::process::Command::new("cmd")
            .args(["/C", command])
            .current_dir(&working_dir)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .map_err(|e| ToolError::ExecutionFailed(format!("Failed to spawn command: {}", e)))?;

        // Store PID for cancellation
        let pid = child.id();
        if let Some(pid) = pid {
            let mut pid_guard = self.current_pid.lock().unwrap();
            *pid_guard = Some(pid);
        }

        // Wait for the process with timeout
        let timeout_dur = std::time::Duration::from_secs(timeout_secs);
        let wait_result = tokio::time::timeout(timeout_dur, child.wait()).await;

        // Clear PID after completion
        {
            let mut pid_guard = self.current_pid.lock().unwrap();
            *pid_guard = None;
        }

        let status = match wait_result {
            Ok(Ok(status)) => status,
            Ok(Err(e)) => return Err(ToolError::ExecutionFailed(format!("Failed to wait for command: {}", e))),
            Err(_) => {
                // Timeout - kill the process
                if let Err(e) = child.kill().await {
                    tracing::warn!("Failed to kill timed-out process: {}", e);
                }
                return Err(ToolError::Timeout(timeout_dur));
            }
        };

        // Now read stdout and stderr (pipes are still available)
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();

        let stdout_content = if let Some(mut stdout) = stdout {
            let mut buf = Vec::new();
            use tokio::io::AsyncReadExt;
            let _ = stdout.read_to_end(&mut buf).await;
            String::from_utf8_lossy(&buf).to_string()
        } else {
            String::new()
        };

        let stderr_content = if let Some(mut stderr) = stderr {
            let mut buf = Vec::new();
            use tokio::io::AsyncReadExt;
            let _ = stderr.read_to_end(&mut buf).await;
            String::from_utf8_lossy(&buf).to_string()
        } else {
            String::new()
        };

        let duration = start.elapsed();

        // Truncate output if too large (preserve head and tail)
        let stdout_truncated = truncate_output(&stdout_content);
        let stderr_truncated = truncate_output(&stderr_content);

        Ok(ToolOutput::success(
            serde_json::json!({
                "command": command,
                "exit_code": status.code().unwrap_or(-1),
                "stdout": stdout_truncated,
                "stderr": stderr_truncated,
                "success": status.success(),
                "duration_ms": duration.as_millis()
            }),
            duration,
        ))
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