//! Workspace crate 错误定义

use std::path::PathBuf;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum WorkspaceError {
    #[error("Workspace already exists")]
    AlreadyExists,

    #[error("Not a valid workspace")]
    NotAWorkspace,

    #[error("Missing directory: {0}")]
    MissingDirectory(String),

    #[error("Config error: {0}")]
    ConfigError(String),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Parse error: {0}")]
    ParseError(String),

    #[error("Serialize error: {0}")]
    SerializeError(String),

    #[error("No current task context")]
    NoCurrentTask,

    #[error("No current run context")]
    NoCurrentRun,

    #[error("Path not in workspace: {0}")]
    PathNotInWorkspace(PathBuf),
}

pub type Result<T> = std::result::Result<T, WorkspaceError>;