//! Artifact registry for managing artifact status.
//!
//! Artifacts are files that users have marked as "final products".
//! Once marked, agents should not overwrite these files directly,
//! instead creating new versions with `_num` suffix.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::RwLock;
use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::error::{WorkspaceError, Result};

/// Artifact event type
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum ArtifactEventType {
    Marked,
    Unmarked,
}

/// Artifact event record
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArtifactEvent {
    /// Unique event ID
    pub id: String,
    /// Timestamp in milliseconds
    pub ts: i64,
    /// Event type
    pub event_type: ArtifactEventType,
    /// File path relative to task directory
    pub path: String,
    /// Actor (who performed the action)
    pub actor: String,
    /// Source of the action (ui, api, etc.)
    pub source: String,
}

/// In-memory artifact registry for fast lookup
#[derive(Debug)]
pub struct ArtifactRegistry {
    /// Set of artifact paths (relative to task directory)
    artifacts: HashSet<String>,
    /// Path to the artifacts.jsonl file
    artifacts_path: PathBuf,
    /// Task directory path
    task_dir: PathBuf,
}

impl ArtifactRegistry {
    /// Create a new artifact registry for a task
    pub fn new(task_dir: PathBuf) -> Result<Self> {
        // Ensure .at directory exists
        let at_dir = task_dir.join(".at");
        if !at_dir.exists() {
            std::fs::create_dir_all(&at_dir)
                .map_err(|e| WorkspaceError::Io(e))?;
        }

        let artifacts_path = at_dir.join("artifacts.jsonl");

        // Load existing artifacts from JSONL
        let artifacts = Self::load_artifacts(&artifacts_path)?;

        Ok(Self {
            artifacts,
            artifacts_path,
            task_dir,
        })
    }

    /// Load artifacts from JSONL file
    fn load_artifacts(path: &PathBuf) -> Result<HashSet<String>> {
        let mut artifacts = HashSet::new();

        if !path.exists() {
            return Ok(artifacts);
        }

        let content = std::fs::read_to_string(path)
            .map_err(|e| WorkspaceError::Io(e))?;

        for line in content.lines() {
            if line.trim().is_empty() {
                continue;
            }

            if let Ok(event) = serde_json::from_str::<ArtifactEvent>(line) {
                match event.event_type {
                    ArtifactEventType::Marked => {
                        artifacts.insert(event.path);
                    }
                    ArtifactEventType::Unmarked => {
                        artifacts.remove(&event.path);
                    }
                }
            }
        }

        Ok(artifacts)
    }

    /// Check if a path is marked as artifact
    pub fn is_artifact(&self, path: &str) -> bool {
        self.artifacts.contains(path)
    }

    /// Mark a file as artifact
    pub fn mark(&mut self, path: &str) -> Result<()> {
        if self.artifacts.contains(path) {
            // Already marked
            return Ok(());
        }

        // Create event
        let event = ArtifactEvent {
            id: format!("evt_{}", uuid::Uuid::new_v4()),
            ts: Utc::now().timestamp_millis(),
            event_type: ArtifactEventType::Marked,
            path: path.to_string(),
            actor: "user".to_string(),
            source: "ui".to_string(),
        };

        // Append to JSONL
        self.append_event(&event)?;

        // Update in-memory set
        self.artifacts.insert(path.to_string());

        Ok(())
    }

    /// Unmark a file as artifact
    pub fn unmark(&mut self, path: &str) -> Result<()> {
        if !self.artifacts.contains(path) {
            // Not marked
            return Ok(());
        }

        // Create event
        let event = ArtifactEvent {
            id: format!("evt_{}", uuid::Uuid::new_v4()),
            ts: Utc::now().timestamp_millis(),
            event_type: ArtifactEventType::Unmarked,
            path: path.to_string(),
            actor: "user".to_string(),
            source: "ui".to_string(),
        };

        // Append to JSONL
        self.append_event(&event)?;

        // Update in-memory set
        self.artifacts.remove(path);

        Ok(())
    }

    /// Append event to JSONL file
    fn append_event(&self, event: &ArtifactEvent) -> Result<()> {
        let line = serde_json::to_string(event)
            .map_err(|e| WorkspaceError::SerializeError(e.to_string()))?;

        // Append to file
        use std::io::Write;
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(&self.artifacts_path)
            .map_err(|e| WorkspaceError::Io(e))?;

        file.write_all(line.as_bytes())
            .map_err(|e| WorkspaceError::Io(e))?;
        file.write_all(b"\n")
            .map_err(|e| WorkspaceError::Io(e))?;

        Ok(())
    }

