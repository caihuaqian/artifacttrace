//! ArtifactTrace memory system.
//!
//! This crate owns memory import, storage, engine, recall, and management
//! logic. API crates should keep HTTP/WebSocket protocol handling outside
//! this crate and call these business services instead.

pub mod backend;
pub mod config;
pub mod engine;
pub mod import;
mod l1;
pub mod tencentdb;

pub use engine::{
    EngineState, FlushSourceOutput, IngestConversationResult, IngestConversationsInput,
    IngestConversationsOutput, IngestFailedItem, IngestStatus, L0MessageRecord, MemoryEngine,
    MemoryEngineConfig, MemoryEngineError, MemoryHealth, MemoryImportStopReason, MemoryIngestError,
    PipelineStatus,
};
