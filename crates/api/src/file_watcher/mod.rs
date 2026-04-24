//! File watcher module - monitors file system changes and dispatches events
//!
//! FileWatcher types are in workspace crate, dispatcher handles business logic here.

mod dispatcher;

// Re-export types from workspace
pub use artifacttrace_workspace::{
    FileWatcher, FileWatcherState, FileChangeEvent, FileChangeType, FileChangeCategory,
    start_file_watcher, get_file_watcher_state,
};

pub use dispatcher::EventDispatcher;