    /// Get all artifact paths
    pub fn list(&self) -> Vec<String> {
        self.artifacts.iter().cloned().collect()
    }

    /// Get task directory
    pub fn task_dir(&self) -> &PathBuf {
        &self.task_dir
    }
}

/// Thread-safe artifact registry wrapper
#[derive(Debug, Clone)]
pub struct SharedArtifactRegistry {
    inner: Arc<RwLock<ArtifactRegistry>>,
}

impl SharedArtifactRegistry {
    /// Create a new shared registry
    pub fn new(task_dir: PathBuf) -> Result<Self> {
        let registry = ArtifactRegistry::new(task_dir)?;
        Ok(Self {
            inner: Arc::new(RwLock::new(registry)),
        })
    }

    /// Check if path is artifact (read operation)
    pub async fn is_artifact(&self, path: &str) -> bool {
        let registry = self.inner.read().await;
        registry.is_artifact(path)
    }

    /// Mark a file as artifact (write operation)
    pub async fn mark(&self, path: &str) -> Result<()> {
        let mut registry = self.inner.write().await;
        registry.mark(path)
    }

    /// Unmark a file as artifact (write operation)
    pub async fn unmark(&self, path: &str) -> Result<()> {
        let mut registry = self.inner.write().await;
        registry.unmark(path)
    }

    /// List all artifacts (read operation)
    pub async fn list(&self) -> Vec<String> {
        let registry = self.inner.read().await;
        registry.list()
    }
}

/// Find an available path for writing when original is an artifact
/// Returns a new path like "file_1.md" if "file.md" is protected
pub fn find_available_path(base_path: &str, existing_paths: &[String]) -> String {
    // Parse the path to get stem and extension
    let path = std::path::Path::new(base_path);
    let stem = path.file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| base_path.to_string());
    let ext = path.extension()
        .map(|e| e.to_string_lossy().to_string())
        .unwrap_or_default();

    // Start with _1 suffix
    for i in 1..100 {
        let new_name = if ext.is_empty() {
            format!("{}_{}", stem, i)
        } else {
            format!("{}_{}.{}", stem, i, ext)
        };

        if !existing_paths.contains(&new_name) {
            return new_name;
        }
    }

    // Fallback: use UUID suffix
    let uuid_str = uuid::Uuid::new_v4().to_string();
    let uuid_suffix = uuid_str.split('-').next().unwrap_or("x");
    if ext.is_empty() {
        format!("{}_{}", stem, uuid_suffix)
    } else {
        format!("{}_{}.{}", stem, uuid_suffix, ext)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_find_available_path() {
        let existing = vec!["file.md".to_string(), "file_1.md".to_string()];
        let new_path = find_available_path("file.md", &existing);
        assert_eq!(new_path, "file_2.md");
    }

    #[test]
    fn test_find_available_path_no_extension() {
        let existing = vec!["README".to_string()];
        let new_path = find_available_path("README", &existing);
        assert_eq!(new_path, "README_1");
    }

    #[test]
    fn test_artifact_registry_basic() {
        let temp_dir = TempDir::new().unwrap();
        let mut registry = ArtifactRegistry::new(temp_dir.path().to_path_buf()).unwrap();

        // Initially empty
        assert!(!registry.is_artifact("test.md"));

        // Mark
        registry.mark("test.md").unwrap();
        assert!(registry.is_artifact("test.md"));

        // List
        let list = registry.list();
        assert_eq!(list.len(), 1);

        // Unmark
        registry.unmark("test.md").unwrap();
        assert!(!registry.is_artifact("test.md"));
    }

    #[test]
    fn test_artifact_registry_persistence() {
        let temp_dir = TempDir::new().unwrap();

        // Create and mark
        {
            let mut registry = ArtifactRegistry::new(temp_dir.path().to_path_buf()).unwrap();
            registry.mark("file1.md").unwrap();
            registry.mark("file2.md").unwrap();
        }

        // Re-open and verify
        {
            let registry = ArtifactRegistry::new(temp_dir.path().to_path_buf()).unwrap();
            assert!(registry.is_artifact("file1.md"));
            assert!(registry.is_artifact("file2.md"));
            assert!(!registry.is_artifact("file3.md"));
        }

        // Unmark and verify
        {
            let mut registry = ArtifactRegistry::new(temp_dir.path().to_path_buf()).unwrap();
            registry.unmark("file1.md").unwrap();
        }

        {
            let registry = ArtifactRegistry::new(temp_dir.path().to_path_buf()).unwrap();
            assert!(!registry.is_artifact("file1.md"));
            assert!(registry.is_artifact("file2.md"));
        }
    }
}