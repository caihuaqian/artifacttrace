//! MemoryEngine ingest methods.

use chrono::SecondsFormat;

use super::engine::MemoryEngine;
use super::error::{MemoryEngineError, MemoryIngestError, Result};
use super::types::{
    EngineState, FlushSourceOutput, IngestConversationResult, IngestConversationsInput,
    IngestConversationsOutput, IngestFailedItem, IngestStatus, L0ConversationWriteResult,
    L0MessageRecord, MemoryImportStopReason, PipelineStatus,
};
use crate::import::{ExternalConversation, ExternalMessageRole};

impl MemoryEngine {
    /// Ingest one batch of external conversations.
    ///
    /// This is the public write entrypoint. The current pass wires the outer
    /// gate and validation only; L0 write/index/pipeline internals are added
    /// in later passes.
    pub async fn ingest_conversations(
        &self,
        input: IngestConversationsInput,
    ) -> std::result::Result<super::types::IngestConversationsOutput, MemoryIngestError> {
        self.ensure_ready_for_ingest().await?;
        validate_ingest_input(&input)?;

        let _ingest_guard = self.ingest_lock.lock().await;

        Ok(self.perform_l0_ingest_batch(input).await)
    }

    /// Flush pending work for one source.
    pub async fn flush_source(&self, source_type: impl Into<String>) -> Result<FlushSourceOutput> {
        self.ensure_ready_for_engine_call().await?;
        let source_type = source_type.into();
        self.pipeline_manager.flush_source(&source_type).await
    }

    async fn ensure_ready_for_ingest(&self) -> std::result::Result<(), MemoryIngestError> {
        match self.state().await {
            EngineState::Ready | EngineState::Degraded => Ok(()),
            state => Err(MemoryIngestError::EngineNotReady { state }),
        }
    }

    async fn ensure_ready_for_engine_call(&self) -> Result<()> {
        match self.state().await {
            EngineState::Ready | EngineState::Degraded => Ok(()),
            EngineState::ShuttingDown => Err(MemoryEngineError::ShuttingDown),
            state => Err(MemoryEngineError::NotReady { state }),
        }
    }
}

