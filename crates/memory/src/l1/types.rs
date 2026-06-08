#![allow(dead_code)]

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone)]
pub(crate) struct L1PromotionPlan {
    pub source_type: String,
    pub mode: L1PromotionMode,
    pub from_seq: i64,
    pub to_seq: i64,
    pub pending_round_count: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum L1PromotionMode {
    Noop,
    Bootstrap,
    Incremental,
    Flush,
}

#[derive(Debug, Clone)]
pub(crate) struct L1ReadBatch {
    pub source_type: String,
    pub batch_from_seq: i64,
    pub batch_to_seq: i64,
    pub message_count: usize,
    pub round_count: usize,
    pub rounds: Vec<L0RoundForL1>,
    pub has_more: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct L0RoundForL1 {
    pub source_type: String,
    pub conversation_id: String,
    pub round_index: usize,
    pub l0_round_seq: i64,
    pub messages: Vec<L0MessageForL1>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct L0MessageForL1 {
    pub message_key: String,
    pub source_type: String,
    pub conversation_id: String,
    pub round_index: usize,
    pub message_id: String,
    pub role: String,
    pub content: String,
    pub timestamp_ms: i64,
    pub recorded_at: String,
    pub l0_round_seq: i64,
}

#[derive(Debug, Clone)]
pub(crate) struct L0ConversationGroupForL1 {
    pub source_type: String,
    pub conversation_id: String,
    pub rounds: Vec<L0RoundForL1>,
}

#[derive(Debug, Clone)]
pub(crate) struct QualifiedL0RoundForL1 {
    pub round: L0RoundForL1,
    pub qualified_messages: Vec<L0MessageForL1>,
}

#[derive(Debug, Clone)]
pub(crate) struct L1ExtractionWindow {
    pub source_type: String,
    pub conversation_id: String,
    pub previous_scene_name: Option<String>,
    pub background_messages: Vec<L0MessageForL1>,
    pub new_messages: Vec<L0MessageForL1>,
    pub target_start_l0_round_seq: i64,
    pub target_end_l0_round_seq: i64,
}

#[derive(Debug, Clone)]
pub(crate) struct L1ExtractionInput {
    pub source_type: String,
    pub conversation_id: String,
    pub previous_scene_name: Option<String>,
    pub background_messages: Vec<L0MessageForL1>,
    pub new_messages: Vec<L0MessageForL1>,
}

#[derive(Debug, Clone)]
pub(crate) struct L1ExtractionOutput {
    pub scenes: Vec<L1ExtractionScene>,
    pub raw_response: String,
    pub retry_count: usize,
    pub input_message_count: usize,
    pub candidate_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct L1ExtractionScene {
    pub scene_name: String,
    pub message_ids: Vec<String>,
    pub memories: Vec<L1MemoryCandidate>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct L1MemoryCandidate {
    pub content: String,
    pub memory_type: L1MemoryType,
    pub priority: u8,
    #[serde(default)]
    pub source_message_ids: Vec<String>,
    #[serde(default)]
    pub metadata: serde_json::Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum L1MemoryType {
    Persona,
    Episodic,
    Instruction,
}

impl L1MemoryType {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Persona => "persona",
            Self::Episodic => "episodic",
            Self::Instruction => "instruction",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct L1Evidence {
    pub conversation_id: String,
    pub round_index: usize,
    pub l0_round_seq: i64,
    pub message_ids: Vec<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct L1MemoryDraft {
    pub source_type: String,
    pub conversation_id: String,
    pub scene_name: String,
    pub content: String,
    pub memory_type: L1MemoryType,
    pub priority: u8,
    pub dedupe_key: String,
    pub memory_id: String,
    pub evidence: Vec<L1Evidence>,
    pub target_start_l0_round_seq: i64,
    pub target_end_l0_round_seq: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum L1DedupAction {
    Store,
    Merge,
    Update,
    Skip,
}

impl L1DedupAction {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Store => "store",
            Self::Merge => "merge",
            Self::Update => "update",
            Self::Skip => "skip",
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct L1DedupDecision {
    pub action: L1DedupAction,
    pub draft: L1MemoryDraft,
    pub existing_memory_id: Option<String>,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum L1MemoryStatus {
    Active,
    Disabled,
}

impl L1MemoryStatus {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Disabled => "disabled",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct L1MemoryRecord {
    pub memory_id: String,
    pub source_type: String,
    pub conversation_id: String,
    pub scene_name: String,
    pub memory_type: String,
    pub content: String,
    pub priority: u8,
    pub confidence: f32,
    pub status: L1MemoryStatus,
    pub dedupe_key: String,
    pub evidence: Vec<L1Evidence>,
    pub first_l0_round_seq: i64,
    pub last_l0_round_seq: i64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct L1MemoryEvent {
    pub l1_event_seq: Option<i64>,
    pub event_key: String,
    pub event_id: String,
    pub op: String,
    pub memory_id: String,
    pub source_type: String,
    pub conversation_id: String,
    pub scene_name: Option<String>,
    pub target_start_l0_round_seq: i64,
    pub target_end_l0_round_seq: i64,
    pub record: Option<L1MemoryRecord>,
    pub reason: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct L1PromotionBatchResult {
    pub source_type: String,
    pub batch_from_seq: i64,
    pub batch_to_seq: i64,
    pub processed_round_count: usize,
    pub store_event_count: usize,
    pub merge_event_count: usize,
    pub update_event_count: usize,
    pub skipped_count: usize,
    pub failed_count: usize,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct L1PromotionRunResult {
    pub source_type: String,
    pub triggered: bool,
    pub from_seq: i64,
    pub to_seq: i64,
    pub processed_round_count: usize,
    pub store_event_count: usize,
    pub merge_event_count: usize,
    pub update_event_count: usize,
    pub skipped_count: usize,
    pub failed_count: usize,
}
