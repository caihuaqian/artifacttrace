//! External Runner Types - 外部智能体执行类型定义

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use artifacttrace_core::SessionYaml;

/// Output callback type for streaming external agent output
/// Called with (run_id, agent_id, task_id, call_id, content, content_type)
pub type OutputCallback = Arc<dyn Fn(&str, &str, &str, &str, &str, &str) + Send + Sync>;

/// Trace event callback type for pushing trace events to WebSocket
pub type TraceEventCallback = Arc<dyn Fn(&artifacttrace_core::TraceEvent) + Send + Sync>;

/// Execute context - 统一的执行参数结构
///
/// 包含所有 execute_xxx 函数需要的参数
#[derive(Clone)]
pub struct ExecuteContext {
    /// Run ID
    pub run_id: String,
    /// Agent ID
    pub agent_id: String,
    /// Task ID
    pub task_id: String,
    /// Workspace root directory
    pub workspace_dir: PathBuf,
    /// Session config
    pub session: SessionYaml,
    /// Layer 2: History summary
    pub history_summary: Option<String>,
    /// Layer 3: Recent conversation
    pub recent_conversation: Option<String>,
    /// Layer 4: Task context (TASK.md + SKILLS.md)
    pub context_update: Option<String>,
    /// Layer 6/7: User message (for send)
    pub msg: Option<String>,
    /// Layer 6: Selected content
    pub selected_content: Option<String>,
    /// Output callback for streaming
    pub output_callback: Option<OutputCallback>,
    /// Event callback for trace events
    pub event_callback: Option<TraceEventCallback>,
    /// Cancel flag
    pub cancel_flag: Option<Arc<AtomicBool>>,
}

impl std::fmt::Debug for ExecuteContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ExecuteContext")
            .field("run_id", &self.run_id)
            .field("agent_id", &self.agent_id)
            .field("task_id", &self.task_id)
            .field("workspace_dir", &self.workspace_dir)
            .field("session", &self.session)
            .field("history_summary", &self.history_summary)
            .field("recent_conversation", &self.recent_conversation)
            .field("context_update", &self.context_update)
            .field("msg", &self.msg)
            .field("selected_content", &self.selected_content)
            .field("output_callback", &self.output_callback.as_ref().map(|_| "OutputCallback"))
            .field("event_callback", &self.event_callback.as_ref().map(|_| "TraceEventCallback"))
            .field("cancel_flag", &self.cancel_flag)
            .finish()
    }
}

impl Default for ExecuteContext {
    fn default() -> Self {
        Self {
            run_id: String::new(),
            agent_id: String::new(),
            task_id: String::new(),
            workspace_dir: PathBuf::new(),
            session: SessionYaml::default(),
            history_summary: None,
            recent_conversation: None,
            context_update: None,
            msg: None,
            selected_content: None,
            output_callback: None,
            event_callback: None,
            cancel_flag: None,
        }
    }
}

/// Runner return result from runner.sh output/return.json
#[derive(Debug, Clone)]
pub struct RunnerResult {
    pub run_id: String,
    pub session_id: Option<String>,
    pub status: String,
    pub message: String,
    pub duration_ms: u64,
    pub model_call_id: Option<String>,
    pub takeover_type: Option<String>,
    pub takeover_url: Option<String>,
    pub takeover_command: Option<String>,
    pub session_status: Option<String>,
    pub can_takeover: Option<bool>,
    pub error: Option<String>,
}

/// Input files for runner commands (written to $INPUT_DIR)
#[derive(Debug, Clone, Default)]
pub struct InputFiles {
    /// msg.md (init/send 需要)
    pub msg: Option<String>,
    /// context_update.md (update-context 需要) - 整体上下文更新内容
    pub context_update: Option<String>,
    /// history_summary.md (send 需要) - 历史摘要，框架从 trace.jsonl 生成
    pub history_summary: Option<String>,
    /// recent_conversation.md (send 需要) - 最近对话，框架从 trace.jsonl 生成
    pub recent_conversation: Option<String>,
    /// selected_content.md (send 可选) - 用户选中的代码/文本
    pub selected_content: Option<String>,
}

/// Run directory configuration for different commands
#[derive(Debug, Clone)]
pub enum RunDirConfig {
    /// Create new run directory (send/update-context)
    /// 这些命令需要记录执行过程，放到 .at/run/run_xxx/
    NewRun {
        runs_dir: PathBuf,
        run_id: String,
    },
    /// Use agent directory with init subdirectory (init)
    /// init 放到 .at/external_agents/{agent_id}/init_{时间戳}/
    AgentInitDir {
        agent_dir: PathBuf,
        init_id: String,
    },
    /// Use agent directory with status subdirectory (status)
    /// status 放到 .at/external_agents/{agent_id}/status_{时间戳}/
    AgentStatusDir {
        agent_dir: PathBuf,
        status_id: String,
    },
    /// Use agent directory with takeover subdirectory (takeover)
    /// takeover 放到 .at/external_agents/{agent_id}/takeover_{时间戳}/
    AgentTakeoverDir {
        agent_dir: PathBuf,
        takeover_id: String,
    },
}