//! Runner context for tool execution.

use std::path::PathBuf;
use std::sync::Arc;
use artifacttrace_core::{ToolPermissions, RunStartContext};
use crate::runner::blob_store::BlobStore;
use crate::runner::EventCallback;

/// Runner context passed to tools during execution.
#[derive(Clone)]
pub struct RunnerContext {
    /// Run ID.
    pub run_id: String,
    /// Step ID.
    pub step_id: String,
    /// Agent ID.
    pub agent_id: String,
    /// Task ID (for artifact checking).
    pub task_id: Option<String>,
    /// Workspace root directory.
    pub workspace_root: PathBuf,
    /// Task directory (if different from workspace root).
    pub task_dir: Option<PathBuf>,
    /// Run directory.
    pub run_dir: Option<PathBuf>,
    /// Tool permissions from agent configuration.
    pub tool_permissions: ToolPermissions,
    /// BlobStore for version tracking (optional, only for task mode).
    pub blob_store: Option<Arc<BlobStore>>,
    /// User message for this Run (for commit_message in version tracking).
    pub user_message: Option<String>,

    // ========== 事件推送 ==========

    /// Event callback for emitting events (shell output chunks, etc.)
    pub event_callback: Option<Arc<EventCallback>>,

    /// Current tool call ID (for emitting tool_output_chunk events)
    pub tool_call_id: Option<String>,

    // ========== 多智能体调度字段 ==========

    /// 委托深度（0 = 用户直接发起，1 = 协调者委托，2+ = 更深层）
    pub depth: u32,

    /// 根 run ID（整个任务链的根）
    pub root_run_id: Option<String>,

    /// 父 run ID（用于委托链路）
    pub parent_run_id: Option<String>,

    // ========== 全局配置 ==========

    /// 最大 agent 委托深度
    pub max_agent_depth: u32,

    /// 每个 run 最多调用的 callagent 次数
    pub max_callagent_per_run: u32,

    // ========== 调用来源信息 ==========

    /// Run 模式: None / "delegate" / "return"
    pub run_mode: Option<String>,

    /// 调用者 agent ID（用于消息格式化）
    pub caller_agent_id: Option<String>,

    // ========== 继承参数（callagent 需要传递给子 run）==========

    /// 历史消息加载模式
    /// - "one_on_one": 单聊模式，只加载当前 agent 的历史
    /// - "workgroup": 群聊模式，加载所有 agent 的历史
    pub history_mode: Option<String>,

    /// UI 上下文信息（文件焦点、选中文本等）
    pub ui_context: Option<RunStartContext>,

    /// 运行模式: "task" 或 "agent"
    pub mode: Option<String>,
}

impl RunnerContext {
    /// Create a new runner context.
    pub fn new(
        run_id: impl Into<String>,
        step_id: impl Into<String>,
        agent_id: impl Into<String>,
        workspace_root: PathBuf,
    ) -> Self {
        Self {
            run_id: run_id.into(),
            step_id: step_id.into(),
            agent_id: agent_id.into(),
            task_id: None,
            workspace_root,
            task_dir: None,
            run_dir: None,
            tool_permissions: ToolPermissions::default(),
            blob_store: None,
            user_message: None,
            event_callback: None,
            tool_call_id: None,
            depth: 0,
            root_run_id: None,
            parent_run_id: None,
            max_agent_depth: 4,
            max_callagent_per_run: 4,
            run_mode: None,
            caller_agent_id: None,
            history_mode: None,
            ui_context: None,
            mode: None,
        }
    }

    /// Set the task ID.
    pub fn with_task_id(mut self, task_id: impl Into<String>) -> Self {
        self.task_id = Some(task_id.into());
        self
    }

    /// Set the task directory.
    pub fn with_task_dir(mut self, path: PathBuf) -> Self {
        self.task_dir = Some(path.clone());
        // 自动初始化 BlobStore
        if let Ok(store) = BlobStore::new(&path) {
            self.blob_store = Some(Arc::new(store));
        }
        self
    }

