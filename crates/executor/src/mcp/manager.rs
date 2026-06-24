//! MCP Manager - Global MCP client lifecycle management.
//!
//! This module provides a global MCP manager that:
//! - Pre-initializes MCP clients at application startup
//! - Caches tool lists for quick registration
//! - Manages client lifecycle (shutdown, reconnection)

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::RwLock;

use artifacttrace_core::config::{McpServerConfig, McpTransportConfig, Settings};

use super::client::McpClient;
use super::tool_wrapper::McpToolWrapper;
use crate::ToolRegistry;

/// Global MCP manager state.
pub struct McpManager {
    /// Initialized MCP clients by server name.
    clients: RwLock<HashMap<String, Arc<McpClient>>>,
    /// Cached tool info: server_name -> list of (tool_name, prefixed_name, description)
    tool_cache: RwLock<HashMap<String, Vec<CachedToolInfo>>>,
    /// Whether the manager has been initialized.
    initialized: RwLock<bool>,
}

/// Cached tool information for quick lookup.
#[derive(Debug, Clone)]
pub struct CachedToolInfo {
    /// Original tool name from MCP server.
    pub tool_name: String,
    /// Prefixed name (server_name_tool_name).
    pub prefixed_name: String,
    /// Tool description.
    pub description: String,
}

impl McpManager {
    /// Create a new MCP manager.
    pub fn new() -> Self {
        Self {
            clients: RwLock::new(HashMap::new()),
            tool_cache: RwLock::new(HashMap::new()),
            initialized: RwLock::new(false),
        }
    }

    /// Check if the manager has been initialized.
    pub async fn is_initialized(&self) -> bool {
        *self.initialized.read().await
    }

    /// Initialize MCP clients from settings.
    ///
    /// This should be called once at application startup.
    /// It connects to all enabled MCP servers and caches their tools.
    pub async fn initialize(&self, settings: &Settings) -> Result<(), String> {
        // Check if already initialized
        {
            let initialized = self.initialized.read().await;
            if *initialized {
                tracing::debug!("McpManager already initialized");
                return Ok(());
            }
        }

        let enabled_servers = settings.get_enabled_mcp_servers();
        if enabled_servers.is_empty() {
            tracing::info!("No MCP servers configured");
            let mut init = self.initialized.write().await;
            *init = true;
            return Ok(());
        }

        tracing::info!("Initializing {} MCP server(s)...", enabled_servers.len());

        let mut clients = self.clients.write().await;
        let mut tool_cache = self.tool_cache.write().await;

        // Extract workspace_root from settings
        let workspace_root = Some(settings.workspace_path.clone());

        for server_config in enabled_servers {
            match self.init_server(server_config, workspace_root.clone()).await {
                Ok((client, tools)) => {
                    let server_name = server_config.name.clone();
                    clients.insert(server_name.clone(), client);
                    tool_cache.insert(server_name, tools);
                }
                Err(e) => {
                    tracing::error!(
                        "[{}] Failed to initialize MCP server: {}",
                        server_config.name,
                        e
                    );
                    // Continue with other servers
                }
            }
        }

        let mut init = self.initialized.write().await;
        *init = true;

        tracing::info!(
            "McpManager initialized: {} server(s), {} tool(s) cached",
            clients.len(),
            tool_cache.values().map(|v| v.len()).sum::<usize>()
        );

        Ok(())
    }