impl MemoryEngine {
    async fn perform_l0_ingest_batch(
        &self,
        input: IngestConversationsInput,
    ) -> IngestConversationsOutput {
        let conversation_count = input.conversations.len();
        let round_count = count_rounds(&input.conversations);
        let message_count = count_messages(&input.conversations);

        let mut conversation_results = Vec::new();
        let mut failed_items = Vec::new();
        let mut written_message_count = 0;
        let mut written_round_count = 0;
        let mut duplicate_count = 0;
        let mut fatal_failure_count = 0;
        let mut every_conversation_has_new_l0 = true;
        let mut pipeline_notified_count = 0;
        let mut pipeline_status = PipelineStatus::Disabled;
        let mut pipeline_failed = false;

        for conversation in &input.conversations {
            let result = self
                .checkpoint_store
                .capture_conversation_atomically(
                    &input.import_run_id,
                    &input.source_type,
                    &conversation.conversation_id,
                    |last_recorded_round_index, next_l0_round_seq| {
                        record_l0_conversation(
                            &self.l0_store,
                            &self.l0_index,
                            &input.source_type,
                            conversation,
                            last_recorded_round_index,
                            next_l0_round_seq,
                        )
                    },
                )
                .await;

            match result {
                Ok(result) => {
                    debug_assert_eq!(result.written_records.len(), result.written_message_count);

                    if result.written_message_count == 0 {
                        every_conversation_has_new_l0 = false;
                    }
                    if !result.failed_items.is_empty() {
                        every_conversation_has_new_l0 = false;
                    }

                    written_message_count += result.written_message_count;
                    written_round_count += result.written_round_count;
                    duplicate_count += result.duplicate_message_count;
                    failed_items.extend(result.failed_items.clone());

                    conversation_results.push(IngestConversationResult {
                        conversation_id: result.conversation_id,
                        round_count: conversation.rounds.len(),
                        message_count: count_conversation_messages(conversation),
                        l0_recorded_count: result.written_message_count,
                        duplicate_count: result.duplicate_message_count,
                        failed_count: result.failed_items.len(),
                        pipeline_notified_count: 0,
                    });
                }
                Err(err) => {
                    fatal_failure_count += 1;
                    every_conversation_has_new_l0 = false;
                    failed_items.push(IngestFailedItem {
                        conversation_id: conversation.conversation_id.clone(),
                        round_index: None,
                        message_id: None,
                        reason: format!("l0_write_failed: {}", err),
                    });
                    conversation_results.push(IngestConversationResult {
                        conversation_id: conversation.conversation_id.clone(),
                        round_count: conversation.rounds.len(),
                        message_count: count_conversation_messages(conversation),
                        l0_recorded_count: 0,
                        duplicate_count: 0,
                        failed_count: 1,
                        pipeline_notified_count: 0,
                    });
                }
            }
        }

        if written_round_count > 0 && fatal_failure_count == 0 {
            match self
                .pipeline_manager
                .notify_l0_rounds_written(&input.source_type, written_round_count)
                .await
            {
                Ok(result) => {
                    pipeline_notified_count = result.notified_round_count;
                    pipeline_status = PipelineStatus::Notified;
                    tracing::info!(
                        "MemoryEngine L1 notify: import_run_id={}, source_type={}, batch_index={}, notified_rounds={}, l1_triggered={}, reason={:?}",
                        input.import_run_id,
                        input.source_type,
                        input.batch_index,
                        result.notified_round_count,
                        result.l1_triggered,
                        result.reason,
                    );
                }
                Err(err) => {
                    pipeline_failed = true;
                    every_conversation_has_new_l0 = false;
                    pipeline_status = PipelineStatus::NotifyFailed;
                    failed_items.push(IngestFailedItem {
                        conversation_id: String::new(),
                        round_index: None,
                        message_id: None,
                        reason: format!("pipeline_notify_failed: {}", err),
                    });
                }
            }
        }

        let failed_count = failed_items.len();
        let status = if fatal_failure_count > 0 && written_message_count == 0 {
            IngestStatus::Failed
        } else if failed_count > 0 || pipeline_failed {
            IngestStatus::PartialFailed
        } else {
            IngestStatus::Completed
        };

        let should_continue_import = fatal_failure_count == 0
            && failed_count == 0
            && !pipeline_failed
            && every_conversation_has_new_l0
            && conversation_count > 0;
        let stop_reason = if should_continue_import {
            None
        } else if pipeline_failed {
            Some(MemoryImportStopReason::PipelineNotifyFailed)
        } else if fatal_failure_count > 0 || failed_count > 0 {
            Some(MemoryImportStopReason::MemoryWriteFailed)
        } else {
            Some(MemoryImportStopReason::ReachedExistingRecords)
        };

        tracing::info!(
            "MemoryEngine L0 ingest: import_run_id={}, source_type={}, batch_index={}, written_messages={}, written_rounds={}, duplicates={}, failed={}",
            input.import_run_id,
            input.source_type,
            input.batch_index,
            written_message_count,
            written_round_count,
            duplicate_count,
            failed_count,
        );

        IngestConversationsOutput {
            import_run_id: input.import_run_id,
            source_type: input.source_type,
            batch_index: input.batch_index,
            status,
            conversation_count,
            round_count,
            message_count,
            l0_recorded_count: written_message_count,
            l0_vector_written_count: 0,
            duplicate_count,
            failed_count,
            pipeline_notified_count,
            pipeline_status,
            should_continue_import,
            stop_reason,
            conversation_results,
            failed_items,
        }
    }
}

fn validate_ingest_input(
    input: &IngestConversationsInput,
) -> std::result::Result<(), MemoryIngestError> {
    if input.import_run_id.trim().is_empty() {
        return Err(MemoryIngestError::InvalidInput(
            "import_run_id is required".to_string(),
        ));
    }

    if input.source_type.trim().is_empty() {
        return Err(MemoryIngestError::InvalidInput(
            "source_type is required".to_string(),
        ));
    }

    if input.batch_index == 0 {
        return Err(MemoryIngestError::InvalidInput(
            "batch_index must start from 1".to_string(),
        ));
    }

    if input.conversations.is_empty() {
        return Err(MemoryIngestError::InvalidInput(
            "conversations must not be empty".to_string(),
        ));
    }

    for conversation in &input.conversations {
        if conversation.conversation_id.trim().is_empty() {
            return Err(MemoryIngestError::InvalidInput(
                "conversation_id is required".to_string(),
            ));
        }

        let mut previous_round_index = 0;
        for round in &conversation.rounds {
            if round.round_index == 0 {
                return Err(MemoryIngestError::InvalidInput(
                    "round_index must start from 1".to_string(),
                ));
            }

            if round.round_index <= previous_round_index {
                return Err(MemoryIngestError::InvalidInput(
                    "round_index must be strictly increasing within one conversation".to_string(),
                ));
            }

            previous_round_index = round.round_index;
        }
    }

    Ok(())
}

