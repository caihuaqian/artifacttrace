//! Stdio transport for MCP servers.
//!
//! Spawns a child process and communicates via stdin/stdout using
//! newline-delimited JSON-RPC.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use tokio::io::BufReader;
use tokio::process::{Child, Command};
use tokio::sync::{Mutex, oneshot};
use tokio::task::JoinHandle;

use super::protocol::{McpRequest, McpResponse};
use super::transport::{McpTransport, spawn_jsonrpc_reader, stream_transport_send};
use crate::runner::tool::ToolError;

/// MCP transport that communicates with a child process over stdin/stdout.
///
/// The child process is spawned with piped stdin/stdout/stderr. Requests are
/// written as newline-delimited JSON to stdin, and responses are read from
/// stdout by a background reader task.
pub struct StdioTransport {
    server_name: String,
    stdin: Arc<Mutex<tokio::process::ChildStdin>>,
    pending: Arc<Mutex<HashMap<u64, oneshot::Sender<McpResponse>>>>,
    reader_handle: Mutex<Option<JoinHandle<()>>>,
    stderr_handle: Mutex<Option<JoinHandle<()>>>,
    child: Arc<Mutex<Child>>,
    /// Spawn parameters for restart
    spawn_command: String,
    spawn_args: Vec<String>,
    spawn_env: HashMap<String, String>,
    /// Timeout for regular requests
    timeout: Duration,
    /// Timeout for initialize requests (longer, for first connection)
    init_timeout: Duration,
}

impl StdioTransport {
    /// Spawn a child process and create a stdio transport.
    ///
    /// # Arguments
    ///
    /// * `name` - Server name for logging.
    /// * `command` - The command to execute.
    /// * `args` - Command-line arguments.
    /// * `env` - Additional environment variables.
    /// * `timeout` - Timeout for regular requests (default: 30 seconds).
    /// * `init_timeout` - Timeout for initialize requests (default: 60 seconds).
    pub async fn spawn(
        name: impl Into<String>,
        command: &str,
        args: Vec<String>,
        env: HashMap<String, String>,
        timeout: Duration,
        init_timeout: Duration,
    ) -> Result<Self, ToolError> {
        let server_name = name.into();

        // Log detailed spawn info
        tracing::info!(
            "[{}] Spawning stdio transport: command='{}', args={:?}, env_keys={:?}",
            server_name, command, args, env.keys().collect::<Vec<_>>()
        );

        // Check if command exists in PATH
        let which_result = std::process::Command::new("which")
            .arg(command)
            .output();

        match which_result {
            Ok(output) if output.status.success() => {
                let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
                tracing::info!("[{}] Command '{}' found at: {}", server_name, command, path);
            }
            Ok(_) => {
                tracing::error!(
                    "[{}] Command '{}' not found in PATH! PATH={}",
                    server_name, command,
                    std::env::var("PATH").unwrap_or_else(|_| "not set".to_string())
                );
            }
            Err(e) => {
                tracing::warn!("[{}] Could not check PATH for '{}': {}", server_name, command, e);
            }
        }

        let mut cmd = Command::new(command);
        cmd.args(&args)
            .envs(&env)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());

        tracing::debug!("[{}] Executing: {} {:?}", server_name, command, args);

        let mut child = cmd.spawn().map_err(|e| {
            tracing::error!(
                "[{}] Failed to spawn '{}': {} (os error {:?})",
                server_name, command, e, e.raw_os_error()
            );
            ToolError::ExecutionFailed(format!(
                "[{}] Failed to spawn MCP server '{}': {}",
                server_name, command, e
            ))
        })?;

        tracing::info!("[{}] Process spawned successfully (PID: {:?})", server_name, child.id());

        let stdin = child.stdin.take().ok_or_else(|| {
            ToolError::ExecutionFailed(format!(
                "[{}] Failed to capture stdin of MCP server",
                server_name
            ))
        })?;

        let stdout = child.stdout.take().ok_or_else(|| {
            ToolError::ExecutionFailed(format!(
                "[{}] Failed to capture stdout of MCP server",
                server_name
            ))
        })?;

        let stderr = child.stderr.take().ok_or_else(|| {
            ToolError::ExecutionFailed(format!(
                "[{}] Failed to capture stderr of MCP server",
                server_name
            ))
        })?;

        let pending: Arc<Mutex<HashMap<u64, oneshot::Sender<McpResponse>>>> =
            Arc::new(Mutex::new(HashMap::new()));

        let reader = BufReader::new(stdout);
        let reader_handle = spawn_jsonrpc_reader(reader, pending.clone(), server_name.clone());

        let stderr_name = server_name.clone();
        let stderr_handle = tokio::spawn(async move {
            use tokio::io::{AsyncBufReadExt, BufReader as TokioBufReader};

            let reader = TokioBufReader::new(stderr);
            let mut lines = reader.lines();
            while let Ok(Some(line)) = lines.next_line().await {
                tracing::debug!("[{}] stderr: {}", stderr_name, line);
            }
        });

