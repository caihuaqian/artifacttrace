//! MCP factory for creating clients from configuration.

use std::sync::Arc;
use std::time::Duration;

use artifacttrace_core::config::{McpServerConfig, McpTransportConfig};

use super::client::McpClient;
use super::stdio_transport::StdioTransport;
use crate::tool::ToolError;

/// Create an MCP client from server configuration.
pub async fn create_client_from_config(config: &McpServerConfig, workspace_root: Option<String>) -> Result<McpClient, ToolError> {
    match &config.transport {
        McpTransportConfig::Http { url } => {
            tracing::info!("[{}] Creating HTTP MCP client for {}", config.name, url);
            Ok(McpClient::new_http(&config.name, url))
        }
        McpTransportConfig::Stdio { command, args, env } => {
            tracing::info!(
                "[{}] Creating Stdio MCP client: {} {:?}",
                config.name,
                command,
                args
            );
            tracing::info!(
                "[{}] Timeout settings: init={}s, regular={}s",
                config.name,
                config.init_timeout_seconds,
                config.timeout_seconds
            );
            let transport = StdioTransport::spawn(
                &config.name,
                command,
                args.clone(),
                env.clone(),
                workspace_root,
                Duration::from_secs(config.timeout_seconds),
                Duration::from_secs(config.init_timeout_seconds),
            )
            .await?;

            Ok(McpClient::new_with_transport(&config.name, Arc::new(transport)))
        }
    }
}

/// Initialize and register MCP tools from settings.
///
/// This function:
/// 1. Reads MCP server configurations from settings
/// 2. Creates clients for each enabled server
/// 3. Initializes each client (handshake)
/// 4. Lists tools and creates wrappers
/// 5. Registers wrappers with the registry
pub async fn register_mcp_tools(
    registry: &Arc<crate::ToolRegistry>,
    settings: &artifacttrace_core::config::Settings,
    mcp_clients: &Arc<tokio::sync::RwLock<Vec<Arc<McpClient>>>>,
) -> Result<(), String> {
    let enabled_servers = settings.get_enabled_mcp_servers();

    if enabled_servers.is_empty() {
        tracing::info!("No MCP servers configured or enabled");
        return Ok(());
    }

    tracing::info!("Initializing {} MCP server(s)...", enabled_servers.len());

    let mut clients = mcp_clients.write().await;

    for server_config in enabled_servers {
        // Create client
        let client = match create_client_from_config(server_config, Some(settings.workspace_path.clone())).await {
            Ok(c) => c,
            Err(e) => {
                tracing::error!(
                    "[{}] Failed to create MCP client: {}",
                    server_config.name,
                    e
                );
                continue;
            }
        };

        let client = Arc::new(client);

        // Initialize
        if let Err(e) = client.initialize().await {
            tracing::error!(
                "[{}] Failed to initialize MCP client: {}",
                server_config.name,
                e
            );
            continue;
        }

        // List tools
        let tools = match client.list_tools().await {
            Ok(t) => t,
            Err(e) => {
                tracing::error!(
                    "[{}] Failed to list tools: {}",
                    server_config.name,
                    e
                );
                continue;
            }
        };

        tracing::info!(
            "[{}] Found {} MCP tools",
            server_config.name,
            tools.len()
        );

        // Register tools
        for tool in tools {
            let wrapper = super::McpToolWrapper::new(tool, &server_config.name, client.clone());
            registry.register(Arc::new(wrapper)).await;
        }

        // Store client for lifecycle management
        clients.push(client);
    }

    tracing::info!("MCP tools registered: {} client(s) active", clients.len());
    Ok(())
}

/// Shutdown all MCP clients.
pub async fn shutdown_mcp_clients(mcp_clients: &Arc<tokio::sync::RwLock<Vec<Arc<McpClient>>>>) {
    let clients = mcp_clients.read().await;

    for client in clients.iter() {
        if let Err(e) = client.shutdown().await {
            tracing::warn!("[{}] Failed to shutdown MCP client: {}", client.server_name(), e);
        } else {
            tracing::debug!("[{}] MCP client shut down", client.server_name());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use artifacttrace_core::config::{McpServerConfig, McpTransportConfig, Settings};
    use std::collections::HashMap;

    #[test]
    fn test_get_enabled_servers_empty() {
        let settings = Settings::default();
        let enabled = settings.get_enabled_mcp_servers();
        assert!(enabled.is_empty());
    }

    #[test]
    fn test_get_enabled_servers() {
        let mut settings = Settings::default();
        settings.mcp_servers = vec![
            McpServerConfig {
                name: "server1".to_string(),
                transport: McpTransportConfig::Http {
                    url: "http://localhost:8080".to_string(),
                },
                enabled: true,
                init_timeout_seconds: 60,
                timeout_seconds: 30,
            },
            McpServerConfig {
                name: "server2".to_string(),
                transport: McpTransportConfig::Http {
                    url: "http://localhost:8081".to_string(),
                },
                enabled: false,
                init_timeout_seconds: 60,
                timeout_seconds: 30,
            },
        ];

        let enabled = settings.get_enabled_mcp_servers();
        assert_eq!(enabled.len(), 1);
        assert_eq!(enabled[0].name, "server1");
    }
}