fn record_l0_conversation(
    l0_store: &super::components::L0Store,
    l0_index: &super::components::L0Index,
    source_type: &str,
    conversation: &ExternalConversation,
    last_recorded_round_index: usize,
    next_l0_round_seq: i64,
) -> Result<L0ConversationWriteResult> {
    let recorded_at = chrono::Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true);
    let mut records = Vec::new();
    let mut failed_items = Vec::new();
    let mut duplicate_message_count = 0;
    let mut written_round_count = 0;
    let mut new_last_recorded_round_index = last_recorded_round_index;
    let mut current_l0_round_seq = next_l0_round_seq;
    let mut last_l0_round_seq = next_l0_round_seq - 1;

    for round in &conversation.rounds {
        let round_index = round.round_index;

        if round_index <= last_recorded_round_index {
            duplicate_message_count += round.messages.len();
            continue;
        }

        if round_index != new_last_recorded_round_index + 1 {
            failed_items.push(IngestFailedItem {
                conversation_id: conversation.conversation_id.clone(),
                round_index: Some(round_index),
                message_id: None,
                reason: format!(
                    "non_contiguous_round_index: expected {}, got {}",
                    new_last_recorded_round_index + 1,
                    round_index
                ),
            });
            break;
        }

        if round.messages.is_empty() {
            failed_items.push(IngestFailedItem {
                conversation_id: conversation.conversation_id.clone(),
                round_index: Some(round_index),
                message_id: None,
                reason: "empty_round".to_string(),
            });
            break;
        }

        let mut round_records = Vec::new();
        for (message_index, message) in round.messages.iter().enumerate() {
            let content = sanitize_text(&message.content);
            if !should_capture_l0(&content) {
                continue;
            }

            let message_id = message.message_id.clone().unwrap_or_else(|| {
                stable_message_id(
                    &conversation.conversation_id,
                    round_index,
                    message_index + 1,
                    &message.role,
                )
            });

            round_records.push(L0MessageRecord {
                source_type: source_type.to_string(),
                conversation_id: conversation.conversation_id.clone(),
                round_index,
                message_id,
                role: message.role.clone(),
                content,
                timestamp_ms: message.timestamp_ms,
                recorded_at: recorded_at.clone(),
                l0_round_seq: current_l0_round_seq,
            });
        }

        if round_records.is_empty() {
            failed_items.push(IngestFailedItem {
                conversation_id: conversation.conversation_id.clone(),
                round_index: Some(round_index),
                message_id: None,
                reason: "no_capturable_message".to_string(),
            });
            break;
        }

        records.extend(round_records);
        written_round_count += 1;
        new_last_recorded_round_index = round_index;
        last_l0_round_seq = current_l0_round_seq;
        current_l0_round_seq += 1;
    }

    l0_store.append_records(&records)?;
    l0_index.upsert_batch(&records)?;

    Ok(L0ConversationWriteResult {
        conversation_id: conversation.conversation_id.clone(),
        written_message_count: records.len(),
        written_records: records,
        written_round_count,
        duplicate_message_count,
        failed_items,
        new_last_recorded_round_index,
        last_l0_round_seq,
    })
}

fn sanitize_text(content: &str) -> String {
    content.replace('\0', "").trim().to_string()
}

fn should_capture_l0(content: &str) -> bool {
    !content.trim().is_empty()
}

fn stable_message_id(
    conversation_id: &str,
    round_index: usize,
    message_index: usize,
    role: &ExternalMessageRole,
) -> String {
    let role = match role {
        ExternalMessageRole::User => "user",
        ExternalMessageRole::Assistant => "assistant",
    };
    format!(
        "{}_round_{}_{}_{}",
        conversation_id, round_index, role, message_index
    )
}

fn count_rounds(conversations: &[ExternalConversation]) -> usize {
    conversations
        .iter()
        .map(|conversation| conversation.rounds.len())
        .sum()
}

fn count_messages(conversations: &[ExternalConversation]) -> usize {
    conversations.iter().map(count_conversation_messages).sum()
}