    /// Set the run directory.
    pub fn with_run_dir(mut self, path: PathBuf) -> Self {
        self.run_dir = Some(path);
        self
    }

    /// Set tool permissions.
    pub fn with_tool_permissions(mut self, permissions: ToolPermissions) -> Self {
        self.tool_permissions = permissions;
        self
    }

    /// Set the depth for multi-agent scheduling.
    pub fn with_depth(mut self, depth: u32) -> Self {
        self.depth = depth;
        self
    }

    /// Set the root run ID for multi-agent scheduling.
    pub fn with_root_run_id(mut self, root_run_id: impl Into<String>) -> Self {
        self.root_run_id = Some(root_run_id.into());
        self
    }

    /// Set the parent run ID for multi-agent scheduling.
    pub fn with_parent_run_id(mut self, parent_run_id: impl Into<String>) -> Self {
        self.parent_run_id = Some(parent_run_id.into());
        self
    }

    /// Set max agent depth.
    pub fn with_max_agent_depth(mut self, max_depth: u32) -> Self {
        self.max_agent_depth = max_depth;
        self
    }

    /// Set max callagent per run.
    pub fn with_max_callagent_per_run(mut self, max_count: u32) -> Self {
        self.max_callagent_per_run = max_count;
        self
    }

    /// Set run mode.
    pub fn with_run_mode(mut self, run_mode: Option<String>) -> Self {
        self.run_mode = run_mode;
        self
    }

    /// Set caller agent ID.
    pub fn with_caller_agent_id(mut self, agent_id: Option<String>) -> Self {
        self.caller_agent_id = agent_id;
        self
    }

    /// Set history mode (for callagent inheritance).
    pub fn with_history_mode(mut self, history_mode: Option<String>) -> Self {
        self.history_mode = history_mode;
        self
    }

    /// Set UI context (for callagent inheritance).
    pub fn with_ui_context(mut self, ui_context: Option<RunStartContext>) -> Self {
        self.ui_context = ui_context;
        self
    }

    /// Set mode (for callagent inheritance).
    pub fn with_mode(mut self, mode: Option<String>) -> Self {
        self.mode = mode;
        self
    }

    /// Set user message (for version tracking commit_message).
    pub fn with_user_message(mut self, user_message: Option<String>) -> Self {
        self.user_message = user_message;
        self
    }

    /// Set event callback (for emitting events like shell output chunks).
    pub fn with_event_callback(mut self, callback: Option<Arc<EventCallback>>) -> Self {
        self.event_callback = callback;
        self
    }

    /// Set tool call ID (for emitting tool_output_chunk events).
    pub fn with_tool_call_id(mut self, tool_call_id: impl Into<String>) -> Self {
        self.tool_call_id = Some(tool_call_id.into());
        self
    }

    /// Emit an event through the callback if set.
    pub fn emit_event(&self, event_type: &str, data: &str) {
        if let Some(callback) = &self.event_callback {
            callback(event_type, data);
        }
    }

