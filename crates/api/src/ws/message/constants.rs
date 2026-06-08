//! Message type constants.

// ============================================================================
// Task methods
// ============================================================================

/// Task related methods
pub const MSG_TASKS_LIST: &str = "tasks.list";
pub const MSG_TASKS_CREATE: &str = "tasks.create";
pub const MSG_TASKS_GET: &str = "tasks.get";
pub const MSG_TASKS_BROWSE: &str = "tasks.browse";
pub const MSG_TASKS_DELETE_FILE: &str = "tasks.delete_file";
pub const MSG_TASKS_SUBSCRIBE: &str = "tasks.subscribe";
pub const MSG_TASKS_UPDATE: &str = "tasks.update";
pub const MSG_TASKS_DELETE: &str = "tasks.delete";
pub const MSG_TASKS_EXPORT_PROMPT: &str = "tasks.export_prompt";

// ============================================================================
// Agent methods
// ============================================================================

/// Agent related methods
pub const MSG_AGENTS_LIST: &str = "agents.list";
pub const MSG_AGENTS_GET: &str = "agents.get";
pub const MSG_AGENTS_CREATE: &str = "agents.create";
pub const MSG_AGENTS_UPDATE: &str = "agents.update";
pub const MSG_AGENTS_DELETE: &str = "agents.delete";
pub const MSG_AGENTS_HISTORY: &str = "agents.history";
pub const MSG_AGENTS_SUBSCRIBE: &str = "agents.subscribe";
pub const MSG_AGENTS_UNSUBSCRIBE: &str = "agents.unsubscribe";

// ============================================================================
// Settings methods
// ============================================================================

/// Settings related methods
pub const MSG_SETTINGS_GET: &str = "settings.get";
pub const MSG_SETTINGS_UPDATE: &str = "settings.update";

// ============================================================================
// Tools methods
// ============================================================================

/// Tools related methods
pub const MSG_TOOLS_LIST: &str = "tools.list";
pub const MSG_TOOLS_CANCEL: &str = "tools.cancel";
pub const MSG_TOOLS_SWITCH_ASYNC: &str = "tools.switch_async";
pub const MSG_TOOLS_STATUS: &str = "tools.status";
pub const MSG_TOOLS_LIST_RUNNING: &str = "tools.list_running";

// ============================================================================
// Run methods
// ============================================================================

/// Run related methods
pub const MSG_RUNS_GET: &str = "runs.get";
pub const MSG_RUNS_START: &str = "runs.start";
pub const MSG_RUNS_STOP: &str = "runs.stop";
pub const MSG_RUNS_DELETE: &str = "runs.delete";
pub const MSG_RUNS_LIST: &str = "runs.list";
pub const MSG_RUNS_TOKEN_STATS: &str = "runs.token_stats";
pub const MSG_RUNS_ESTIMATE: &str = "runs.estimate";
pub const MSG_RUNS_GET_QUEUE: &str = "runs.get_queue";
pub const MSG_RUNS_CANCEL_QUEUED: &str = "runs.cancel_queued";
pub const MSG_RUNS_CLEAR_QUEUE: &str = "runs.clear_queue";

// ============================================================================
// History methods
// ============================================================================

/// History related methods
pub const MSG_HISTORY_COMPACT: &str = "history.compact";

// ============================================================================
// Trace methods
// ============================================================================

/// Trace related methods
pub const MSG_TRACE_GET: &str = "trace.get";
pub const MSG_TRACE_GET_RELATIONS: &str = "trace.get_relations";

// ============================================================================
// Artifact methods
// ============================================================================

/// Artifact related methods
pub const MSG_ARTIFACTS_LIST: &str = "artifacts.list";
pub const MSG_ARTIFACTS_MARK: &str = "artifacts.mark";
pub const MSG_ARTIFACTS_UNMARK: &str = "artifacts.unmark";
pub const MSG_ARTIFACTS_GLOBAL_LIST: &str = "artifacts.global_list";
pub const MSG_ARTIFACTS_SEARCH: &str = "artifacts.search";
pub const MSG_ARTIFACTS_GET: &str = "artifacts.get";
pub const MSG_ARTIFACTS_TRACE: &str = "artifacts.trace";
pub const MSG_ARTIFACTS_REINDEX: &str = "artifacts.reindex";
pub const MSG_ARTIFACTS_FILTERS: &str = "artifacts.filters";
pub const MSG_ARTIFACTS_INIT_INDEX: &str = "artifacts.init_index";
pub const MSG_ARTIFACTS_INDEX_STATUS: &str = "artifacts.index_status";

// ============================================================================
// System messages
// ============================================================================

/// System messages
pub const MSG_HELLO: &str = "hello";
pub const MSG_PING: &str = "ping";
pub const MSG_CONNECTED: &str = "connected";

// ============================================================================
// Knowledge sync methods
// ============================================================================

/// Knowledge sync methods (WebSocket with progress feedback)
pub const MSG_KNOWLEDGE_SYNC: &str = "knowledge.sync";
pub const MSG_KNOWLEDGE_SYNC_PROGRESS: &str = "knowledge.sync.progress";
pub const MSG_KNOWLEDGE_SYNC_COMPLETED: &str = "knowledge.sync.completed";

// ============================================================================
// Event push types
// ============================================================================

/// Event push types
pub const EVT_RUN_STARTED: &str = "run.started";
pub const EVT_RUN_COMPLETED: &str = "run.completed";
pub const EVT_RUN_FAILED: &str = "run.failed";
pub const EVT_RUN_STOPPED: &str = "run.stopped";
pub const EVT_RUN_DELETED: &str = "run.deleted";
pub const EVT_STEP_STARTED: &str = "step.started";
pub const EVT_STEP_COMPLETED: &str = "step.completed";
pub const EVT_STEP_FAILED: &str = "step.failed";
pub const EVT_TRACE_EVENT: &str = "trace.event";
pub const EVT_RUN_EVENT: &str = "run.event";
pub const EVT_TASK_HISTORY_STATS_UPDATED: &str = "task.history_stats_updated";
pub const EVT_HISTORY_COMPACTED: &str = "history.compacted";