    /// Initialize a single MCP server.
    async fn init_server(
        &self,
        config: &McpServerConfig,
        workspace_root: Option<String>,
    ) -> Result<(Arc<McpClient>, Vec<CachedToolInfo>), String> {
        tracing::info!(
            "[{}] Initializing MCP server (transport: {})",
            config.name,
            match &config.transport {
                McpTransportConfig::Http { url } => format!("http -> {}", url),
                McpTransportConfig::Stdio { command, args, .. } => {
                    format!("stdio -> {} {:?}", command, args)
                }
            }
        );

        // Create client
        let client = match &config.transport {
            McpTransportConfig::Http { url } => {
                tracing::debug!("[{}] Creating HTTP client for {}", config.name, url);
                McpClient::new_http(&config.name, url)
            }
            McpTransportConfig::Stdio { command, args, env } => {
                tracing::debug!("[{}] Spawning stdio process: {} {:?}", config.name, command, args);
                tracing::debug!(
                    "[{}] Timeout settings: init={}s, regular={}s",
                    config.name,
                    config.init_timeout_seconds,
                    config.timeout_seconds
                );
                let transport = super::StdioTransport::spawn(
                    &config.name,
                    command,
                    args.clone(),
                    env.clone(),
                    workspace_root,
                    Duration::from_secs(config.timeout_seconds),
                    Duration::from_secs(config.init_timeout_seconds),
                )
                .await
                .map_err(|e| format!("Failed to spawn stdio transport: {}", e))?;

                McpClient::new_with_transport(&config.name, Arc::new(transport))
            }
        };

        let client = Arc::new(client);

        // Initialize connection
        tracing::debug!("[{}] Sending initialize request...", config.name);
        client
            .initialize()
            .await
            .map_err(|e| format!("Failed to initialize: {}", e))?;

        // List and cache tools
        tracing::debug!("[{}] Listing tools...", config.name);
        let tools = client
            .list_tools()
            .await
            .map_err(|e| format!("Failed to list tools: {}", e))?;

        let cached_tools: Vec<CachedToolInfo> = tools
            .iter()
            .map(|t| CachedToolInfo {
                tool_name: t.name.clone(),
                prefixed_name: format!("{}_{}", config.name, t.name),
                description: t.description.clone(),
            })
            .collect();

        tracing::info!(
            "[{}] MCP server initialized successfully with {} tool(s): {}",
            config.name,
            cached_tools.len(),
            cached_tools.iter().map(|t| &t.prefixed_name).cloned().collect::<Vec<_>>().join(", ")
        );

        Ok((client, cached_tools))
    }

    /// Add a single MCP server dynamically (from persistent_services.json).
    ///
    /// This method is used by persistent_services.rs to start MCP servers
    /// that are not in settings.json but in persistent_services.json.
    pub async fn add_server(
        &self,
        config: &McpServerConfig,
        workspace_root: Option<String>,
    ) -> Result<(), String> {
        let mut clients = self.clients.write().await;
        let mut tool_cache = self.tool_cache.write().await;

        // Check if already exists
        if clients.contains_key(&config.name) {
            return Err(format!("Server '{}' already exists", config.name));
        }

        // Initialize the server
        let (client, tools) = self.init_server(config, workspace_root).await?;

        let tools_count = tools.len();

        clients.insert(config.name.clone(), client);
        tool_cache.insert(config.name.clone(), tools);

        tracing::info!(
            "Added MCP server '{}' with {} tool(s)",
            config.name,
            tools_count
        );

        Ok(())
    }

    /// Remove a single MCP server.
    ///
    /// Used by persistent_services.rs to stop/remove MCP servers.
    pub async fn remove_server(&self, server_name: &str) -> Result<(), String> {
        let mut clients = self.clients.write().await;
        let mut tool_cache = self.tool_cache.write().await;

        if let Some(client) = clients.remove(server_name) {
            // Shutdown the client
            let _ = client.shutdown().await;
            tool_cache.remove(server_name);
            tracing::info!("Removed MCP server '{}'", server_name);
            Ok(())
        } else {
            Err(format!("Server '{}' not found", server_name))
        }
    }

    /// Register all MCP tools with the tool registry.
    ///
    /// This uses the cached tool list for quick registration.
    pub async fn register_tools(&self, registry: &Arc<ToolRegistry>) -> Result<(), String> {
        let clients = self.clients.read().await;

        for (server_name, client) in clients.iter() {
            // Get tools from client's cache
            let tools = client
                .list_tools()
                .await
                .map_err(|e| format!("[{}] Failed to get tools: {}", server_name, e))?;

            for tool in tools {
                let wrapper = McpToolWrapper::new(tool, server_name, client.clone());
                registry.register(Arc::new(wrapper)).await;
            }
        }

        tracing::debug!(
            "Registered MCP tools from {} server(s)",
            clients.len()
        );

        Ok(())
    }

    /// Get a cached tool info by server name.
    pub async fn get_cached_tools(&self, server_name: &str) -> Option<Vec<CachedToolInfo>> {
        let cache = self.tool_cache.read().await;
        cache.get(server_name).cloned()
    }

