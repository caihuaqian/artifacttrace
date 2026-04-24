//! StepContext - 执行上下文（暂时保留，Phase 5 后可能删除）

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::RwLock;
use super::RunnerContext;
use crate::tool_context::ToolContext;

/// Event callback type
pub type EventCallback = Box<dyn Fn(&str, &str) + Send + Sync>;

/// Step 执行上下文
pub struct StepContext {
    pub step_id: String,
    pub runner_ctx: Arc<RunnerContext>,
    pub tool_context: Option<Arc<ToolContext>>,
    pub tool_call_id: Option<String>,
    pub event_callback: Option<Arc<EventCallback>>,
}

impl StepContext {
    pub fn is_cancelled(&self) -> bool {
        self.tool_context.as_ref()
            .map(|tc| tc.is_cancelled())
            .unwrap_or(false)
    }

    pub fn emit_output(&self, tool_name: &str, stream: &str, data: &str) {
        if self.is_cancelled() { return; }
        if let Some(tc) = &self.tool_context {
            tc.emit_output(stream, data);
        }
    }

    pub fn update_pid(&self, pid: u32) {
        if let Some(tc) = &self.tool_context {
            tc.update_pid(pid);
        }
    }

    pub fn emit_event(&self, event_type: &str, data: &str) {
        if let Some(cb) = &self.event_callback {
            cb(event_type, data);
        }
    }

    pub fn run_id(&self) -> &str { &self.runner_ctx.run_id }
    pub fn agent_id(&self) -> &str { &self.runner_ctx.agent_id }
    pub fn task_id(&self) -> Option<&str> { self.runner_ctx.task_id.as_deref() }
    pub fn workspace_root(&self) -> &Path { &self.runner_ctx.workspace_root }
    pub fn task_dir(&self) -> Option<&Path> { self.runner_ctx.task_dir.as_deref() }
    pub fn resolve_path(&self, path: &str) -> std::path::PathBuf { self.runner_ctx.resolve_path(path) }
}

impl Clone for StepContext {
    fn clone(&self) -> Self {
        Self {
            step_id: self.step_id.clone(),
            runner_ctx: self.runner_ctx.clone(),
            tool_context: self.tool_context.clone(),
            tool_call_id: self.tool_call_id.clone(),
            event_callback: self.event_callback.clone(),
        }
    }
}

impl std::fmt::Debug for StepContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StepContext")
            .field("step_id", &self.step_id)
            .field("run_id", &self.runner_ctx.run_id)
            .finish()
    }
}