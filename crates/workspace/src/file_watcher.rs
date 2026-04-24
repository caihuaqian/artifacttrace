//! File watcher implementation using notify
//!
//! Monitors specific files/directories:
//! - ./tasks/ directory (excluding .at/ subdirectories)
//! - ./agents/{agentId}/agent.json, AGENTS.md, TOOLS.md (excluding run/ directories)
//! - .at/settings.json

use std::path::PathBuf;
use std::sync::OnceLock;

use notify::{recommended_watcher, RecursiveMode, Watcher, Event};
use tokio::sync::mpsc;
use tracing::{info, warn, debug};
use serde::{Deserialize, Serialize};

// ============================================================================
// Event Types
// ============================================================================

/// File change category
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum FileChangeCategory {
    /// Task 文件变化（现有逻辑）
    TaskFile,
    /// Agent 配置变化 (agents/{agentId}/agent.json)
    AgentConfig,
    /// Settings 配置变化 (settings.json 或 .at/settings.json)
    SettingsConfig,
}

impl Default for FileChangeCategory {
    fn default() -> Self {
        FileChangeCategory::TaskFile
    }
}

/// File change event
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileChangeEvent {
    /// File path relative to task directory
    pub path: String,
    /// Task ID extracted from path
    pub task_id: String,
    /// Type of change
    pub change_type: FileChangeType,
    /// Timestamp (milliseconds)
    pub timestamp: i64,
    /// Event category
    #[serde(default)]
    pub category: FileChangeCategory,
}

/// Type of file change
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum FileChangeType {
    /// File or directory created
    Created,
    /// File modified
    Modified,
    /// File or directory deleted
    Deleted,
}

impl FileChangeType {
    /// Convert from notify event kind
    pub fn from_notify_kind(kind: &notify::EventKind) -> Option<Self> {
        use notify::EventKind;
        match kind {
            EventKind::Create(_) => Some(FileChangeType::Created),
            EventKind::Modify(_) => Some(FileChangeType::Modified),
            EventKind::Remove(_) => Some(FileChangeType::Deleted),
            EventKind::Any | EventKind::Access(_) | EventKind::Other => None,
        }
    }
}

// ============================================================================
// FileWatcherState
// ============================================================================

/// File watcher state
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FileWatcherState {
    /// Not initialized
    NotInitialized,
    /// Watching active
    Active,
    /// Stopped
    Stopped,
}

// ============================================================================
// Helper Functions
// ============================================================================

/// Check if path should be excluded from monitoring
/// Excludes: .at/ directories, agents/{agentId}/run/ directories
fn should_exclude_path(path: &PathBuf, workspace_root: &PathBuf) -> bool {
    if let Some(relative) = path.strip_prefix(workspace_root).ok() {
        let rel_str = relative.to_string_lossy();
        let components: Vec<&str> = rel_str.split('/').collect();

        // Exclude .at/ directories anywhere in the path
        for component in &components {
            if *component == ".at" {
                return true;
            }
        }

        // Exclude agents/{agentId}/run/ directories
        if components.len() >= 3 && components[0] == "agents" && components[2] == "run" {
            return true;
        }

        return false;
    }
    false
}

/// Check if path is an agent config file (agent.json, AGENTS.md, TOOLS.md)
fn is_agent_config_file(path: &PathBuf, workspace_root: &PathBuf) -> bool {
    if let Some(relative) = path.strip_prefix(workspace_root).ok() {
        let rel_str = relative.to_string_lossy();
        let components: Vec<&str> = rel_str.split('/').collect();

        // Check: agents/{agentId}/{agent.json, AGENTS.md, TOOLS.md}
        if components.len() == 3 && components[0] == "agents" {
            let filename = components[2];
            return filename == "agent.json" || filename == "AGENTS.md" || filename == "TOOLS.md";
        }
    }
    false
}

/// Check if path is settings.json (.at/settings.json or settings.json)
fn is_settings_file(path: &PathBuf, workspace_root: &PathBuf) -> bool {
    if let Some(relative) = path.strip_prefix(workspace_root).ok() {
        let rel_str = relative.to_string_lossy();
        return rel_str == ".at/settings.json" || rel_str == "settings.json";
    }
    false
}

/// Categorize event based on path
fn categorize_event(path: &PathBuf, workspace_root: &PathBuf) -> FileChangeCategory {
    if is_settings_file(path, workspace_root) {
        FileChangeCategory::SettingsConfig
    } else if is_agent_config_file(path, workspace_root) {
        FileChangeCategory::AgentConfig
    } else {
        FileChangeCategory::TaskFile
    }
}

/// Extract task_id from relative path
/// Path format: "tasks/MM-DD-task-name/..." or "tasks/task_id/..."
/// task_id is the second directory component (after "tasks")
fn extract_task_id(relative_path: &str) -> String {
    let components: Vec<&str> = relative_path.split('/').collect();

    // For tasks/{taskId}/... path, extract taskId (second component)
    if components.len() >= 2 && components[0] == "tasks" {
        return components[1].to_string();
    }

    // For other paths in tasks directory, take first component
    if let Some(first) = components.first() {
        first.to_string()
    } else {
        String::new()
    }
}

// ============================================================================
// FileWatcher
// ============================================================================

/// Multi-path file watcher wrapper
pub struct FileWatcher {
    /// Internal watcher
    watcher: notify::RecommendedWatcher,
    /// Event channel sender
    event_tx: mpsc::Sender<FileChangeEvent>,
    /// Current state
    state: FileWatcherState,
    /// Workspace root path
    workspace_root: PathBuf,
    /// Watched paths (for unwatching)
    watched_paths: Vec<PathBuf>,
}

