//! File watcher module - monitors file system changes and dispatches events

mod event;
mod watcher;
mod dispatcher;

pub use event::{FileChangeEvent, FileChangeType, FileChangeCategory};
pub use watcher::{FileWatcher, start_file_watcher, get_file_watcher_state, FileWatcherState};
pub use dispatcher::EventDispatcher;