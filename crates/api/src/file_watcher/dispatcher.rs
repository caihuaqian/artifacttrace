//! Event dispatcher - dispatches file events to RunRegistry and handles hot reload

use std::sync::Arc;

use tokio::sync::mpsc;
use tracing::{info, warn, error, debug};

use artifacttrace_workspace::{FileChangeEvent, FileChangeCategory, FileChangeType};
use crate::run_registry::get_run_registry;
use crate::config::{reload_settings, get_workspace_root};
use crate::agent_registry::{reload_agent, remove_agent};

/// Event dispatcher - receives file change events and dispatches to subscribers
pub struct EventDispatcher {
    /// Event receiver
    event_rx: mpsc::Receiver<FileChangeEvent>,
    /// Run registry reference
    registry: Arc<crate::run_registry::RunRegistry>,
}

impl EventDispatcher {
    /// Create new dispatcher
    pub fn new(event_rx: mpsc::Receiver<FileChangeEvent>) -> Self {
        Self {
            event_rx,
            registry: get_run_registry(),
        }
    }

    /// Run the dispatcher loop
    pub async fn run(mut self) {
        info!("Event dispatcher started");

        while let Some(event) = self.event_rx.recv().await {
            self.handle_event(event);
        }

        info!("Event dispatcher stopped");
    }

    /// Handle a single file change event
    fn handle_event(&self, event: FileChangeEvent) {
        // Log file change detection (DEBUG level to reduce noise)
        debug!("File change detected: category={:?}, task_id={}, path={}, change_type={:?}",
            event.category, event.task_id, event.path, event.change_type);

        match event.category {
            FileChangeCategory::TaskFile => {
                // Existing logic: notify task subscribers
                if !event.task_id.is_empty() {
                    self.notify_task_subscribers(&event);
                }
            }
            FileChangeCategory::AgentConfig => {
                // Handle agent config changes
                self.handle_agent_config_event(&event);
            }
            FileChangeCategory::SettingsConfig => {
                // Handle settings changes
                self.handle_settings_event(&event);
            }
        }
    }

    /// Notify task subscribers about file change
    fn notify_task_subscribers(&self, event: &FileChangeEvent) {
        let registry = self.registry.clone();
        let task_id = event.task_id.clone();
        let path = event.path.clone();
        let change_type_str = serde_json::to_string(&event.change_type).unwrap_or_else(|_| "\"modified\"".to_string());

        tokio::spawn(async move {
            // Accumulate side_effect to running runs and broadcast to frontend subscribers
            registry.notify_file_changed(&task_id, &path, &change_type_str).await;
        });
    }

    /// Handle agent config file changes (agent.json, AGENTS.md, TOOLS.md)
    fn handle_agent_config_event(&self, event: &FileChangeEvent) {
        // Extract agent_id from path: "agents/{agentId}/agent.json"
        let agent_id = event.path
            .split('/')
            .nth(1)
            .unwrap_or("");

        if agent_id.is_empty() {
            warn!("Failed to extract agent_id from path: {}", event.path);
            return;
        }

        let workspace_root = get_workspace_root();
        let agent_id_clone = agent_id.to_string();

        match event.change_type {
            FileChangeType::Created | FileChangeType::Modified => {
                // Reload agent cache
                info!("Reloading agent {} due to file change: {}", agent_id, event.path);
                tokio::spawn(async move {
                    if let Err(e) = reload_agent(&agent_id_clone, &workspace_root) {
                        error!("Failed to reload agent {}: {}", agent_id_clone, e);
                    }
                });
            }
            FileChangeType::Deleted => {
                // Remove agent from cache
                info!("Removing agent {} due to file deletion", agent_id);
                tokio::spawn(async move {
                    remove_agent(&agent_id_clone);
                });
            }
        }
    }

    /// Handle settings.json changes
    fn handle_settings_event(&self, event: &FileChangeEvent) {
        info!("Settings file changed: {}, triggering reload", event.path);

        tokio::spawn(async move {
            // Reload settings
            if let Err(e) = reload_settings() {
                error!("Failed to reload settings: {}", e);
                return;
            }

            // Reload MCP manager with new settings
            if let Some(settings) = crate::config::get_settings() {
                use artifacttrace_executor::mcp::manager::get_mcp_manager;

                info!("Reloading MCP servers after settings change");
                let mcp_manager = get_mcp_manager();
                if let Err(e) = mcp_manager.reload(&settings).await {
                    error!("Failed to reload MCP servers: {}", e);
                } else {
                    info!("MCP servers reloaded successfully");
                }
            }
        });
    }
}