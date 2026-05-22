//! Request payload type definitions.

use serde::{Deserialize, Serialize};

// ============================================================================
// Task request params
// ============================================================================

/// tasks.list params
#[derive(Debug, Clone, Deserialize)]
pub struct TasksListParams {
    #[serde(default)]
    pub filter: Option<String>,
}

/// tasks.create params
#[derive(Debug, Clone, Deserialize)]
pub struct TasksCreateParams {
    pub title: String,
    /// Template ID to copy from templates/{template_id}
    #[serde(default)]
    pub template_id: Option<String>,
    /// Task description (written to TASK.md)
    #[serde(default)]
    pub description: Option<String>,
}

/// tasks.update params - update task properties
#[derive(Debug, Clone, Deserialize)]
pub struct TasksUpdateParams {
    pub task_id: String,
    /// User marked status ("completed" | "in_progress" | null to clear)
    #[serde(default)]
    pub marked_status: Option<String>,
    /// Task title (optional, for future extension)
    #[serde(default)]
    pub title: Option<String>,
}

/// tasks.get params
#[derive(Debug, Clone, Deserialize)]
pub struct TasksGetParams {
    pub task_id: String,
}

/// tasks.browse params - browse Task directory structure
#[derive(Debug, Clone, Deserialize)]
pub struct TasksBrowseParams {
    /// Task ID
    pub task_id: String,
    /// Subpath (relative to task directory), default empty (browse root)
    #[serde(default)]
    pub path: Option<String>,
}

/// tasks.delete_file params - delete file in Task directory
#[derive(Debug, Clone, Deserialize)]
pub struct TasksDeleteFileParams {
    /// Task ID
    pub task_id: String,
    /// File path (relative to task directory)
    pub path: String,
}

/// tasks.subscribe params - subscribe to all Agent events under Task
#[derive(Debug, Clone, Deserialize)]
pub struct TasksSubscribeParams {
    /// Task ID
    pub task_id: String,
}

/// tasks.export_prompt params - export prompt
#[derive(Debug, Clone, Deserialize)]
pub struct TasksExportPromptParams {
    /// Task ID
    pub task_id: String,
    /// Agent ID (for getting history)
    pub agent_id: Option<String>,
    /// User input (Layer 7)
    pub user_input: Option<String>,
    /// UI context (selection, expanded_dirs, tab_attention)
    #[serde(default)]
    pub context: Option<artifacttrace_core::RunStartContext>,
    /// History message limit
    #[serde(default = "default_history_limit")]
    pub history_limit: usize,
    /// Injection plan (for Layer 4 and Layer 6 file loading)
    #[serde(default)]
    pub injection_plan: Option<artifacttrace_core::InjectionPlan>,
}

fn default_history_limit() -> usize { 20 }

// ============================================================================
// Run request params
// ============================================================================

/// runs.get params
#[derive(Debug, Clone, Deserialize)]
pub struct RunsGetParams {
    pub run_id: String,
}

/// runs.delete params - delete Run
#[derive(Debug, Clone, Deserialize)]
pub struct RunsDeleteParams {
    pub run_id: String,
}

/// runs.stop params - stop Run
#[derive(Debug, Clone, Deserialize)]
pub struct RunsStopParams {
    pub run_id: String,
}

