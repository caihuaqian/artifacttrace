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
use crate::tool::ToolError;
use crate::bundled_node::{find_bundled_node_playwright_with_workspace, build_compatible_path, build_compatible_node_path};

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
    /// Workspace root for roots/list response
    workspace_root: Option<String>,
    /// Timeout for regular requests
    timeout: Duration,
    /// Timeout for initialize requests (longer, for first connection)
    init_timeout: Duration,
    /// ToolContext reference for unified process management (optional, may not be registered)
    tool_context: Option<Arc<crate::tool_context::ToolContext>>,
}

/// Load user's shell environment variables (PATH, etc.)
/// This is needed because GUI apps don't inherit shell profile settings.
///
/// Priority order:
/// 1. Bundled Node.js in node_playwright directory (CLI/打包部署)
/// 2. Bundled Node.js in app bundle (macOS app structure)
/// 3. Shell profile environment (fallback)
///
/// `workspace_root`: 优先从 `workspace_root/node_playwright` 查找打包的 Node/Playwright；
/// 为 `None` 时回退到可执行文件同目录。
fn load_shell_env(workspace_root: Option<&str>) -> HashMap<String, String> {
    let mut env = HashMap::new();

    tracing::info!("=== Loading Shell Environment (workspace_root={:?}) ===", workspace_root);

    // First, check for bundled Node.js in node_playwright directory (CLI/打包部署)
    let bundled_info = find_bundled_node_playwright_with_workspace(workspace_root.map(std::path::PathBuf::from));
    if bundled_info.found {
        tracing::info!("Found bundled Node.js at: {:?}", bundled_info.node_bin);
        tracing::info!("Found bundled Playwright at: {:?}", bundled_info.playwright_path);

        // Build PATH with bundled node prepended (兼容已有 PATH)
        let path = build_compatible_path(&bundled_info);
        // Build NODE_PATH with bundled playwright prepended (兼容已有 NODE_PATH)
        let node_path = build_compatible_node_path(&bundled_info);

        env.insert("PATH".to_string(), path.clone());
        env.insert("NODE_PATH".to_string(), node_path.clone());

        // Also set HOME
        let home = std::env::var("HOME").unwrap_or_else(|_| "/Users".to_string());
        env.insert("HOME".to_string(), home);

        tracing::info!("=== Bundled Node Environment Loaded ===");
        tracing::info!("PATH: {}", path);
        tracing::info!("NODE_PATH: {}", node_path);
        return env;
    }

    tracing::info!("No bundled Node.js found in node_playwright, checking app bundle...");

    // Second, check for bundled Node.js in the app bundle (macOS app structure)
    // This is typically at: <app>/Contents/MacOS/node/
    let exe_path = std::env::current_exe().unwrap_or_else(|_| std::path::PathBuf::from("/"));
    let app_dir = exe_path.parent().unwrap_or(std::path::Path::new("/"));
    let bundled_node_path = app_dir.join("node");

    if bundled_node_path.exists() {
        tracing::info!("Found bundled Node.js in app bundle at: {:?}", bundled_node_path);
        let bundled_npx = bundled_node_path.join("npx");
        let bundled_node_bin = bundled_node_path.join("node");

        if bundled_npx.exists() && bundled_node_bin.exists() {
            // Add bundled node to PATH
            let bundled_path = bundled_node_path.to_string_lossy().to_string();
            tracing::info!("Using bundled Node.js: {}", bundled_path);

            // Set PATH to include bundled node
            env.insert("PATH".to_string(), format!("{}:/usr/bin:/bin:/usr/sbin:/sbin", bundled_path));
            env.insert("NODE_PATH".to_string(), bundled_path);

            // Also set HOME
            let home = std::env::var("HOME").unwrap_or_else(|_| "/Users".to_string());
            env.insert("HOME".to_string(), home);

            tracing::info!("=== App Bundle Node Environment Loaded ===");
            tracing::info!("PATH: {}", env.get("PATH").unwrap());
            return env;
        }
    }

    tracing::info!("No bundled Node.js found, loading shell environment...");

    // Log the current minimal environment
    tracing::info!("Current minimal PATH: {}", std::env::var("PATH").unwrap_or_else(|_| "not set".to_string()));
    tracing::info!("Current HOME: {}", std::env::var("HOME").unwrap_or_else(|_| "not set".to_string()));
    tracing::info!("Current SHELL: {}", std::env::var("SHELL").unwrap_or_else(|_| "not set".to_string()));

    // Fallback: Try to get shell environment using the user's default shell
    // This captures PATH and other variables from ~/.zshrc, ~/.bash_profile, etc.
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".to_string());
    tracing::info!("Attempting to load environment from shell: {}", shell);

    let shell_result = std::process::Command::new("sh")
        .arg("-c")
        .arg(format!("{} -l -c 'env'", shell))
        .output();

    if let Ok(output) = shell_result {
        if output.status.success() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            tracing::info!("Shell env output ({} bytes):", stdout.len());
            for line in stdout.lines() {
                if let Some((key, value)) = line.split_once('=') {
                    env.insert(key.to_string(), value.to_string());
                    // Log important variables
                    if key == "PATH" || key == "HOME" || key == "SHELL" || key == "NODE_PATH" || key == "NVM_DIR" {
                        tracing::info!("  Loaded: {}={}", key, value);
                    }
                }
            }
            tracing::info!("Loaded {} environment variables from shell", env.len());
        } else {
            let stderr = String::from_utf8_lossy(&output.stderr);
            tracing::warn!("Failed to load shell env: {}", stderr);
        }
    } else {
        tracing::warn!("Could not execute shell to get environment");
    }

    // Also add common npm/node paths manually as fallback
    let current_path = env.get("PATH").cloned().unwrap_or_else(|| {
        std::env::var("PATH").unwrap_or_else(|_| "/usr/bin:/bin".to_string())
    });

    tracing::info!("PATH from shell (or fallback): {}", current_path);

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

    tracing::info!("Home directory: {}", home);

    // Combine paths - need to convert to owned Strings
    let mut all_paths: Vec<String> = current_path.split(':').map(|s| s.to_string()).collect();

    // Add system npm paths
    for p in npm_paths.iter() {
        if !all_paths.iter().any(|x| x == *p) {
            tracing::info!("  Adding npm path: {}", p);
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
                        tracing::info!("  Adding nvm path: {}", bin_path);
                        all_paths.push(bin_path);
                    }
                }
            }
        } else if std::path::Path::new(p).exists() {
            if !all_paths.iter().any(|x| x == p) {
                tracing::info!("  Adding home npm path: {}", p);
                all_paths.push(p.clone());
            }
        }
    }

    let new_path = all_paths.join(":");
    tracing::info!("=== Final Combined PATH ===");
    tracing::info!("{}", new_path);

    env.insert("PATH".to_string(), new_path);

    // Also ensure HOME is set
    if !env.contains_key("HOME") {
        env.insert("HOME".to_string(), home.clone());
        tracing::info!("Set HOME to: {}", home);
    }

    tracing::info!("=== Shell Environment Loaded ===");
    env
}