    /// Get all cached tool info.
    pub async fn get_all_cached_tools(&self) -> HashMap<String, Vec<CachedToolInfo>> {
        self.tool_cache.read().await.clone()
    }

    /// Get list of connected server names.
    pub async fn get_server_names(&self) -> Vec<String> {
        self.clients.read().await.keys().cloned().collect()
    }

    /// Get MCP client by server name.
    pub async fn get_client(&self, server_name: &str) -> Option<Arc<McpClient>> {
        self.clients.read().await.get(server_name).cloned()
    }

    /// Shutdown all MCP clients.
    pub async fn shutdown(&self) {
        tracing::info!("Shutting down MCP clients...");

        let clients = self.clients.read().await;
        for (name, client) in clients.iter() {
            if let Err(e) = client.shutdown().await {
                tracing::warn!("[{}] Failed to shutdown MCP client: {}", name, e);
            } else {
                tracing::debug!("[{}] MCP client shut down", name);
            }
        }

        let mut init = self.initialized.write().await;
        *init = false;

        tracing::info!("MCP clients shut down");
    }

    /// Reinitialize a specific server.
    pub async fn reinitialize_server(&self, server_name: &str, settings: &Settings) -> Result<(), String> {
        let server_config = settings
            .get_mcp_server(server_name)
            .ok_or_else(|| format!("Server '{}' not found in settings", server_name))?;

        // Remove existing client
        {
            let mut clients = self.clients.write().await;
            if let Some(old_client) = clients.remove(server_name) {
                if let Err(e) = old_client.shutdown().await {
                    tracing::warn!("[{}] Failed to shutdown old client: {}", server_name, e);
                }
            }
        }

        // Initialize new client
        let workspace_root = Some(settings.workspace_path.clone());
        let (client, tools) = self.init_server(server_config, workspace_root).await?;

        // Store new client
        {
            let mut clients = self.clients.write().await;
            let mut tool_cache = self.tool_cache.write().await;
            clients.insert(server_name.to_string(), client);
            tool_cache.insert(server_name.to_string(), tools);
        }

        Ok(())
    }

    /// Reload all MCP servers from new settings.
    ///
    /// This shuts down all current clients, clears cache, and reinitializes.
    pub async fn reload(&self, settings: &Settings) -> Result<(), String> {
        tracing::info!("Reloading MCP manager with new settings...");

        // 1. Shutdown all clients
        self.shutdown().await;

        // 2. Clear cache
        {
            let mut clients = self.clients.write().await;
            clients.clear();
            let mut cache = self.tool_cache.write().await;
            cache.clear();
        }

        // 3. Reset initialization flag
        {
            let mut init = self.initialized.write().await;
            *init = false;
        }

        // 4. Reinitialize from new settings
        self.initialize(settings).await?;

        tracing::info!("MCP manager reload completed");
        Ok(())
    }
}

impl Default for McpManager {
    fn default() -> Self {
        Self::new()
    }
}

/// Global MCP manager instance.
static MCP_MANAGER: std::sync::OnceLock<McpManager> = std::sync::OnceLock::new();

/// Get the global MCP manager.
pub fn get_mcp_manager() -> &'static McpManager {
    MCP_MANAGER.get_or_init(McpManager::new)
}

/// Reload all MCP servers from settings (convenience function).
pub async fn reload_all(settings: &Settings) -> Result<(), String> {
    get_mcp_manager().reload(settings).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cached_tool_info() {
        let info = CachedToolInfo {
            tool_name: "read_file".to_string(),
            prefixed_name: "filesystem_read_file".to_string(),
            description: "Read a file".to_string(),
        };

        assert_eq!(info.tool_name, "read_file");
        assert_eq!(info.prefixed_name, "filesystem_read_file");
    }

    #[tokio::test]
    async fn test_manager_creation() {
        let manager = McpManager::new();
        assert!(!manager.is_initialized().await);
    }

    #[tokio::test]
    async fn test_initialize_empty() {
        let manager = McpManager::new();
        let settings = Settings::default();

        manager.initialize(&settings).await.unwrap();
        assert!(manager.is_initialized().await);

        let servers = manager.get_server_names().await;
        assert!(servers.is_empty());
    }
}