/// runs.start params - supports three modes
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct RunsStartParams {
    /// Start existing run (alternative to task_id/agent_id)
    #[serde(default)]
    pub run_id: Option<String>,

    /// Task ID for new run (alternative to agent_id alone)
    #[serde(default)]
    pub task_id: Option<String>,

    /// Agent ID for new run
    #[serde(default)]
    pub agent_id: Option<String>,

    /// Run mode: "task" or "agent"
    /// - "task": default mode, requires task_id + agent_id
    /// - "agent": agent mode, only needs agent_id, working dir is agents/{agent_id}
    #[serde(default)]
    pub mode: Option<String>,

    /// History message loading mode (for task mode)
    /// - "one_on_one": default, only load current agent's conversation history
    /// - "workgroup": load all agents' conversation history under task (group memory)
    #[serde(default)]
    pub history_mode: Option<String>,

    /// Input parameters for new run
    #[serde(default)]
    pub inputs: Option<serde_json::Value>,

    /// UI context info (file focus, selected text, etc.)
    #[serde(default)]
    pub context: Option<artifacttrace_core::RunStartContext>,

    // ========== Multi-agent scheduling extension fields ==========

    /// Call origin
    /// - "user": user initiated directly
    /// - agent_id: initiated by an agent
    #[serde(default)]
    pub call_from: Option<String>,

    /// Parent run ID (for delegation chain)
    #[serde(default)]
    pub parent_run_id: Option<String>,

    /// Root run ID (root of entire task chain)
    #[serde(default)]
    pub root_run_id: Option<String>,

    /// Delegation depth (0 = user initiated, 1 = coordinator delegated, 2+ = deeper)
    #[serde(default)]
    pub depth: u32,

    /// run mode
    /// - "user_reply": reply to user directly
    /// - "delegate": delegate to child agent
    /// - "return": child agent returns result
    #[serde(default)]
    pub run_mode: Option<String>,

    /// Parent agent ID (for return run creation)
    /// When run_mode is "delegate", records the delegating agent
    #[serde(default)]
    pub parent_agent_id: Option<String>,

    /// 上下文注入计划（用户修改后的完整 plan）
    /// 前端通过 runs.estimate 获取默认 plan → 用户修改 → 传递完整的修改后 plan
    #[serde(default)]
    pub injection_plan: Option<artifacttrace_core::InjectionPlan>,

    /// 注入文件列表（call_agent 可选参数）
    /// 这些文件会被注入到子智能体的 Working Set (Layer 7)
    /// 路径相对于 task 目录
    #[serde(default)]
    pub injected_files: Option<Vec<String>>,
}

impl Default for RunsStartParams {
    fn default() -> Self {
        Self {
            run_id: None,
            task_id: None,
            agent_id: None,
            mode: None,
            history_mode: None,
            inputs: None,
            context: None,
            call_from: None,
            parent_run_id: None,
            root_run_id: None,
            depth: 0,
            run_mode: None,
            parent_agent_id: None,
            injection_plan: None,
            injected_files: None,
        }
    }
}

/// runs.list params - get runs list with events (detail mode)
#[derive(Debug, Clone, Deserialize)]
pub struct RunsListParams {
    /// Task ID (with agent_id to identify a set of runs)
    #[serde(default)]
    pub task_id: Option<String>,
    /// Agent ID
    #[serde(default)]
    pub agent_id: Option<String>,
    /// Offset for pagination (default 0)
    #[serde(default)]
    pub offset: usize,
    /// Return count (default 20)
    #[serde(default)]
    pub count: Option<usize>,
}

/// agents.subscribe params - subscribe to real-time events for agent execution
#[derive(Debug, Clone, Deserialize)]
pub struct AgentsSubscribeParams {
    /// Agent ID
    pub agent_id: String,
    /// Task ID (optional, for task mode; if not specified, uses "agent:{agent_id}")
    #[serde(default)]
    pub task_id: Option<String>,
}

/// agents.unsubscribe params
#[derive(Debug, Clone, Deserialize)]
pub struct AgentsUnsubscribeParams {
    pub agent_id: String,
    #[serde(default)]
    pub task_id: Option<String>,
}

// ============================================================================
// Queue params
// ============================================================================

/// runs.get_queue params - get queue status
#[derive(Debug, Clone, Deserialize)]
pub struct RunsGetQueueParams {
    /// Task ID
    pub task_id: String,
    /// Agent ID (optional, if not specified returns all agents' queues)
    #[serde(default)]
    pub agent_id: Option<String>,
}

/// runs.cancel_queued params - cancel queued request
#[derive(Debug, Clone, Deserialize)]
pub struct RunsCancelQueuedParams {
    /// Queue item ID
    pub queue_id: String,
}

/// tools.cancel params - cancel running tool
#[derive(Debug, Clone, Deserialize)]
pub struct ToolsCancelParams {
    /// Tool call ID to cancel
    pub tool_call_id: String,
}