impl FileWatcher {
    /// Create a new file watcher
    pub fn new(workspace_root: PathBuf, event_tx: mpsc::Sender<FileChangeEvent>) -> Result<Self, notify::Error> {
        let tx_clone = event_tx.clone();
        let workspace_root_clone = workspace_root.clone();

        // Create watcher with callback
        let watcher = recommended_watcher(move |res: Result<Event, notify::Error>| {
            if let Ok(event) = res {
                // Log raw event from notify library
                debug!("[notify] Raw event: kind={:?}, paths={:?}", event.kind, event.paths);

                // Get change type first
                let change_type = FileChangeType::from_notify_kind(&event.kind);
                if change_type.is_none() {
                    return;
                }

                // Process each path in the event
                for path in &event.paths {
                    // Skip excluded paths (.at/, agents/{agentId}/run/)
                    if should_exclude_path(path, &workspace_root_clone) {
                        debug!("[notify] Excluding path: {:?}", path);
                        continue;
                    }

                    // Extract relative path from workspace root
                    if let Some(relative) = path.strip_prefix(&workspace_root_clone).ok() {
                        let relative_str = relative.to_string_lossy().to_string();

                        // Determine event category
                        let category = categorize_event(path, &workspace_root_clone);

                        // Extract task_id for task file events
                        let task_id = if category == FileChangeCategory::TaskFile {
                            extract_task_id(&relative_str)
                        } else {
                            String::new()
                        };

                        // Send event (non-blocking)
                        let file_event = FileChangeEvent {
                            path: relative_str,
                            task_id,
                            change_type: change_type.unwrap(),
                            timestamp: chrono::Utc::now().timestamp_millis(),
                            category,
                        };

                        info!("[notify] Sending event: category={:?}, path={}, task_id={}",
                            file_event.category, file_event.path, file_event.task_id);

                        // Try to send, ignore if channel full
                        let _ = tx_clone.try_send(file_event);
                    }
                }
            }
        })?;

        Ok(Self {
            watcher,
            event_tx,
            state: FileWatcherState::NotInitialized,
            workspace_root,
            watched_paths: Vec::new(),
        })
    }

    /// Start watching all configured paths
    pub fn start(&mut self) -> Result<(), notify::Error> {
        info!("Starting file watcher for workspace: {:?}", self.workspace_root);

        // 1. Watch tasks/ directory recursively (excluding .at/ handled in callback)
        let tasks_path = self.workspace_root.join("tasks");
        if tasks_path.exists() {
            info!("[watcher] Watching tasks directory: {:?}", tasks_path);
            self.watcher.watch(&tasks_path, RecursiveMode::Recursive)?;
            self.watched_paths.push(tasks_path);
        } else {
            warn!("[watcher] tasks directory does not exist: {:?}", tasks_path);
        }

        // 2. Watch agents/{agentId}/ specific files (non-recursive, then filter in callback)
        let agents_path = self.workspace_root.join("agents");
        if agents_path.exists() {
            info!("[watcher] Watching agents directory: {:?}", agents_path);
            // Watch agents directory non-recursively to get agent-level changes
            // Individual agent config files are filtered in callback
            self.watcher.watch(&agents_path, RecursiveMode::Recursive)?;
            self.watched_paths.push(agents_path);
        }

        // 3. Watch .at/settings.json
        let settings_path = self.workspace_root.join(".at").join("settings.json");
        if settings_path.exists() {
            info!("[watcher] Watching settings.json: {:?}", settings_path);
            // Watch the .at directory non-recursively to catch settings.json changes
            let at_path = self.workspace_root.join(".at");
            self.watcher.watch(&at_path, RecursiveMode::NonRecursive)?;
            self.watched_paths.push(at_path);
        }

        self.state = FileWatcherState::Active;
        info!("File watcher started successfully, watching {} paths", self.watched_paths.len());

        Ok(())
    }

    /// Stop watching
    pub fn stop(&mut self) {
        info!("Stopping file watcher");

        // Unwatch all paths
        for path in &self.watched_paths {
            let _ = self.watcher.unwatch(path);
        }

        self.watched_paths.clear();
        self.state = FileWatcherState::Stopped;
        info!("File watcher stopped");
    }

    /// Get current state
    pub fn state(&self) -> FileWatcherState {
        self.state
    }
}

// ============================================================================
// Global State & Start Function
// ============================================================================

/// Global file watcher state (for checking if active)
static FILE_WATCHER_STATE: OnceLock<FileWatcherState> = OnceLock::new();

/// Get file watcher state
pub fn get_file_watcher_state() -> FileWatcherState {
    FILE_WATCHER_STATE.get().copied().unwrap_or(FileWatcherState::NotInitialized)
}

/// Set file watcher state
fn set_file_watcher_state(state: FileWatcherState) {
    let _ = FILE_WATCHER_STATE.set(state);
}

/// Start the file watcher and return event receiver
pub fn start_file_watcher(workspace_root: PathBuf) -> Result<mpsc::Receiver<FileChangeEvent>, notify::Error> {
    // Create channel for events
    let (event_tx, event_rx) = mpsc::channel(256);

    // Create watcher with workspace root
    let mut watcher = FileWatcher::new(workspace_root.clone(), event_tx)?;

    // Start watching
    watcher.start()?;

    // Update global state
    set_file_watcher_state(FileWatcherState::Active);

    // Keep watcher alive by spawning a task that holds it
    // The watcher will be dropped when the task is cancelled (e.g., on shutdown)
    tokio::spawn(async move {
        // Keep watcher alive until cancelled
        let _watcher = watcher; // Move watcher into the task and keep it alive
        std::future::pending::<()>().await;
    });

    Ok(event_rx)
}