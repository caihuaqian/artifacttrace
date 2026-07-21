//! TraceEvent factory methods
//!
//! Split into multiple modules for maintainability

mod base;
mod tool;
mod model;
mod run;
mod stream;
mod simple;
mod compact;
mod output;
mod session;

// All impl blocks are in separate modules, no need to re-export
// They all extend the TraceEvent struct defined in the parent module