/// runs.clear_queue params - clear queue
#[derive(Debug, Clone, Deserialize)]
pub struct RunsClearQueueParams {
    /// Task ID
    pub task_id: String,
    /// Agent ID (optional, if not specified clears all agents' queues)
    #[serde(default)]
    pub agent_id: Option<String>,
}

/// Queue item info
#[derive(Debug, Clone, Serialize)]
pub struct QueueItemInfo {
    /// Queue item ID
    pub queue_id: String,
    /// Task ID
    pub task_id: String,
    /// Agent ID
    pub agent_id: String,
    /// Enqueued time (Unix timestamp milliseconds)
    pub enqueued_at: i64,
    /// Request content summary
    pub prompt_summary: String,
    /// Call source
    pub call_from: Option<String>,
    /// Delegation depth
    pub depth: u32,
}

// ============================================================================
// Agent request params
// ============================================================================

/// agents.list params
#[derive(Debug, Clone, Deserialize)]
pub struct AgentsListParams {
    #[serde(default)]
    pub filter: Option<String>,
}

/// agents.get params
#[derive(Debug, Clone, Deserialize)]
pub struct AgentsGetParams {
    pub agent_id: String,
}

/// agents.create params
#[derive(Debug, Clone, Deserialize)]
pub struct AgentsCreateParams {
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub avatar: Option<String>,
    #[serde(default)]
    pub default_model: Option<String>,
    #[serde(default)]
    pub tool_permissions: Option<artifacttrace_core::ToolPermissions>,
}

/// agents.update params
#[derive(Debug, Clone, Deserialize)]
pub struct AgentsUpdateParams {
    pub agent_id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub avatar: Option<String>,
    #[serde(default)]
    pub default_model: Option<String>,
    #[serde(default)]
    pub tool_permissions: Option<artifacttrace_core::ToolPermissions>,
}

/// agents.delete params
#[derive(Debug, Clone, Deserialize)]
pub struct AgentsDeleteParams {
    pub agent_id: String,
}

/// agents.history params - get Agent's history runs
#[derive(Debug, Clone, Deserialize)]
pub struct AgentsHistoryParams {
    pub agent_id: String,
    /// Optional run_id, if specified returns detailed messages for that run
    #[serde(default)]
    pub run_id: Option<String>,
}

// ============================================================================
// Artifact request params
// ============================================================================

/// artifacts.list params
#[derive(Debug, Clone, Deserialize)]
pub struct ArtifactsListParams {
    pub task_id: String,
}

/// artifacts.mark params
#[derive(Debug, Clone, Deserialize)]
pub struct ArtifactsMarkParams {
    pub task_id: String,
    pub path: String,
}

/// artifacts.unmark params
#[derive(Debug, Clone, Deserialize)]
pub struct ArtifactsUnmarkParams {
    pub task_id: String,
    pub path: String,
}

/// artifacts.global_list params - cross workspace query
#[derive(Debug, Clone, Deserialize)]
pub struct ArtifactsGlobalListParams {
    /// Filter task_id
    #[serde(default)]
    pub task_id: Option<String>,
    /// Filter extension
    #[serde(default)]
    pub ext: Option<String>,
    /// Filter role
    #[serde(default)]
    pub role: Option<String>,
    /// Search keyword (name/path)
    #[serde(default)]
    pub search: Option<String>,
    /// Pagination offset
    #[serde(default)]
    pub offset: Option<usize>,
    /// Pagination count
    #[serde(default)]
    pub limit: Option<usize>,
}

/// artifacts.search params - search artifact
#[derive(Debug, Clone, Deserialize)]
pub struct ArtifactsSearchParams {
    /// Search keyword
    pub query: String,
    /// Filter task_id
    #[serde(default)]
    pub task_id: Option<String>,
    /// Pagination offset
    #[serde(default)]
    pub offset: Option<usize>,
    /// Pagination count
    #[serde(default)]
    pub limit: Option<usize>,
}

/// artifacts.get params - get single artifact detail
#[derive(Debug, Clone, Deserialize)]
pub struct ArtifactsGetParams {
    /// Artifact ID
    pub artifact_id: String,
}

