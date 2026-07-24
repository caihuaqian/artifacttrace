use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum FileMemoryError {
    #[error("file memory is disabled")]
    Disabled,
    #[error("path is outside workspace: {0}")]
    OutsideWorkspace(PathBuf),
    #[error("invalid path: {0}")]
    InvalidPath(PathBuf),
    #[error("path is not valid UTF-8: {0}")]
    NonUtf8Path(PathBuf),
    #[error("file content is not valid UTF-8: {0}")]
    NonUtf8Content(PathBuf),
    #[error("file too large ({size} bytes, max {max} bytes)")]
    FileTooLarge { size: u64, max: u64 },
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("LLM returned an empty response")]
    EmptyResponse,
    #[error("LLM error: {0}")]
    Llm(String),
    #[error("background task failed: {0}")]
    Task(String),
}

pub type Result<T> = std::result::Result<T, FileMemoryError>;
