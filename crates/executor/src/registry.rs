//! Tool registry for managing available tools.

use std::collections::HashMap;
use std::sync::Arc;

use tokio::sync::RwLock;

use artifacttrace_core::ToolPermissions;
use artifacttrace_llm::ToolDefinition;

use super::tool::Tool;

/// Registry of available tools.
pub struct ToolRegistry {
    tools: RwLock<HashMap<String, Arc<dyn Tool>>>,
}

impl ToolRegistry {
    /// Create a new empty registry.
    pub fn new() -> Self {
        Self {
            tools: RwLock::new(HashMap::new()),
        }
    }

    /// Register a tool.
    pub async fn register(&self, tool: Arc<dyn Tool>) {
        let name = tool.name().to_string();
        self.tools.write().await.insert(name.clone(), tool);
        tracing::debug!("Registered tool: {}", name);
    }

    /// Register a tool (sync version for initialization).
    pub fn register_sync(&self, tool: Arc<dyn Tool>) {
        let name = tool.name().to_string();
        if let Ok(mut tools) = self.tools.try_write() {
            tools.insert(name.clone(), tool);
            tracing::debug!("Registered tool: {}", name);
        }
    }

    /// Get a tool by name.
    pub async fn get(&self, name: &str) -> Option<Arc<dyn Tool>> {
        let tools = self.tools.read().await;
        tools.get(name).map(Arc::clone)
    }

    /// Check if a tool exists.
    pub async fn has(&self, name: &str) -> bool {
        self.tools.read().await.contains_key(name)
    }

    /// List all tool names.
    pub async fn list(&self) -> Vec<String> {
        self.tools.read().await.keys().cloned().collect()
    }

    /// Get all tool definitions for LLM function calling.
    pub async fn definitions(&self) -> Vec<ToolDefinition> {
        let tools = self.tools.read().await;
        tools.values().map(|t| t.definition()).collect()
    }

    /// Get filtered tool definitions based on permissions.
    pub async fn filtered_definitions(&self, permissions: &ToolPermissions) -> Vec<ToolDefinition> {
        let tools = self.tools.read().await;
        tools
            .values()
            .filter(|t| permissions.is_tool_allowed(t.name(), t.source()))
            .map(|t| t.definition())
            .collect()
    }

    /// Get all tool definitions (sync version).
    pub fn get_definitions(&self) -> Vec<ToolDefinition> {
        self.tools
            .try_read()
            .map(|tools| tools.values().map(|t| t.definition()).collect())
            .unwrap_or_default()
    }

    /// Get filtered tool definitions (sync version).
    pub fn get_filtered_definitions(&self, permissions: &ToolPermissions) -> Vec<ToolDefinition> {
        self.tools
            .try_read()
            .map(|tools| {
                tools
                    .values()
                    .filter(|t| permissions.is_tool_allowed(t.name(), t.source()))
                    .map(|t| t.definition())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Get the number of registered tools.
    pub fn count(&self) -> usize {
        self.tools.try_read().map(|t| t.len()).unwrap_or(0)
    }
}

impl Default for ToolRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for ToolRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ToolRegistry")
            .field("count", &self.count())
            .finish()
    }
}