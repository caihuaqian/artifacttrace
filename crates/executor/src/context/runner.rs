//! RunnerContext - Run 级别共享资源
//!
//! 在整个 Run 期间共享，包含文件系统、权限、多智能体配置等

use std::path::PathBuf;
use std::sync::Arc;
use artifacttrace_core::{ToolPermissions, RunStartContext, InjectionPlan};
use crate::BlobStore;

/// Run 级别上下文（共享资源）
#[derive(Clone)]
pub struct RunnerContext {
    // Run 身份
    pub run_id: String,
    pub agent_id: String,
    pub task_id: Option<String>,

    // 文件系统
    pub workspace_root: PathBuf,
    pub task_dir: Option<PathBuf>,
    pub run_dir: Option<PathBuf>,

    // 共享资源
    pub tool_permissions: ToolPermissions,
    pub blob_store: Option<Arc<BlobStore>>,
    pub user_message: Option<String>,

    // 多智能体
    pub depth: u32,
    pub root_run_id: Option<String>,
    pub parent_run_id: Option<String>,
    pub run_mode: Option<String>,
    pub caller_agent_id: Option<String>,
    pub history_mode: Option<String>,
    pub ui_context: Option<RunStartContext>,
    pub mode: Option<String>,
    pub injection_plan: Option<Arc<InjectionPlan>>,
    pub max_agent_depth: u32,
    pub max_callagent_per_run: u32,
}

impl RunnerContext {
    pub fn new(
        run_id: impl Into<String>,
        agent_id: impl Into<String>,
        workspace_root: PathBuf,
    ) -> Self {
        Self {
            run_id: run_id.into(),
            agent_id: agent_id.into(),
            task_id: None,
            workspace_root,
            task_dir: None,
            run_dir: None,
            tool_permissions: ToolPermissions::default(),
            blob_store: None,
            user_message: None,
            depth: 0,
            root_run_id: None,
            parent_run_id: None,
            run_mode: None,
            caller_agent_id: None,
            history_mode: None,
            ui_context: None,
            mode: None,
            injection_plan: None,
            max_agent_depth: 4,
            max_callagent_per_run: 4,
        }
    }

    // === Builder 方法 ===

    pub fn with_task_id(mut self, task_id: impl Into<String>) -> Self {
        self.task_id = Some(task_id.into());
        self
    }

    pub fn with_task_dir(mut self, path: PathBuf) -> Self {
        self.task_dir = Some(path.clone());
        if let Ok(store) = BlobStore::new(&path) {
            self.blob_store = Some(Arc::new(store));
        }
        self
    }

    pub fn with_run_dir(mut self, path: PathBuf) -> Self {
        self.run_dir = Some(path);
        self
    }

    pub fn with_tool_permissions(mut self, permissions: ToolPermissions) -> Self {
        self.tool_permissions = permissions;
        self
    }

    pub fn with_depth(mut self, depth: u32) -> Self {
        self.depth = depth;
        self
    }

    pub fn with_root_run_id(mut self, root_run_id: impl Into<String>) -> Self {
        self.root_run_id = Some(root_run_id.into());
        self
    }

    pub fn with_parent_run_id(mut self, parent_run_id: impl Into<String>) -> Self {
        self.parent_run_id = Some(parent_run_id.into());
        self
    }

    pub fn with_run_mode(mut self, run_mode: Option<String>) -> Self {
        self.run_mode = run_mode;
        self
    }

    pub fn with_caller_agent_id(mut self, agent_id: Option<String>) -> Self {
        self.caller_agent_id = agent_id;
        self
    }

    pub fn with_history_mode(mut self, history_mode: Option<String>) -> Self {
        self.history_mode = history_mode;
        self
    }

    pub fn with_ui_context(mut self, ui_context: Option<RunStartContext>) -> Self {
        self.ui_context = ui_context;
        self
    }

    pub fn with_mode(mut self, mode: Option<String>) -> Self {
        self.mode = mode;
        self
    }

    pub fn with_injection_plan(mut self, injection_plan: Option<Arc<InjectionPlan>>) -> Self {
        self.injection_plan = injection_plan;
        self
    }

    pub fn with_user_message(mut self, user_message: Option<String>) -> Self {
        self.user_message = user_message;
        self
    }

    pub fn with_max_agent_depth(mut self, max_depth: u32) -> Self {
        self.max_agent_depth = max_depth;
        self
    }

    pub fn with_max_callagent_per_run(mut self, max_count: u32) -> Self {
        self.max_callagent_per_run = max_count;
        self
    }

    // === 路径解析 ===

    pub fn resolve_path(&self, path: &str) -> PathBuf {
        if path.starts_with("workspace://") {
            let relative = path.trim_start_matches("workspace://");
            self.workspace_root.join(relative)
        } else if path.starts_with("task://") {
            let relative = path.trim_start_matches("task://");
            self.task_dir.as_ref()
                .map(|d| d.join(relative))
                .unwrap_or_else(|| self.workspace_root.join(relative))
        } else if path.starts_with("run://") {
            let relative = path.trim_start_matches("run://");
            self.run_dir.as_ref()
                .map(|d| d.join(relative))
                .unwrap_or_else(|| self.workspace_root.join(relative))
        } else if std::path::Path::new(path).is_absolute() {
            PathBuf::from(path)
        } else {
            self.task_dir.as_ref()
                .map(|d| d.join(path))
                .unwrap_or_else(|| self.workspace_root.join(path))
        }
    }

    pub fn infer_call_source(&self) -> &'static str {
        match self.run_mode.as_deref() {
            Some("delegate") => "agent_request",
            Some("return") => "agent_result",
            _ => "user_input",
        }
    }
}

impl Default for RunnerContext {
    fn default() -> Self {
        Self::new("", "", PathBuf::new())
    }
}

impl std::fmt::Debug for RunnerContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RunnerContext")
            .field("run_id", &self.run_id)
            .field("agent_id", &self.agent_id)
            .field("task_id", &self.task_id)
            .field("workspace_root", &self.workspace_root)
            .field("task_dir", &self.task_dir)
            .field("depth", &self.depth)
            .finish()
    }
}