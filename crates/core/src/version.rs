//! File version management types.
//!
//! Used by BlobStore to track file versions in `.at/versions/` directory.
//!
//! Storage structure:
//! ```
//! {task_dir}/.at/versions/
//! ├── {path_hash}.jsonl    # File version index (one per file)
//! └── odb/                  # Git Object Database (loose objects)
//!     └── {blob_id}         # Git blob file
//! ```
//!
//! Index file format (JSONL):
//! ```jsonl
//! {"created_at":1776408586,"path":"TODO.md","path_hash":"b5b096f9","type":"meta"}
//! {"blob_id":"4cdb3023...","commit_message":"User message","commit_type":"write","run_id":"run_...","timestamp":1776408586,"type":"version"}
//! {"blob_id":"3fa185f3...","commit_message":null,"commit_type":"patch","run_id":"run_...","timestamp":1776408697,"type":"version"}
//! ```

use serde::{Deserialize, Serialize};

/// Commit type - corresponds to tool/operation.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CommitType {
    /// read_file creates baseline
    Read,
    /// write_file creates new version
    Write,
    /// apply_patch creates new version
    Patch,
    /// User manual save
    User,
}

impl std::fmt::Display for CommitType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CommitType::Read => write!(f, "read"),
            CommitType::Write => write!(f, "write"),
            CommitType::Patch => write!(f, "patch"),
            CommitType::User => write!(f, "user"),
        }
    }
}

/// Version index record (stored in JSONL).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum IndexRecord {
    /// Meta info (first line)
    Meta {
        path: String,
        path_hash: String,
        created_at: i64,
    },
    /// Version record
    Version {
        blob_id: String,
        run_id: String,
        timestamp: i64,
        #[serde(rename = "commit_by")]
        commit_type: CommitType,
        #[serde(skip_serializing_if = "Option::is_none")]
        commit_message: Option<String>,
    },
    /// Delete record (delete_file or move_file source)
    Delete {
        run_id: String,
        timestamp: i64,
        #[serde(skip_serializing_if = "Option::is_none")]
        commit_message: Option<String>,
    },
}

/// Blob info (lightweight).
#[derive(Debug, Clone, Serialize)]
pub struct BlobInfo {
    /// SHA-1 hash (40 hex chars)
    pub blob_id: String,
    /// Content size in bytes
    pub size: usize,
    /// Preview (first N chars)
    #[serde(skip_serializing_if = "String::is_empty")]
    pub preview: String,
}

/// File version info for API response.
#[derive(Debug, Clone, Serialize)]
pub struct FileVersion {
    pub blob_id: String,
    pub run_id: String,
    #[serde(rename = "type")]
    pub commit_type: String,
    pub timestamp_ms: i64,
    pub timestamp_str: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub commit_message: Option<String>,
}

impl FileVersion {
    /// Create from IndexRecord::Version
    pub fn from_record(record: &IndexRecord) -> Option<Self> {
        match record {
            IndexRecord::Version { blob_id, run_id, timestamp, commit_type, commit_message } => {
                let timestamp_ms = timestamp * 1000;
                let timestamp_str = chrono::DateTime::from_timestamp(*timestamp, 0)
                    .map(|dt| dt.to_rfc3339())
                    .unwrap_or_default();

                Some(Self {
                    blob_id: blob_id.clone(),
                    run_id: run_id.clone(),
                    commit_type: format!("{}", commit_type),
                    timestamp_ms,
                    timestamp_str,
                    commit_message: commit_message.clone(),
                })
            }
            _ => None,
        }
    }
}

/// File version content for API response.
#[derive(Debug, Clone, Serialize)]
pub struct FileVersionContent {
    pub blob_id: String,
    pub run_id: String,
    #[serde(rename = "type")]
    pub commit_type: String,
    pub content: String,
    pub timestamp_ms: i64,
}