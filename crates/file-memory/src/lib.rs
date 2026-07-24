//! Persistent, repository-scoped file summaries and reasoning facets.
//!
//! This crate deliberately contains no executor or API integration. All
//! blocking SQLite and filesystem identity work is kept off async executors.
//!
//! Each observation triggers at most one strict, fail-closed path-aware facet extractor
//! across all eligible recent files. Paths, hashes, dependency freshness, capacity, duplicates,
//! and CAS are validated mechanically before persistence. Summary reads append valid facets
//! deterministically and never invoke an aggregation model.

mod error;
mod generator;
mod identity;
pub mod prompt;
mod service;
mod store;

pub use artifacttrace_core::{FileMemoryConfig, FileMemoryProfile};
pub use error::{FileMemoryError, Result};
pub use generator::{response_text, LlmSummaryGenerator, SummaryGenerator, AIGC_COMPAT_MAX_TOKENS};
pub use identity::{normalize_remote, FileIdentity};
pub use service::{hash_bytes, FileMemoryService, SummaryResult, SummarySource, MAX_FILE_SIZE};

#[cfg(test)]
mod tests;
