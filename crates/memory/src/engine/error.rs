//! Memory engine error definitions.

use thiserror::Error;

use super::types::EngineState;

#[derive(Debug, Error)]
pub enum MemoryEngineError {
    // === IO/Storage Errors ===
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    // === Lifecycle Errors ===
    #[error("Memory engine is not ready: current state is {state:?}")]
    NotReady { state: EngineState },

    #[error("Memory engine is shutting down")]
    ShuttingDown,

    #[error("Invalid memory engine config: {0}")]
    InvalidConfig(String),

    #[error("Memory engine failed: {0}")]
    EngineFailed(String),
}

#[derive(Debug, Error)]
pub enum MemoryIngestError {
    #[error("Memory engine is not ready: current state is {state:?}")]
    EngineNotReady { state: EngineState },

    #[error("Invalid ingest input: {0}")]
    InvalidInput(String),

    #[error("Memory ingest is not implemented yet")]
    NotImplemented,

    #[error("Memory write failed: {0}")]
    WriteFailed(String),

    #[error("Pipeline notify failed: {0}")]
    PipelineNotifyFailed(String),
}

pub type Result<T> = std::result::Result<T, MemoryEngineError>;