fn count_conversation_messages(conversation: &ExternalConversation) -> usize {
    conversation
        .rounds
        .iter()
        .map(|round| round.messages.len())
        .sum()
}

#[cfg(test)]
mod tests {
    use std::fs;

    use uuid::Uuid;

    use super::*;
    use crate::engine::{MemoryEngine, MemoryEngineConfig};
    use crate::import::{ExternalConversationRound, ExternalMessage};

    #[tokio::test]
    async fn ingest_writes_l0_jsonl_and_uses_checkpoint_for_duplicates() {
        let workspace_root = std::env::temp_dir().join(format!(
            "artifacttrace_memory_engine_test_{}",
            Uuid::new_v4().simple()
        ));
        let config = MemoryEngineConfig::new(&workspace_root);
        let engine = MemoryEngine::new(config.clone());
        engine.start().await.expect("engine should start");

        let input = sample_ingest_input();
        let first = engine
            .ingest_conversations(input.clone())
            .await
            .expect("first ingest should return output");

        assert_eq!(first.l0_recorded_count, 2);
        assert_eq!(first.duplicate_count, 0);
        assert!(first.should_continue_import);
        assert!(config.sqlite_path.exists());

        let conn = rusqlite::Connection::open(&config.sqlite_path).expect("sqlite should open");
        let sqlite_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM l0_messages", [], |row| row.get(0))
            .expect("l0_messages count should be readable");
        let max_round_seq: i64 = conn
            .query_row("SELECT MAX(l0_round_seq) FROM l0_messages", [], |row| {
                row.get(0)
            })
            .expect("l0_messages max round seq should be readable");
        assert_eq!(sqlite_count, 2);
        assert_eq!(max_round_seq, 1);

        let flush = engine
            .flush_source("qwen")
            .await
            .expect("flush should promote L0 to L1");
        assert!(flush.flushed);
        assert!(flush.l1_triggered);

        let l1_memory_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM l1_memories", [], |row| row.get(0))
            .expect("l1_memories count should be readable");
        let l1_event_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM l1_events", [], |row| row.get(0))
            .expect("l1_events count should be readable");
        let scene_state_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM l1_conversation_state", [], |row| {
                row.get(0)
            })
            .expect("l1_conversation_state count should be readable");
        assert_eq!(l1_memory_count, 0);
        assert_eq!(l1_event_count, 0);
        assert_eq!(scene_state_count, 0);

        let jsonl_count = fs::read_dir(&config.l0_jsonl_dir)
            .expect("l0 jsonl dir should exist")
            .flatten()
            .filter(|entry| {
                entry
                    .path()
                    .extension()
                    .map(|ext| ext == "jsonl")
                    .unwrap_or(false)
            })
            .count();
        assert_eq!(jsonl_count, 1);
        assert!(config.memory_root.join("checkpoint.json").exists());

        let second = engine
            .ingest_conversations(input)
            .await
            .expect("duplicate ingest should return output");

        assert_eq!(second.l0_recorded_count, 0);
        assert_eq!(second.duplicate_count, 2);
        assert!(!second.should_continue_import);
        let sqlite_count_after_duplicate: i64 = conn
            .query_row("SELECT COUNT(*) FROM l0_messages", [], |row| row.get(0))
            .expect("l0_messages count should still be readable");
        assert_eq!(sqlite_count_after_duplicate, 2);

        engine.shutdown().await.expect("engine should stop");
        drop(conn);
        let _ = fs::remove_dir_all(workspace_root);
    }

    fn sample_ingest_input() -> IngestConversationsInput {
        IngestConversationsInput {
            import_run_id: "import_test".to_string(),
            source_type: "qwen".to_string(),
            batch_index: 1,
            conversations: vec![ExternalConversation {
                conversation_id: "conversation_1".to_string(),
                title: Some("Test Conversation".to_string()),
                rounds: vec![ExternalConversationRound {
                    round_index: 1,
                    messages: vec![
                        ExternalMessage {
                            message_id: Some("message_user_1".to_string()),
                            role: ExternalMessageRole::User,
                            content: "hello".to_string(),
                            timestamp_ms: 1,
                        },
                        ExternalMessage {
                            message_id: Some("message_assistant_1".to_string()),
                            role: ExternalMessageRole::Assistant,
                            content: "world".to_string(),
                            timestamp_ms: 2,
                        },
                    ],
                }],
            }],
        }
    }
}