impl StdioTransport {
    /// Spawn a child process and create a stdio transport.
    ///
    /// # Arguments
    ///
    /// * `name` - Server name for logging.
    /// * `command` - The command to execute.
    /// * `args` - Command-line arguments.
    /// * `env` - Additional environment variables (will be merged with shell env).
    /// * `workspace_root` - Workspace root path for roots/list response.
    /// * `timeout` - Timeout for regular requests (default: 30 seconds).
    /// * `init_timeout` - Timeout for initialize requests (default: 60 seconds).
    pub async fn spawn(
        name: impl Into<String>,
        command: &str,
        args: Vec<String>,
        env: HashMap<String, String>,
        workspace_root: Option<String>,
        timeout: Duration,
        init_timeout: Duration,
    ) -> Result<Self, ToolError> {
        let server_name = name.into();

        // Log detailed spawn info
        tracing::info!(
            "[{}] Spawning stdio transport: command='{}', args={:?}, env_keys={:?}",
            server_name, command, args, env.keys().collect::<Vec<_>>()
        );

        // Load shell environment (PATH, etc.) for GUI apps
        let shell_env = load_shell_env(workspace_root.as_deref());

        // Merge user-provided env with shell env (user env takes precedence)
        let mut combined_env = shell_env.clone();
        for (key, value) in env.iter() {
            combined_env.insert(key.clone(), value.clone());
        }

        // Check if command exists in PATH
        let which_result = std::process::Command::new("sh")
            .arg("-c")
            .arg(format!("which {}", command))
            .envs(&combined_env)
            .output();

        // 特别处理 node 命令，显示使用的是打包的还是系统的
        let bundled_info = find_bundled_node_playwright_with_workspace(workspace_root.as_ref().map(std::path::PathBuf::from));
        if command == "node" && bundled_info.found {
            tracing::info!("[{}] Bundled Node.js location: {:?}", server_name, bundled_info.node_bin);
            tracing::info!("[{}] Bundled Node.js bin dir: {:?}", server_name, bundled_info.node_bin_dir);
            tracing::info!("[{}] Bundled Playwright NODE_PATH: {:?}", server_name, bundled_info.playwright_path);
        }

        match which_result {
            Ok(output) if output.status.success() => {
                let resolved_path = String::from_utf8_lossy(&output.stdout).trim().to_string();
                // 判断是否使用了打包的 node
                if command == "node" && bundled_info.found {
                    if resolved_path.contains("node_playwright") {
                        tracing::info!("[{}] ✓ Using BUNDLED Node.js: {}", server_name, resolved_path);
                    } else {
                        tracing::warn!("[{}] ⚠ Using SYSTEM Node.js: {} (bundled Node at {:?} was not selected)",
                            server_name, resolved_path, bundled_info.node_bin);
                    }
                }
                tracing::info!("[{}] Command '{}' resolved to: {}", server_name, command, resolved_path);
            }
            Ok(_) => {
                tracing::error!(
                    "[{}] Command '{}' not found in PATH! Combined PATH={}",
                    server_name, command,
                    combined_env.get("PATH").unwrap_or(&"not set".to_string())
                );
            }
            Err(e) => {
                tracing::warn!("[{}] Could not check PATH for '{}': {}", server_name, command, e);
            }
        }

        let mut cmd = Command::new(command);
        cmd.args(&args)
            .envs(&combined_env)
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

        tracing::info!(
            "[{}] Process spawned successfully (PID: {:?}), command: {}, args: {:?}",
            server_name, child.id(), command, args
        );

        // Register to ToolContextRegistry for unified process management
        let pid = child.id();
        let registry = crate::tool_context_registry::get_tool_context_registry();
        let tool_context: Option<Arc<crate::tool_context::ToolContext>> = if let Some(reg) = registry {
            let workspace_root_path = workspace_root.as_ref().map(|s| std::path::PathBuf::from(s));
            let ctx = crate::tool_context::ToolContext::new_for_mcp_stdio(
                &server_name,
                pid,
                command,
                args.clone(),
                workspace_root_path,
            );
            let ctx_arc = reg.register_sync(ctx);
            tracing::info!("[{}] Registered MCP stdio process to ToolContextRegistry: id={}", server_name, ctx_arc.id);
            Some(ctx_arc)
        } else {
            tracing::warn!("[{}] ToolContextRegistry not initialized, MCP process not tracked", server_name);
            None
        };

        let stdin = child.stdin.take().ok_or_else(|| {
            ToolError::ExecutionFailed(format!(
                "[{}] Failed to capture stdin of MCP server",
                server_name
            ))
        })?;

        // Wrap stdin in Arc<Mutex> for sharing with reader task
        let stdin_arc = Arc::new(Mutex::new(stdin));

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
        let reader_handle = spawn_jsonrpc_reader(reader, pending.clone(), stdin_arc.clone(), server_name.clone(), workspace_root.clone());

        let stderr_name = server_name.clone();
        let stderr_ctx = tool_context.clone();
        let stderr_handle = tokio::spawn(async move {
            use tokio::io::{AsyncBufReadExt, BufReader as TokioBufReader};

            tracing::info!("[{}] stderr reader task started", stderr_name);
            let reader = TokioBufReader::new(stderr);
            let mut lines = reader.lines();
            let mut stderr_count = 0u64;
            while let Ok(Some(line)) = lines.next_line().await {
                stderr_count += 1;
                tracing::info!("[{}] stderr line #{} ({} bytes): {}", stderr_name, stderr_count, line.len(), line);
                // Also write to ToolContext output_tail for unified viewing
                if let Some(ctx) = &stderr_ctx {
                    ctx.emit_output("stderr", &line);
                }
            }
            tracing::info!("[{}] stderr reader finished, total lines: {}", stderr_name, stderr_count);
        });

        Ok(Self {
            server_name,
            stdin: stdin_arc,
            pending,
            reader_handle: Mutex::new(Some(reader_handle)),
            stderr_handle: Mutex::new(Some(stderr_handle)),
            child: Arc::new(Mutex::new(child)),
            spawn_command: command.to_string(),
            spawn_args: args,
            spawn_env: env,
            workspace_root,
            timeout,
            init_timeout,
            tool_context,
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

        // Load shell environment for respawn
        let shell_env = load_shell_env(self.workspace_root.as_deref());

        // Merge with stored env (stored env takes precedence)
        let mut combined_env = shell_env.clone();
        for (key, value) in self.spawn_env.iter() {
            combined_env.insert(key.clone(), value.clone());
        }

        // Re-spawn the process
        let mut cmd = Command::new(&self.spawn_command);
        cmd.args(&self.spawn_args)
            .envs(&combined_env)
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

        // Update ToolContext PID if registered
        if let Some(ctx) = &self.tool_context {
            ctx.update_pid(child.id().unwrap_or(0));
            tracing::debug!("[{}] Updated ToolContext PID to {:?}", self.server_name, child.id());
        }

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
        let reader_handle = spawn_jsonrpc_reader(reader, self.pending.clone(), self.stdin.clone(), self.server_name.clone(), self.workspace_root.clone());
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
            None,  // workspace_root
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
            None,  // workspace_root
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
            None,  // workspace_root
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