        Ok(Self {
            server_name,
            stdin: Arc::new(Mutex::new(stdin)),
            pending,
            reader_handle: Mutex::new(Some(reader_handle)),
            stderr_handle: Mutex::new(Some(stderr_handle)),
            child: Arc::new(Mutex::new(child)),
            spawn_command: command.to_string(),
            spawn_args: args,
            spawn_env: env,
            timeout,
            init_timeout,
        })
    }

    /// Get the server name.
    pub fn server_name(&self) -> &str {
        &self.server_name
    }

    /// Kill the child process and re-spawn it.
    async fn respawn(&self) -> Result<(), ToolError> {
        tracing::info!("[{}] Respawning MCP server...", self.server_name);

        // Kill existing child process
        {
            let mut child = self.child.lock().await;
            let _ = child.kill().await;
        }

        // Abort existing reader tasks
        if let Some(handle) = self.reader_handle.lock().await.take() {
            handle.abort();
        }
        if let Some(handle) = self.stderr_handle.lock().await.take() {
            handle.abort();
        }

        // Clear pending requests
        {
            let mut pending = self.pending.lock().await;
            pending.clear();
        }

        // Re-spawn the process
        let mut cmd = Command::new(&self.spawn_command);
        cmd.args(&self.spawn_args)
            .envs(&self.spawn_env)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());

        let mut child = cmd.spawn().map_err(|e| {
            ToolError::ExecutionFailed(format!(
                "[{}] Failed to respawn MCP server '{}': {}",
                self.server_name, self.spawn_command, e
            ))
        })?;

        tracing::info!("[{}] Process re-spawned (PID: {:?})", self.server_name, child.id());

        let stdin = child.stdin.take().ok_or_else(|| {
            ToolError::ExecutionFailed(format!(
                "[{}] Failed to capture stdin of MCP server",
                self.server_name
            ))
        })?;

        let stdout = child.stdout.take().ok_or_else(|| {
            ToolError::ExecutionFailed(format!(
                "[{}] Failed to capture stdout of MCP server",
                self.server_name
            ))
        })?;

        let stderr = child.stderr.take().ok_or_else(|| {
            ToolError::ExecutionFailed(format!(
                "[{}] Failed to capture stderr of MCP server",
                self.server_name
            ))
        })?;

        // Update stdin
        {
            let mut stdin_guard = self.stdin.lock().await;
            *stdin_guard = stdin;
        }

        // Spawn new reader tasks
        let reader = BufReader::new(stdout);
        let reader_handle = spawn_jsonrpc_reader(reader, self.pending.clone(), self.server_name.clone());
        *self.reader_handle.lock().await = Some(reader_handle);

        let stderr_name = self.server_name.clone();
        let stderr_handle = tokio::spawn(async move {
            use tokio::io::{AsyncBufReadExt, BufReader as TokioBufReader};
            let reader = TokioBufReader::new(stderr);
            let mut lines = reader.lines();
            while let Ok(Some(line)) = lines.next_line().await {
                tracing::debug!("[{}] stderr: {}", stderr_name, line);
            }
        });
        *self.stderr_handle.lock().await = Some(stderr_handle);

        // Update child
        {
            let mut child_guard = self.child.lock().await;
            *child_guard = child;
        }

        tracing::info!("[{}] MCP server re-spawned successfully", self.server_name);
        Ok(())
    }
}

#[async_trait]
impl McpTransport for StdioTransport {
    async fn send(
        &self,
        request: &McpRequest,
        _headers: &HashMap<String, String>,
    ) -> Result<McpResponse, ToolError> {
        // Use longer init_timeout for initialize and tools/list requests
        // These requests need more time, especially for browser extension initialization
        let is_init_request = request.method == "initialize"
            || request.method == "tools/list"
            || request.method == "notifications/initialized";
        let timeout = if is_init_request {
            self.init_timeout
        } else {
            self.timeout
        };

        stream_transport_send(
            &self.stdin,
            &self.pending,
            request,
            &self.server_name,
            timeout,
        )
        .await
    }

    async fn shutdown(&self) -> Result<(), ToolError> {
        // Kill the child process
        {
            let mut child = self.child.lock().await;
            let _ = child.kill().await;
        }

        // Abort reader tasks
        if let Some(handle) = self.reader_handle.lock().await.take() {
            handle.abort();
        }
        if let Some(handle) = self.stderr_handle.lock().await.take() {
            handle.abort();
        }

        // Drain pending requests
        {
            let mut pending = self.pending.lock().await;
            pending.clear();
        }

        tracing::debug!("[{}] Stdio transport shut down", self.server_name);
        Ok(())
    }

    async fn cancel_and_reset(&self) -> Result<(), ToolError> {
        tracing::info!("[{}] Cancel requested, killing and re-spawning MCP server", self.server_name);
        self.respawn().await
    }

    fn supports_http_features(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_spawn_nonexistent_command_fails() {
        let env = HashMap::new();
        let result = StdioTransport::spawn(
            "test",
            "this-command-does-not-exist-test",
            vec![],
            env,
            Duration::from_secs(30),
            Duration::from_secs(60),
        )
        .await;

        let err = result.err().expect("should be an error").to_string();
        assert!(
            err.contains("Failed to spawn"),
            "Error should mention spawn failure: {}",
            err
        );
    }

    #[tokio::test]
    async fn test_spawn_and_shutdown() {
        // Use 'cat' as a simple test server (available on most Unix systems)
        let env = HashMap::new();
        let transport = StdioTransport::spawn(
            "test-cat",
            "cat",
            vec![],
            env,
            Duration::from_secs(30),
            Duration::from_secs(60),
        )
        .await
        .expect("cat should be available");

        // Verify shutdown completes without error
        transport.shutdown().await.expect("shutdown should succeed");
    }

    #[tokio::test]
    async fn test_pending_empty_after_shutdown() {
        let env = HashMap::new();
        let transport = StdioTransport::spawn(
            "test-cat",
            "cat",
            vec![],
            env,
            Duration::from_secs(30),
            Duration::from_secs(60),
        )
        .await
        .expect("cat should be available");

        transport.shutdown().await.expect("shutdown should succeed");

        let pending = transport.pending.lock().await;
        assert!(pending.is_empty());
    }
}