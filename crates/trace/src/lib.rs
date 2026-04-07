//! ArtifactTrace Trace - TraceEvent 生成与管理
//!
//! 负责 TraceEvent 生成、trace.jsonl 管理、事件流处理

pub mod tracer;
pub mod error;

pub use tracer::{Tracer, FileTracer};
pub use error::TraceError;

// Re-export core types
pub use artifacttrace_core::{TraceEvent, TraceEventType};