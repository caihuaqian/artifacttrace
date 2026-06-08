//! Memory engine - coordinates memory storage and promotion pipeline.
//!
//! The engine follows the same outer shape as TencentDB-Agent-Memory's
//! `TdaiCore`: it owns lifecycle, readiness gates, component wiring, and
//! public entrypoints. L0/checkpoint/index/pipeline internals live behind
//! dedicated components and are implemented layer by layer.

pub(crate) mod components;
mod engine;
mod error;
mod ingest;
mod lifecycle;
mod types;

pub use engine::MemoryEngine;
pub use error::{MemoryEngineError, MemoryIngestError, Result};
pub use types::{
    EngineState, FlushSourceOutput, IngestConversationResult, IngestConversationsInput,
    IngestConversationsOutput, IngestFailedItem, IngestStatus, L0MessageRecord, MemoryEngineConfig,
    MemoryHealth, MemoryImportStopReason, PipelineNotifyResult, PipelineStatus,
};
