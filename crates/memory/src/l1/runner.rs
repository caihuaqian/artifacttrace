use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use super::extractor::L1Extractor;
use super::store::{l1_dedupe_key, l1_memory_id, L1Store};
use super::types::{
    L0ConversationGroupForL1, L0MessageForL1, L0RoundForL1, L1DedupAction, L1DedupDecision,
    L1Evidence, L1ExtractionInput, L1ExtractionWindow, L1MemoryDraft, L1PromotionBatchResult,
    L1PromotionMode, L1PromotionPlan, L1PromotionRunResult, QualifiedL0RoundForL1,
};
use crate::engine::components::{CheckpointStore, L0Index};
use crate::engine::{MemoryEngineError, Result};

#[derive(Debug, Clone)]
pub(crate) struct L1RunnerConfig {
    pub l1_round_threshold: usize,
    pub max_l0_messages_per_batch: usize,
    pub new_messages_per_window: usize,
    pub background_messages_per_window: usize,
}

pub(crate) struct L1Runner {
    config: L1RunnerConfig,
    checkpoint_store: Arc<CheckpointStore>,
    l0_index: Arc<L0Index>,
    l1_store: Arc<L1Store>,
    extractor: Arc<dyn L1Extractor>,
}

impl L1Runner {
    pub(crate) fn new(
        config: L1RunnerConfig,
        checkpoint_store: Arc<CheckpointStore>,
        l0_index: Arc<L0Index>,
        l1_store: Arc<L1Store>,
        extractor: Arc<dyn L1Extractor>,
    ) -> Self {
        Self {
            config,
            checkpoint_store,
            l0_index,
            l1_store,
            extractor,
        }
    }

    pub(crate) async fn run_source(
        &self,
        source_type: &str,
        force: bool,
        target_l0_round_seq: Option<i64>,
    ) -> Result<L1PromotionRunResult> {
        let plan = self
            .build_plan(source_type, force, target_l0_round_seq)
            .await?;
        if plan.mode == L1PromotionMode::Noop {
            return Ok(L1PromotionRunResult {
                source_type: source_type.to_string(),
                triggered: false,
                from_seq: plan.from_seq,
                to_seq: plan.to_seq,
                ..Default::default()
            });
        }

        let mut cursor_seq = plan.from_seq;
        let mut run_result = L1PromotionRunResult {
            source_type: source_type.to_string(),
            triggered: true,
            from_seq: plan.from_seq,
            to_seq: plan.to_seq,
            ..Default::default()
        };

        while cursor_seq <= plan.to_seq {
            let batch = self.l0_index.read_l1_batch(
                source_type,
                cursor_seq,
                plan.to_seq,
                self.config.max_l0_messages_per_batch,
            )?;

            if batch.rounds.is_empty() {
                break;
            }

            let batch_result = self.process_batch(batch).await?;
            let pending_round_count = self
                .l0_index
                .pending_round_count_after(source_type, batch_result.batch_to_seq)?;

            self.checkpoint_store
                .advance_l1_batch(
                    source_type,
                    batch_result.batch_to_seq,
                    pending_round_count,
                    batch_result.store_event_count,
                    batch_result.merge_event_count,
                    batch_result.update_event_count,
                )
                .await?;

            run_result.processed_round_count += batch_result.processed_round_count;
            run_result.store_event_count += batch_result.store_event_count;
            run_result.merge_event_count += batch_result.merge_event_count;
            run_result.update_event_count += batch_result.update_event_count;
            run_result.skipped_count += batch_result.skipped_count;
            run_result.failed_count += batch_result.failed_count;

            cursor_seq = batch_result.batch_to_seq + 1;
        }

        Ok(run_result)
    }

