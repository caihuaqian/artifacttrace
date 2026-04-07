//! Indexer 错误类型定义

use thiserror::Error;

#[derive(Debug, Error)]
pub enum IndexerError {
    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON parse error: {0}")]
    JsonParse(#[from] serde_json::Error),

    #[error("Workspace error: {0}")]
    Workspace(#[from] artifacttrace_workspace::WorkspaceError),

    #[error("Path not found: {0}")]
    PathNotFound(String),

    #[error("Invalid trace file: {0}")]
    InvalidTraceFile(String),

    #[error("Index already exists")]
    IndexExists,

    #[error("Index not found")]
    IndexNotFound,

    #[error("Lock error")]
    LockError,
}

pub type Result<T> = std::result::Result<T, IndexerError>;