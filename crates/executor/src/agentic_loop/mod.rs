//! Agentic loop - Core execution engine.
//!
//! Implements the core LLM call → Parse response → Tool calls? Execute and loop : Return text
//! Based on IronClaw's agentic_loop.rs design.

mod run_impl;
mod stream_impl;
mod tool_execution;
mod types;
mod utils;

pub use types::*;
pub use utils::{persist_or_inline_tool_result, truncate_fallback};