    async fn build_plan(
        &self,
        source_type: &str,
        force: bool,
        target_l0_round_seq: Option<i64>,
    ) -> Result<L1PromotionPlan> {
        let progress = self.checkpoint_store.l1_progress(source_type).await?;
        let from_seq = progress.last_l1_l0_round_seq + 1;
        let Some(current_max_seq) = self.l0_index.current_max_l0_round_seq(source_type)? else {
            return Ok(L1PromotionPlan {
                source_type: source_type.to_string(),
                mode: L1PromotionMode::Noop,
                from_seq,
                to_seq: progress.last_l1_l0_round_seq,
                pending_round_count: 0,
            });
        };

        let to_seq = target_l0_round_seq
            .map(|target| target.min(current_max_seq))
            .unwrap_or(current_max_seq);

        let mode = if to_seq < from_seq {
            L1PromotionMode::Noop
        } else if progress.pending_round_count == 0 && !force {
            L1PromotionMode::Noop
        } else if !force && progress.pending_round_count < self.config.l1_round_threshold {
            L1PromotionMode::Noop
        } else if progress.last_l1_l0_round_seq == 0 {
            L1PromotionMode::Bootstrap
        } else if force {
            L1PromotionMode::Flush
        } else {
            L1PromotionMode::Incremental
        };

        Ok(L1PromotionPlan {
            source_type: source_type.to_string(),
            mode,
            from_seq,
            to_seq,
            pending_round_count: progress.pending_round_count,
        })
    }

    async fn process_batch(
        &self,
        batch: super::types::L1ReadBatch,
    ) -> Result<L1PromotionBatchResult> {
        let groups = group_by_conversation(&batch.rounds);
        let mut result = L1PromotionBatchResult {
            source_type: batch.source_type.clone(),
            batch_from_seq: batch.batch_from_seq,
            batch_to_seq: batch.batch_to_seq,
            processed_round_count: batch.round_count,
            ..Default::default()
        };
        let mut scene_cache: HashMap<(String, String), (String, i64)> = HashMap::new();

        for group in groups {
            let qualified_rounds = quality_gate_group(group);
            let windows = self.build_windows(&qualified_rounds)?;

            for mut window in windows {
                let scene_key = (window.source_type.clone(), window.conversation_id.clone());
                if let Some((scene, _)) = scene_cache.get(&scene_key) {
                    window.previous_scene_name = Some(scene.clone());
                } else {
                    window.previous_scene_name = self
                        .l1_store
                        .previous_scene_name(&window.source_type, &window.conversation_id)?;
                }

                let extraction = self
                    .extractor
                    .extract(L1ExtractionInput {
                        source_type: window.source_type.clone(),
                        conversation_id: window.conversation_id.clone(),
                        previous_scene_name: window.previous_scene_name.clone(),
                        background_messages: window.background_messages.clone(),
                        new_messages: window.new_messages.clone(),
                    })
                    .await?;

                let new_message_ids: HashSet<String> = window
                    .new_messages
                    .iter()
                    .map(|message| message.message_id.clone())
                    .collect();
                let new_message_by_id: HashMap<String, L0MessageForL1> = window
                    .new_messages
                    .iter()
                    .map(|message| (message.message_id.clone(), message.clone()))
                    .collect();

                let mut drafts = Vec::new();
                for scene in extraction.scenes {
                    if scene.scene_name.trim().is_empty() {
                        continue;
                    }

                    scene_cache.insert(
                        scene_key.clone(),
                        (scene.scene_name.clone(), window.target_end_l0_round_seq),
                    );

                    for candidate in scene.memories {
                        if candidate.content.trim().is_empty() {
                            continue;
                        }
                        if candidate.source_message_ids.is_empty()
                            || !candidate
                                .source_message_ids
                                .iter()
                                .all(|id| new_message_ids.contains(id))
                        {
                            result.skipped_count += 1;
                            continue;
                        }

                        let evidence = evidence_from_messages(
                            &candidate.source_message_ids,
                            &new_message_by_id,
                        );
                        if evidence.is_empty() {
                            result.skipped_count += 1;
                            continue;
                        }

                        let dedupe_key = l1_dedupe_key(
                            &window.source_type,
                            candidate.memory_type.as_str(),
                            &candidate.content,
                        );
                        let memory_id = l1_memory_id(&dedupe_key);
                        drafts.push(L1MemoryDraft {
                            source_type: window.source_type.clone(),
                            conversation_id: window.conversation_id.clone(),
                            scene_name: scene.scene_name.clone(),
                            content: candidate.content.trim().to_string(),
                            memory_type: candidate.memory_type,
                            priority: candidate.priority,
                            dedupe_key,
                            memory_id,
                            evidence,
                            target_start_l0_round_seq: window.target_start_l0_round_seq,
                            target_end_l0_round_seq: window.target_end_l0_round_seq,
                        });
                    }
                }

                let drafts = merge_window_drafts(drafts);
                let mut decisions = Vec::new();
                for draft in drafts {
                    if draft.content.trim().len() < 3 || draft.evidence.is_empty() {
                        decisions.push(L1DedupDecision {
                            action: L1DedupAction::Skip,
                            draft,
                            existing_memory_id: None,
                            reason: Some("low_quality_or_no_evidence".to_string()),
                        });
                        continue;
                    }

                    let existing = self.l1_store.find_memory_by_dedupe_key(&draft.dedupe_key)?;
                    let (action, existing_memory_id) = if let Some(existing) = existing {
                        (L1DedupAction::Merge, Some(existing.memory_id))
                    } else {
                        (L1DedupAction::Store, None)
                    };
                    decisions.push(L1DedupDecision {
                        action,
                        draft,
                        existing_memory_id,
                        reason: None,
                    });
                }

                let write_outcome = self.l1_store.write_decisions(&decisions)?;
                result.store_event_count += write_outcome.store_event_count;
                result.merge_event_count += write_outcome.merge_event_count;
                result.update_event_count += write_outcome.update_event_count;
                result.skipped_count += write_outcome.skipped_count;
            }
        }

        for ((source_type, conversation_id), (scene_name, last_seq)) in scene_cache {
            self.l1_store.commit_scene_state(
                &source_type,
                &conversation_id,
                &scene_name,
                last_seq,
            )?;
        }

        Ok(result)
    }

