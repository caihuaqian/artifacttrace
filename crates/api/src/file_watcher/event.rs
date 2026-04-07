//! File change event types

use serde::{Deserialize, Serialize};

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