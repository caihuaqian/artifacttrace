//! ArtifactTrace Workspace - 工作区管理
//!
//! 负责 workspace 初始化、目录结构创建、文件读写、路径解析、文件监控、版本管理

pub mod workspace;
pub mod file_ops;
pub mod path_resolver;
pub mod path_fuzzy;
pub mod todo_parser;
pub mod error;
pub mod artifact;
pub mod task_status;
pub mod file_watcher;
pub mod blob_store;

pub use workspace::{Workspace, WorkspaceManager};
pub use file_ops::{FileReader, FileWriter};
pub use path_resolver::{PathResolver, WorkspacePathResolver, get_workspace_at_dir, get_workspace_run_dir, get_builtin_run_dir};
pub use path_fuzzy::{FuzzyMatchResult, fuzzy_match_path};
pub use todo_parser::{TodoParser, TodoDocument};
pub use error::WorkspaceError;
pub use artifact::{ArtifactRegistry, ArtifactEvent, ArtifactEventType, SharedArtifactRegistry, find_available_path};
pub use task_status::{TaskStatusManager, TaskStatusRecord, MarkedStatus, get_task_status_manager};
pub use file_watcher::{
    FileWatcher, FileWatcherState, FileChangeEvent, FileChangeType, FileChangeCategory,
    start_file_watcher, get_file_watcher_state,
};
pub use blob_store::{BlobStore, BlobStoreError, BlobStoreResult};