    fn build_windows(&self, rounds: &[QualifiedL0RoundForL1]) -> Result<Vec<L1ExtractionWindow>> {
        let messages: Vec<L0MessageForL1> = rounds
            .iter()
            .flat_map(|round| round.qualified_messages.clone())
            .collect();

        if messages.is_empty() {
            return Ok(Vec::new());
        }

        let source_type = messages
            .first()
            .map(|message| message.source_type.clone())
            .ok_or_else(|| MemoryEngineError::EngineFailed("empty L1 message list".to_string()))?;
        let conversation_id = messages
            .first()
            .map(|message| message.conversation_id.clone())
            .ok_or_else(|| MemoryEngineError::EngineFailed("empty L1 message list".to_string()))?;
        let mut windows = Vec::new();
        let mut start = 0;

        while start < messages.len() {
            let end = (start + self.config.new_messages_per_window).min(messages.len());
            let new_messages = messages[start..end].to_vec();
            let first_new = new_messages.first().ok_or_else(|| {
                MemoryEngineError::EngineFailed("empty L1 extraction window".to_string())
            })?;
            let target_start_l0_round_seq = first_new.l0_round_seq;
            let target_end_l0_round_seq = new_messages
                .iter()
                .map(|message| message.l0_round_seq)
                .max()
                .unwrap_or(target_start_l0_round_seq);

            let mut background_messages = if start == 0 {
                self.l0_index.fetch_background_messages(
                    &source_type,
                    &conversation_id,
                    target_start_l0_round_seq,
                    self.config.background_messages_per_window,
                )?
            } else {
                let bg_start = start.saturating_sub(self.config.background_messages_per_window);
                messages[bg_start..start].to_vec()
            };
            if background_messages.len() > self.config.background_messages_per_window {
                let keep_from =
                    background_messages.len() - self.config.background_messages_per_window;
                background_messages = background_messages.split_off(keep_from);
            }

            windows.push(L1ExtractionWindow {
                source_type: source_type.clone(),
                conversation_id: conversation_id.clone(),
                previous_scene_name: None,
                background_messages,
                new_messages,
                target_start_l0_round_seq,
                target_end_l0_round_seq,
            });
            start = end;
        }

        Ok(windows)
    }
}