/// artifacts.trace params - get artifact upstream/downstream relations
#[derive(Debug, Clone, Deserialize)]
pub struct ArtifactsTraceParams {
    /// Artifact ID
    pub artifact_id: String,
}

/// artifacts.reindex params - rebuild index
#[derive(Debug, Clone, Deserialize)]
pub struct ArtifactsReindexParams {
    /// Force rebuild (clear existing index)
    #[serde(default)]
    pub force: Option<bool>,
}

// ============================================================================
// Trace request params
// ============================================================================

/// trace.get params
#[derive(Debug, Clone, Deserialize)]
pub struct TraceGetParams {
    pub run_id: String,
}

/// trace.get_relations params - get data_id upstream/downstream relations
#[derive(Debug, Clone, Deserialize)]
pub struct TraceGetRelationsParams {
    /// Data ID (file path, user_message, etc.) - query runs related to this data
    #[serde(default)]
    pub data_id: Option<String>,
    /// Run ID - query data related to this run
    #[serde(default)]
    pub run_id: Option<String>,
    /// Optional task_id to limit scope
    #[serde(default)]
    pub task_id: Option<String>,
}

// ============================================================================
// History request params
// ============================================================================

/// history.compact params
#[derive(Debug, Clone, Deserialize)]
pub struct HistoryCompactParams {
    /// Task ID
    pub task_id: String,
    /// Agent ID (optional, needed for workgroup mode)
    #[serde(default)]
    pub agent_id: Option<String>,
    /// Keep recent message count
    #[serde(default = "default_keep_recent")]
    pub keep_recent: usize,
}

fn default_keep_recent() -> usize { 5 }

/// history.compact response payload
#[derive(Debug, Clone, Serialize)]
pub struct HistoryCompactResultPayload {
    /// New generated summary ID
    pub summary_id: String,
    /// Compacted run count
    pub compacted_runs: usize,
    /// Original messages token count
    pub original_tokens: usize,
    /// Summary token count
    pub summary_tokens: usize,
    /// Saved token count
    pub saved_tokens: usize,
}

// ============================================================================
// Event payloads
// ============================================================================

/// Task History Stats update event payload
#[derive(Debug, Clone, Serialize)]
pub struct TaskHistoryStatsPayload {
    /// Task ID
    pub task_id: String,
    /// History Summary token count (exact)
    pub history_summary_tokens: usize,
    /// History messages token count (exact)
    pub history_messages_tokens: usize,
    /// Has Compact Summary
    pub has_summary: bool,
    /// Recent message count
    pub recent_messages_count: usize,
}

// ============================================================================
// External Agents request params
// ============================================================================

/// external_agents.list_templates params - list available external agent templates
#[derive(Debug, Clone, Deserialize)]
pub struct ExternalAgentsListTemplatesParams {
}

/// external_agents.list params - list initialized external agents for a task
#[derive(Debug, Clone, Deserialize)]
pub struct ExternalAgentsListParams {
    pub task_id: String,
}

/// external_agents.init params - initialize external agent session for a task
#[derive(Debug, Clone, Deserialize)]
pub struct ExternalAgentsInitParams {
    pub task_id: String,
    pub agent_id: String,
}

/// external_agents.status params - query external agent status
#[derive(Debug, Clone, Deserialize)]
pub struct ExternalAgentsStatusParams {
    pub task_id: String,
    pub agent_id: String,
}

/// external_agents.update_context params - update external agent context
#[derive(Debug, Clone, Deserialize)]
pub struct ExternalAgentsUpdateContextParams {
    pub task_id: String,
    pub agent_id: String,
    /// Context update content (will be written to input/context_update.md)
    #[serde(default)]
    pub context_update: Option<String>,
    /// History summary content (optional, generated from trace.jsonl)
    #[serde(default)]
    pub history_summary: Option<String>,
    /// Recent conversation content (optional, from trace.jsonl)
    #[serde(default)]
    pub recent_conversation: Option<String>,
}

/// external_agents.takeover params - takeover external agent session
#[derive(Debug, Clone, Deserialize)]
pub struct ExternalAgentsTakeoverParams {
    pub task_id: String,
    pub agent_id: String,
}