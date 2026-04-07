//! Agent Registry - Cache agent configurations and markdown files
//!
//! Provides in-memory cache for agent configurations to reduce I/O overhead.
//! Monitors agents/{agentId}/ directory for changes and updates cache accordingly.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{OnceLock, RwLock};

use artifacttrace_core::Agent;
use tracing::{info, warn, debug};

/// Cached agent data
#[derive(Debug, Clone)]
pub struct AgentCache {
    /// Agent configuration
    pub agent: Agent,
    /// AGENTS.md content
    pub agents_md: Option<String>,
    /// TOOLS.md content
    pub tools_md: Option<String>,
    /// Load timestamp
    pub loaded_at: u64,
}

/// Global agent registry
static AGENT_REGISTRY: OnceLock<RwLock<HashMap<String, AgentCache>>> = OnceLock::new();

/// Get the agent registry (initialize if needed)
fn get_registry() -> &'static RwLock<HashMap<String, AgentCache>> {
    AGENT_REGISTRY.get_or_init(|| RwLock::new(HashMap::new()))
}

/// Initialize agent registry by scanning agents directory
pub fn init_agent_registry(workspace_root: &PathBuf) -> Result<(), String> {
    info!("Initializing agent registry from {:?}", workspace_root);

    let agents_path = workspace_root.join("agents");
    if !agents_path.exists() {
        info!("agents directory does not exist, skipping initialization");
        return Ok(());
    }

    // Scan agent directories
    let mut agents = HashMap::new();

    if let Ok(entries) = std::fs::read_dir(&agents_path) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                // Extract agent_id from directory name
                if let Some(agent_id) = path.file_name().map(|n| n.to_string_lossy().to_string()) {
                    if let Ok(cache) = load_agent_cache(&agent_id, workspace_root) {
                        let tool_mode = cache.agent.tool_permissions.mode.clone();
                        agents.insert(agent_id.clone(), cache);
                        info!("Loaded agent: {} (tool_permissions: {:?})",
                            agent_id, tool_mode);
                    }
                }
            }
        }
    }

    // Initialize registry
    let registry = get_registry();
    let agents_count = agents.len();
    {
        let mut write_guard = registry.write()
            .map_err(|_| "Failed to acquire write lock on AGENT_REGISTRY".to_string())?;
        *write_guard = agents;
    }

    info!("Agent registry initialized with {} agent(s)", agents_count);
    Ok(())
}

/// Load agent cache from files
fn load_agent_cache(agent_id: &str, workspace_root: &PathBuf) -> Result<AgentCache, String> {
    let agent_dir = workspace_root.join("agents").join(agent_id);

    // Load agent.json
    let agent_json_path = agent_dir.join("agent.json");
    let agent: Agent = if agent_json_path.exists() {
        let content = std::fs::read_to_string(&agent_json_path)
            .map_err(|e| format!("Failed to read agent.json: {}", e))?;
        serde_json::from_str(&content)
            .map_err(|e| format!("Failed to parse agent.json: {}", e))?
    } else {
        // Create default agent if no config file
        warn!("No agent.json found for {}, using default", agent_id);
        Agent::new(agent_id, agent_id)
    };

    // Load AGENTS.md (optional)
    let agents_md_path = agent_dir.join("AGENTS.md");
    let agents_md = if agents_md_path.exists() {
        std::fs::read_to_string(&agents_md_path)
            .map_err(|e| {
                warn!("Failed to read AGENTS.md for {}: {}", agent_id, e);
                e.to_string()
            })
            .ok()
    } else {
        None
    };

    // Load TOOLS.md (optional)
    let tools_md_path = agent_dir.join("TOOLS.md");
    let tools_md = if tools_md_path.exists() {
        std::fs::read_to_string(&tools_md_path)
            .map_err(|e| {
                warn!("Failed to read TOOLS.md for {}: {}", agent_id, e);
                e.to_string()
            })
            .ok()
    } else {
        None
    };

    Ok(AgentCache {
        agent,
        agents_md,
        tools_md,
        loaded_at: chrono::Utc::now().timestamp_millis() as u64,
    })
}

/// Get agent configuration
pub fn get_agent(agent_id: &str) -> Option<Agent> {
    let registry = get_registry();
    registry.read().ok()
        .and_then(|r| r.get(agent_id).map(|c| c.agent.clone()))
}

/// Get AGENTS.md content for an agent
pub fn get_agents_md(agent_id: &str) -> Option<String> {
    let registry = get_registry();
    registry.read().ok()
        .and_then(|r| r.get(agent_id).and_then(|c| c.agents_md.clone()))
}

/// Get TOOLS.md content for an agent
pub fn get_tools_md(agent_id: &str) -> Option<String> {
    let registry = get_registry();
    registry.read().ok()
        .and_then(|r| r.get(agent_id).and_then(|c| c.tools_md.clone()))
}

/// Get full agent cache
pub fn get_agent_cache(agent_id: &str) -> Option<AgentCache> {
    let registry = get_registry();
    registry.read().ok()
        .and_then(|r| r.get(agent_id).cloned())
}

/// Reload a specific agent from files
pub fn reload_agent(agent_id: &str, workspace_root: &PathBuf) -> Result<(), String> {
    info!("Reloading agent: {}", agent_id);

    let cache = load_agent_cache(agent_id, workspace_root)?;

    let registry = get_registry();
    {
        let mut write_guard = registry.write()
            .map_err(|_| "Failed to acquire write lock on AGENT_REGISTRY".to_string())?;
        write_guard.insert(agent_id.to_string(), cache);
    }

    info!("Agent {} reloaded successfully", agent_id);
    Ok(())
}

/// Remove an agent from registry
pub fn remove_agent(agent_id: &str) {
    info!("Removing agent: {}", agent_id);

    let registry = get_registry();
    if let Ok(mut write_guard) = registry.write() {
        write_guard.remove(agent_id);
    }

    info!("Agent {} removed from registry", agent_id);
}

/// List all agent IDs
pub fn list_agent_ids() -> Vec<String> {
    let registry = get_registry();
    registry.read().ok()
        .map(|r| r.keys().cloned().collect())
        .unwrap_or_default()
}

/// Get all cached agents
pub fn get_all_agents() -> HashMap<String, AgentCache> {
    let registry = get_registry();
    registry.read().ok()
        .map(|r| r.clone())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_registry_creation() {
        let registry = get_registry();
        assert!(registry.read().is_ok());
    }

    #[test]
    fn test_empty_registry() {
        // Clear registry
        let registry = get_registry();
        if let Ok(mut guard) = registry.write() {
            guard.clear();
        }

        let agents = list_agent_ids();
        assert!(agents.is_empty());
    }
}