fn group_by_conversation(rounds: &[L0RoundForL1]) -> Vec<L0ConversationGroupForL1> {
    let mut grouped: BTreeMap<(String, String), Vec<L0RoundForL1>> = BTreeMap::new();
    for round in rounds {
        grouped
            .entry((round.source_type.clone(), round.conversation_id.clone()))
            .or_default()
            .push(round.clone());
    }

    grouped
        .into_iter()
        .map(
            |((source_type, conversation_id), rounds)| L0ConversationGroupForL1 {
                source_type,
                conversation_id,
                rounds,
            },
        )
        .collect()
}

fn quality_gate_group(group: L0ConversationGroupForL1) -> Vec<QualifiedL0RoundForL1> {
    let _group_identity = (&group.source_type, &group.conversation_id);
    group
        .rounds
        .into_iter()
        .filter_map(|round| {
            let qualified_messages: Vec<L0MessageForL1> = round
                .messages
                .iter()
                .filter(|message| should_extract_l1(&message.content))
                .cloned()
                .collect();
            if qualified_messages.is_empty() {
                None
            } else {
                Some(QualifiedL0RoundForL1 {
                    round,
                    qualified_messages,
                })
            }
        })
        .collect()
}

fn should_extract_l1(content: &str) -> bool {
    let content = content.trim();
    if content.is_empty() || content.len() < 2 {
        return false;
    }
    let semantic_chars = content
        .chars()
        .filter(|ch| ch.is_alphanumeric() || ('\u{4e00}'..='\u{9fff}').contains(ch))
        .count();
    semantic_chars >= 2
}

fn evidence_from_messages(
    message_ids: &[String],
    new_message_by_id: &HashMap<String, L0MessageForL1>,
) -> Vec<L1Evidence> {
    let mut evidence_by_round: BTreeMap<(String, usize, i64), L1Evidence> = BTreeMap::new();
    for message_id in message_ids {
        let Some(message) = new_message_by_id.get(message_id) else {
            continue;
        };
        let key = (
            message.conversation_id.clone(),
            message.round_index,
            message.l0_round_seq,
        );
        evidence_by_round
            .entry(key)
            .and_modify(|evidence| {
                if !evidence.message_ids.contains(&message.message_id) {
                    evidence.message_ids.push(message.message_id.clone());
                }
            })
            .or_insert_with(|| L1Evidence {
                conversation_id: message.conversation_id.clone(),
                round_index: message.round_index,
                l0_round_seq: message.l0_round_seq,
                message_ids: vec![message.message_id.clone()],
            });
    }
    evidence_by_round.into_values().collect()
}

fn merge_window_drafts(drafts: Vec<L1MemoryDraft>) -> Vec<L1MemoryDraft> {
    let mut merged: BTreeMap<(String, String), L1MemoryDraft> = BTreeMap::new();

    for draft in drafts {
        let key = (draft.memory_id.clone(), "store_or_merge".to_string());
        merged
            .entry(key)
            .and_modify(|existing| {
                existing.priority = existing.priority.max(draft.priority);
                existing.evidence =
                    merge_evidence(existing.evidence.clone(), draft.evidence.clone());
                existing.target_start_l0_round_seq = existing
                    .target_start_l0_round_seq
                    .min(draft.target_start_l0_round_seq);
                existing.target_end_l0_round_seq = existing
                    .target_end_l0_round_seq
                    .max(draft.target_end_l0_round_seq);
            })
            .or_insert(draft);
    }

    merged.into_values().collect()
}

fn merge_evidence(existing: Vec<L1Evidence>, incoming: Vec<L1Evidence>) -> Vec<L1Evidence> {
    let mut by_round: BTreeMap<(String, usize, i64), L1Evidence> = BTreeMap::new();
    for evidence in existing.into_iter().chain(incoming) {
        let key = (
            evidence.conversation_id.clone(),
            evidence.round_index,
            evidence.l0_round_seq,
        );
        by_round
            .entry(key)
            .and_modify(|current| {
                for message_id in &evidence.message_ids {
                    if !current.message_ids.contains(message_id) {
                        current.message_ids.push(message_id.clone());
                    }
                }
            })
            .or_insert(evidence);
    }
    by_round.into_values().collect()
}
