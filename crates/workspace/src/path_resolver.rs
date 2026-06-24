//! 路径解析器

use std::path::{Path, PathBuf};

/// 获取 workspace 级别的 .at 目录路径
pub fn get_workspace_at_dir(workspace_root: &Path) -> PathBuf {
    workspace_root.join(".at")
}

/// 获取 workspace 级别的 run 目录路径 (用于 _builtin_ 进程)
pub fn get_workspace_run_dir(workspace_root: &Path) -> PathBuf {
    workspace_root.join(".at").join("run")
}

/// 获取 _builtin_ 进程的 run 目录路径
pub fn get_builtin_run_dir(workspace_root: &Path) -> PathBuf {
    workspace_root.join(".at").join("run").join("_builtin_")
}

/// 获取 task 下的 .at/run 目录路径
fn get_task_at_run_dir(workspace_root: &PathBuf, task_id: &str) -> PathBuf {
    workspace_root.join("tasks").join(task_id).join(".at").join("run")
}

/// 获取指定 run 的目录路径
fn get_run_dir(workspace_root: &PathBuf, task_id: &str, run_id: &str) -> PathBuf {
    get_task_at_run_dir(workspace_root, task_id).join(run_id)
}

/// 路径解析器 trait
pub trait PathResolver {
    fn resolve(&self, path: &str) -> Result<PathBuf, crate::error::WorkspaceError>;
    fn to_relative(&self, path: &Path) -> Result<String, crate::error::WorkspaceError>;
    fn artifact_path(&self, run_id: &str, artifact_type: &str, name: &str) -> PathBuf;
}

/// 工作区路径解析器
#[derive(Debug, Clone)]
pub struct WorkspacePathResolver {
    pub workspace_root: PathBuf,
    pub current_task: Option<String>,
    pub current_run: Option<String>,
}

impl WorkspacePathResolver {
    pub fn new(workspace_root: PathBuf, current_task: Option<String>, current_run: Option<String>) -> Self {
        Self {
            workspace_root,
            current_task,
            current_run,
        }
    }
}

impl PathResolver for WorkspacePathResolver {
    fn resolve(&self, path: &str) -> Result<PathBuf, crate::error::WorkspaceError> {
        // 处理各种路径前缀
        if path.starts_with("workspace://") {
            let rel_path = path.strip_prefix("workspace://").unwrap();
            Ok(self.workspace_root.join(rel_path))
        } else if path.starts_with("task://") {
            let task_id = self.current_task.as_ref()
                .ok_or(crate::error::WorkspaceError::NoCurrentTask)?;
            let rel_path = path.strip_prefix("task://").unwrap();
            Ok(self.workspace_root.join("tasks").join(task_id).join(rel_path))
        } else if path.starts_with("run://") {
            let task_id = self.current_task.as_ref()
                .ok_or(crate::error::WorkspaceError::NoCurrentTask)?;
            let run_id = self.current_run.as_ref()
                .ok_or(crate::error::WorkspaceError::NoCurrentRun)?;
            let rel_path = path.strip_prefix("run://").unwrap();
            Ok(get_run_dir(&self.workspace_root, task_id, run_id).join(rel_path))
        } else if path.starts_with('/') {
            Ok(PathBuf::from(path))
        } else {
            // 相对路径，基于当前 run 目录
            if let (Some(task_id), Some(run_id)) = (&self.current_task, &self.current_run) {
                Ok(get_run_dir(&self.workspace_root, task_id, run_id).join(path))
            } else {
                Ok(self.workspace_root.join(path))
            }
        }
    }

    fn to_relative(&self, path: &Path) -> Result<String, crate::error::WorkspaceError> {
        path.strip_prefix(&self.workspace_root)
            .map(|p| p.to_string_lossy().to_string())
            .map_err(|_| crate::error::WorkspaceError::PathNotInWorkspace(path.to_path_buf()))
    }

    fn artifact_path(&self, run_id: &str, artifact_type: &str, name: &str) -> PathBuf {
        let task_id = self.current_task.as_ref().expect("Must have current task");
        get_run_dir(&self.workspace_root, task_id, run_id)
            .join("artifacts")
            .join(artifact_type)
            .join(name)
    }
}