    /// Infer call source type based on run_mode.
    /// Returns data_type name for consistency.
    pub fn infer_call_source(&self) -> &'static str {
        match self.run_mode.as_deref() {
            Some("delegate") => "agent_request",
            Some("return") => "agent_result",
            _ => "user_input",
        }
    }

    /// Resolve a path relative to task directory (or workspace root if no task dir).
    ///
    /// Path resolution rules:
    /// - `workspace://path` → workspace_root/path
    /// - `task://path` → task_dir/path (or workspace_root/path if no task_dir)
    /// - `run://path` → run_dir/path (or workspace_root/path if no run_dir)
    /// - `/absolute/path` → /absolute/path (absolute paths are preserved)
    /// - `relative/path` → task_dir/path (or workspace_root/path if no task_dir)
    pub fn resolve_path(&self, path: &str) -> PathBuf {
        // Handle special prefixes
        if path.starts_with("workspace://") {
            let relative = path.trim_start_matches("workspace://");
            self.workspace_root.join(relative)
        } else if path.starts_with("task://") {
            let relative = path.trim_start_matches("task://");
            self.task_dir
                .as_ref()
                .map(|d| d.join(relative))
                .unwrap_or_else(|| self.workspace_root.join(relative))
        } else if path.starts_with("run://") {
            let relative = path.trim_start_matches("run://");
            self.run_dir
                .as_ref()
                .map(|d| d.join(relative))
                .unwrap_or_else(|| self.workspace_root.join(relative))
        } else if std::path::Path::new(path).is_absolute() {
            // Absolute path - use as-is
            PathBuf::from(path)
        } else {
            // Relative path - resolve to task_dir if set, otherwise workspace_root
            self.task_dir
                .as_ref()
                .map(|d| d.join(path))
                .unwrap_or_else(|| self.workspace_root.join(path))
        }
    }

    /// Get the workspace root as string.
    pub fn workspace_root_str(&self) -> String {
        self.workspace_root.to_string_lossy().to_string()
    }

    /// Check if a file is an artifact (protected from overwrite).
    /// Returns the relative path if it's an artifact, None otherwise.
    pub fn check_artifact(&self, path: &str) -> Option<String> {
        // Need task_id to check artifacts
        let _task_id = self.task_id.as_ref()?;

        // Get the relative path
        let relative_path = if path.starts_with("workspace://") ||
                             path.starts_with("task://") ||
                             path.starts_with("run://") ||
                             std::path::Path::new(path).is_absolute() {
            // For absolute paths, check if it's within the task directory
            let resolved = self.resolve_path(path);
            if let Some(task_dir) = &self.task_dir {
                resolved.strip_prefix(task_dir).ok()?.to_string_lossy().to_string()
            } else {
                return None; // Not within task directory
            }
        } else {
            path.to_string()
        };

        // Check using the global artifact registry
        // This uses a blocking call to check the artifact status
        // For async context, we use try_read to avoid blocking
        let is_artifact = artifacttrace_workspace::ArtifactRegistry::new(
            self.task_dir.as_ref()?.clone()
        ).ok()?.is_artifact(&relative_path);

        if is_artifact {
            Some(relative_path)
        } else {
            None
        }
    }
}

impl Default for RunnerContext {
    fn default() -> Self {
        Self {
            run_id: String::new(),
            step_id: String::new(),
            agent_id: String::new(),
            task_id: None,
            workspace_root: PathBuf::new(),
            task_dir: None,
            run_dir: None,
            tool_permissions: ToolPermissions::default(),
            blob_store: None,
            user_message: None,
            event_callback: None,
            tool_call_id: None,
            depth: 0,
            root_run_id: None,
            parent_run_id: None,
            max_agent_depth: 4,
            max_callagent_per_run: 4,
            run_mode: None,
            caller_agent_id: None,
            history_mode: None,
            ui_context: None,
            mode: None,
        }
    }
}

impl std::fmt::Debug for RunnerContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RunnerContext")
            .field("run_id", &self.run_id)
            .field("step_id", &self.step_id)
            .field("agent_id", &self.agent_id)
            .field("task_id", &self.task_id)
            .field("workspace_root", &self.workspace_root)
            .field("task_dir", &self.task_dir)
            .field("run_dir", &self.run_dir)
            .field("tool_permissions", &self.tool_permissions)
            .field("blob_store", &self.blob_store)
            .field("user_message", &self.user_message)
            .field("event_callback", &"<callback>")
            .field("tool_call_id", &self.tool_call_id)
            .field("depth", &self.depth)
            .field("root_run_id", &self.root_run_id)
            .field("parent_run_id", &self.parent_run_id)
            .field("max_agent_depth", &self.max_agent_depth)
            .field("max_callagent_per_run", &self.max_callagent_per_run)
            .field("run_mode", &self.run_mode)
            .field("caller_agent_id", &self.caller_agent_id)
            .field("history_mode", &self.history_mode)
            .field("ui_context", &self.ui_context)
            .field("mode", &self.mode)
            .finish()
    }
}