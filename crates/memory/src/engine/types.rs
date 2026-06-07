//! Memory engine shared types.

use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::import::{ExternalConversation, ExternalMessageRole};

pub const DEFAULT_L1_ROUND_THRESHOLD: usize = 10;
pub const DEFAULT_L2_EVENT_THRESHOLD: usize = 20;
pub const DEFAULT_MAX_L0_MESSAGES_PER_BATCH: usize = 50;
pub const DEFAULT_L1_NEW_MESSAGES_PER_WINDOW: usize = 10;
pub const DEFAULT_L1_BACKGROUND_MESSAGES: usize = 5;

/// Memory engine configuration.
#[derive(Debug, Clone)]
pub struct MemoryEngineConfig {
    /// ArtifactTrace workspace root.
    pub workspace_root: PathBuf,
    /// Memory data root. Defaults to `{workspace_root}/memory`.
    pub memory_root: PathBuf,
    /// L0 JSONL fact directory. Defaults to `{memory_root}/l0/messages`.
    pub l0_jsonl_dir: PathBuf,
    /// L1 JSONL event directory. Defaults to `{memory_root}/l1/events`.
    pub l1_jsonl_dir: PathBuf,
    /// SQLite database path for metadata/FTS/vector indexes.
    pub sqlite_path: PathBuf,
    /// L0 -> L1 trigger threshold.
    pub l1_round_threshold: usize,
    /// L1 -> L2 trigger threshold.
    pub l2_event_threshold: usize,
    /// Soft limit for L0 messages read by one L1 batch.
    pub max_l0_messages_per_batch: usize,
    /// New messages per L1 extraction window.
    pub l1_new_messages_per_window: usize,
    /// Background messages per L1 extraction window.
    pub l1_background_messages: usize,
    /// Whether embedding/vector work is enabled.
    pub embedding_enabled: bool,
    /// Maximum time to wait for background tasks during shutdown.
    pub shutdown_timeout: Duration,
}

impl MemoryEngineConfig {
    /// Create a config from the workspace root.
    pub fn new(workspace_root: impl Into<PathBuf>) -> Self {
        let workspace_root = workspace_root.into();
        let memory_root = workspace_root.join("memory");
        let l0_jsonl_dir = memory_root.join("l0").join("messages");
        let l1_jsonl_dir = memory_root.join("l1").join("events");
        let sqlite_path = memory_root.join("memory.sqlite");

        Self {
            workspace_root,
            memory_root,
            l0_jsonl_dir,
            l1_jsonl_dir,
            sqlite_path,
            l1_round_threshold: DEFAULT_L1_ROUND_THRESHOLD,
            l2_event_threshold: DEFAULT_L2_EVENT_THRESHOLD,
            max_l0_messages_per_batch: DEFAULT_MAX_L0_MESSAGES_PER_BATCH,
            l1_new_messages_per_window: DEFAULT_L1_NEW_MESSAGES_PER_WINDOW,
            l1_background_messages: DEFAULT_L1_BACKGROUND_MESSAGES,
            embedding_enabled: false,
            shutdown_timeout: Duration::from_secs(2),
        }
    }
}

/// Memory engine lifecycle state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineState {
    NotStarted,
    Starting,
    Ready,
    Degraded,
    ShuttingDown,
    Stopped,
    Failed,
}

/// Health snapshot for callers that need to inspect engine readiness.
#[derive(Debug, Clone, Serialize)]
pub struct MemoryHealth {
    pub state: EngineState,
    pub memory_root: String,
    pub l0_jsonl_dir: String,
    pub sqlite_path: String,
    pub degraded_reason: Option<String>,
    pub background_task_count: usize,
}

/// Batch-level write input accepted by MemoryEngine.
#[derive(Debug, Clone)]
pub struct IngestConversationsInput {
    pub import_run_id: String,
    pub source_type: String,
    pub batch_index: usize,
    pub conversations: Vec<ExternalConversation>,
}

/// Batch-level write output returned by MemoryEngine.
#[derive(Debug, Clone, Serialize)]
pub struct IngestConversationsOutput {
    pub import_run_id: String,
    pub source_type: String,
    pub batch_index: usize,
    pub status: IngestStatus,
    pub conversation_count: usize,
    pub round_count: usize,
    pub message_count: usize,
    pub l0_recorded_count: usize,
    pub l0_vector_written_count: usize,
    pub duplicate_count: usize,
    pub failed_count: usize,
    pub pipeline_notified_count: usize,
    pub pipeline_status: PipelineStatus,
    pub should_continue_import: bool,
    pub stop_reason: Option<MemoryImportStopReason>,
    pub conversation_results: Vec<IngestConversationResult>,
    pub failed_items: Vec<IngestFailedItem>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IngestStatus {
    Completed,
    PartialFailed,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PipelineStatus {
    Notified,
    NotifyFailed,
    Disabled,
    NotImplemented,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryImportStopReason {
    ReachedExistingRecords,
    MemoryWriteFailed,
    PipelineNotifyFailed,
    EngineNotReady,
    NotImplemented,
}

#[derive(Debug, Clone, Serialize)]
pub struct IngestConversationResult {
    pub conversation_id: String,
    pub round_count: usize,
    pub message_count: usize,
    pub l0_recorded_count: usize,
    pub duplicate_count: usize,
    pub failed_count: usize,
    pub pipeline_notified_count: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct IngestFailedItem {
    pub conversation_id: String,
    pub round_index: Option<usize>,
    pub message_id: Option<String>,
    pub reason: String,
}

/// Message-level L0 fact record.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct L0MessageRecord {
    pub source_type: String,
    pub conversation_id: String,
    pub round_index: usize,
    pub message_id: String,
    pub role: ExternalMessageRole,
    pub content: String,
    pub timestamp_ms: i64,
    pub recorded_at: String,
    pub l0_round_seq: i64,
}

#[derive(Debug, Clone)]
pub(crate) struct L0ConversationWriteResult {
    pub conversation_id: String,
    pub written_records: Vec<L0MessageRecord>,
    pub written_round_count: usize,
    pub written_message_count: usize,
    pub duplicate_message_count: usize,
    pub failed_items: Vec<IngestFailedItem>,
    pub new_last_recorded_round_index: usize,
    pub last_l0_round_seq: i64,
}

/// Result of notifying the promotion pipeline after L0 writes.
#[derive(Debug, Clone, Serialize)]
pub struct PipelineNotifyResult {
    pub notified: bool,
    pub notified_round_count: usize,
    pub l1_triggered: bool,
    pub reason: Option<String>,
}

/// Result of source-level flush.
#[derive(Debug, Clone, Serialize)]
pub struct FlushSourceOutput {
    pub source_type: String,
    pub flushed: bool,
    pub l1_triggered: bool,
    pub reason: Option<String>,
}
