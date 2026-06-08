//! L1 promotion pipeline.
//!
//! This module owns the L0 -> L1 business flow: extraction windows,
//! candidate normalization, dedupe decisions, L1 event/current-state storage,
//! and source-level checkpoint advancement.

pub(crate) mod extractor;
pub(crate) mod runner;
pub(crate) mod store;
pub(crate) mod types;

pub(crate) use extractor::{DefaultL1Extractor, L1Extractor, LlmL1Extractor};
pub(crate) use runner::{L1Runner, L1RunnerConfig};
pub(crate) use store::L1Store;
pub(crate) use types::*;
