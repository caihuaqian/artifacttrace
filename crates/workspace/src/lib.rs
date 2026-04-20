//! ArtifactTrace Workspace - 工作区管理
//!
//! 负责 workspace 初始化、目录结构创建、文件读写、路径解析

pub mod workspace;
pub mod file_ops;
pub mod path_resolver;
pub mod path_fuzzy;
pub mod todo_parser;
pub mod error;
pub mod artifact;
pub mod task_status;

pub use workspace::{Workspace, WorkspaceManager};
pub use file_ops::{FileReader, FileWriter};
pub use path_resolver::{PathResolver, WorkspacePathResolver};
pub use path_fuzzy::{FuzzyMatchResult, fuzzy_match_path};
pub use todo_parser::{TodoParser, TodoDocument};
pub use error::WorkspaceError;
pub use artifact::{ArtifactRegistry, ArtifactEvent, ArtifactEventType, SharedArtifactRegistry, find_available_path};
pub use task_status::{TaskStatusManager, TaskStatusRecord, MarkedStatus, get_task_status_manager};