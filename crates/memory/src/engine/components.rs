//! Memory engine components.
//!
//! These types reserve the same component boundaries as TencentDB-Agent-Memory:
//! checkpoint, L0 fact storage, L0 index, pipeline, and background tasks.

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use chrono::SecondsFormat;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;

use super::error::Result;
use super::types::{
    FlushSourceOutput, L0ConversationWriteResult, L0MessageRecord, PipelineNotifyResult,
};
use crate::l1::{L0MessageForL1, L0RoundForL1, L1ReadBatch, L1Runner};

#[derive(Debug)]
pub(crate) struct CheckpointStore {
    path: PathBuf,
    lock: Mutex<()>,
}

impl CheckpointStore {
    pub(crate) fn new(memory_root: PathBuf) -> Self {
        Self {
            path: memory_root.join("checkpoint.json"),
            lock: Mutex::new(()),
        }
    }

    pub(crate) async fn start(&self) -> Result<()> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        if !self.path.exists() {
            self.write_checkpoint(&MemoryCheckpoint::default())?;
        }
        Ok(())
    }

    pub(crate) async fn shutdown(&self) -> Result<()> {
        Ok(())
    }

    pub(crate) async fn capture_conversation_atomically<F>(
        &self,
        import_run_id: &str,
        source_type: &str,
        conversation_id: &str,
        capture: F,
    ) -> Result<L0ConversationWriteResult>
    where
        F: FnOnce(usize, i64) -> Result<L0ConversationWriteResult>,
    {
        let _guard = self.lock.lock().await;
        let mut checkpoint = self.read_checkpoint()?;

        let last_recorded_round_index = checkpoint
            .import_progress
            .get(source_type)
            .and_then(|source| source.conversations.get(conversation_id))
            .map(|conversation| conversation.last_recorded_round_index)
            .unwrap_or(0);

        let next_l0_round_seq = checkpoint
            .promotion_progress
            .get(source_type)
            .map(|progress| progress.next_l0_round_seq.max(1))
            .unwrap_or(1);

        let result = capture(last_recorded_round_index, next_l0_round_seq)?;

        if result.written_round_count > 0 {
            let now = now_rfc3339();

            let source_progress = checkpoint
                .import_progress
                .entry(source_type.to_string())
                .or_default();
            source_progress.last_import_run_id = Some(import_run_id.to_string());
            source_progress.last_imported_at = Some(now.clone());
            source_progress.conversations.insert(
                conversation_id.to_string(),
                ConversationImportProgress {
                    last_recorded_round_index: result.new_last_recorded_round_index,
                    updated_at: now,
                },
            );

            let promotion_progress = checkpoint
                .promotion_progress
                .entry(source_type.to_string())
                .or_default();
            promotion_progress.pending_round_count += result.written_round_count;
            promotion_progress.next_l0_round_seq = (result.last_l0_round_seq + 1)
                .max(promotion_progress.next_l0_round_seq)
                .max(1);

            self.write_checkpoint(&checkpoint)?;
        }

        Ok(result)
    }

    pub(crate) async fn l1_progress(&self, source_type: &str) -> Result<L1CheckpointProgress> {
        let _guard = self.lock.lock().await;
        let checkpoint = self.read_checkpoint()?;
        let progress = checkpoint
            .promotion_progress
            .get(source_type)
            .cloned()
            .unwrap_or_default();

        Ok(L1CheckpointProgress {
            last_l1_l0_round_seq: progress.last_l1_l0_round_seq,
            pending_round_count: progress.pending_round_count,
        })
    }

    pub(crate) async fn advance_l1_batch(
        &self,
        source_type: &str,
        batch_to_seq: i64,
        pending_round_count: usize,
        store_event_count: usize,
        merge_event_count: usize,
        update_event_count: usize,
    ) -> Result<()> {
        let _guard = self.lock.lock().await;
        let mut checkpoint = self.read_checkpoint()?;
        let progress = checkpoint
            .promotion_progress
            .entry(source_type.to_string())
            .or_default();

        progress.last_l1_l0_round_seq = progress.last_l1_l0_round_seq.max(batch_to_seq);
        progress.pending_round_count = pending_round_count;
        progress.pending_l1_event_count +=
            store_event_count + merge_event_count + update_event_count;
        progress.last_l1_run_at = Some(now_rfc3339());
        progress.l1_run_count += 1;

        self.write_checkpoint(&checkpoint)?;
        Ok(())
    }

    fn read_checkpoint(&self) -> Result<MemoryCheckpoint> {
        if !self.path.exists() {
            return Ok(MemoryCheckpoint::default());
        }

        let content = fs::read_to_string(&self.path)?;
        if content.trim().is_empty() {
            return Ok(MemoryCheckpoint::default());
        }

        Ok(serde_json::from_str(&content)?)
    }

    fn write_checkpoint(&self, checkpoint: &MemoryCheckpoint) -> Result<()> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }

        let tmp_path = checkpoint_tmp_path(&self.path);
        let content = serde_json::to_string_pretty(checkpoint)?;
        fs::write(&tmp_path, content)?;
        fs::rename(tmp_path, &self.path)?;
        Ok(())
    }
}

#[derive(Debug)]
pub(crate) struct L0Store {
    jsonl_dir: PathBuf,
}

impl L0Store {
    pub(crate) fn new(jsonl_dir: PathBuf) -> Self {
        Self { jsonl_dir }
    }

    pub(crate) async fn start(&self) -> Result<()> {
        std::fs::create_dir_all(&self.jsonl_dir)?;
        Ok(())
    }

    pub(crate) async fn shutdown(&self) -> Result<()> {
        Ok(())
    }

    pub(crate) fn append_records(&self, records: &[L0MessageRecord]) -> Result<()> {
        if records.is_empty() {
            return Ok(());
        }

        fs::create_dir_all(&self.jsonl_dir)?;
        let date = records
            .first()
            .and_then(|record| record.recorded_at.get(0..10))
            .unwrap_or("unknown-date");
        let path = self.jsonl_dir.join(format!("{}.jsonl", date));

        let mut content = String::new();
        for record in records {
            content.push_str(&serde_json::to_string(record)?);
            content.push('\n');
        }

        let mut file = OpenOptions::new().create(true).append(true).open(path)?;
        file.write_all(content.as_bytes())?;
        file.flush()?;
        Ok(())
    }
}

#[derive(Debug)]
pub(crate) struct L0Index {
    sqlite_path: PathBuf,
}

impl L0Index {
    pub(crate) fn new(sqlite_path: PathBuf) -> Self {
        Self { sqlite_path }
    }

    pub(crate) async fn start(&self) -> Result<()> {
        if let Some(parent) = self.sqlite_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = self.open_connection()?;
        conn.execute_batch(L0_INDEX_SCHEMA_SQL)?;
        Ok(())
    }

    pub(crate) async fn shutdown(&self) -> Result<()> {
        Ok(())
    }

    pub(crate) fn upsert_batch(&self, records: &[L0MessageRecord]) -> Result<usize> {
        if records.is_empty() {
            return Ok(0);
        }

        let mut conn = self.open_connection()?;
        let tx = conn.transaction()?;
        {
            let mut stmt = tx.prepare(
                r#"
                INSERT INTO l0_messages (
                  message_key,
                  source_type,
                  conversation_id,
                  round_index,
                  message_id,
                  role,
                  content,
                  recorded_at,
                  timestamp_ms,
                  l0_round_seq
                )
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                ON CONFLICT(message_key) DO UPDATE SET
                  source_type = excluded.source_type,
                  conversation_id = excluded.conversation_id,
                  round_index = excluded.round_index,
                  message_id = excluded.message_id,
                  role = excluded.role,
                  content = excluded.content,
                  recorded_at = excluded.recorded_at,
                  timestamp_ms = excluded.timestamp_ms,
                  l0_round_seq = excluded.l0_round_seq
                "#,
            )?;

            for record in records {
                stmt.execute(params![
                    l0_message_key(record),
                    record.source_type,
                    record.conversation_id,
                    record.round_index as i64,
                    record.message_id,
                    external_role_as_str(&record.role),
                    record.content,
                    record.recorded_at,
                    record.timestamp_ms,
                    record.l0_round_seq,
                ])?;
            }
        }
        tx.commit()?;
        Ok(records.len())
    }

    pub(crate) fn current_max_l0_round_seq(&self, source_type: &str) -> Result<Option<i64>> {
        let conn = self.open_connection()?;
        conn.query_row(
            "SELECT MAX(l0_round_seq) FROM l0_messages WHERE source_type = ?1",
            params![source_type],
            |row| row.get::<_, Option<i64>>(0),
        )
        .map_err(Into::into)
    }

    pub(crate) fn pending_round_count_after(
        &self,
        source_type: &str,
        after_seq: i64,
    ) -> Result<usize> {
        let conn = self.open_connection()?;
        let count: i64 = conn.query_row(
            r#"
            SELECT COUNT(DISTINCT l0_round_seq)
            FROM l0_messages
            WHERE source_type = ?1 AND l0_round_seq > ?2
            "#,
            params![source_type, after_seq],
            |row| row.get(0),
        )?;
        Ok(count.max(0) as usize)
    }

    pub(crate) fn read_l1_batch(
        &self,
        source_type: &str,
        cursor_seq: i64,
        to_seq: i64,
        max_messages: usize,
    ) -> Result<L1ReadBatch> {
        let conn = self.open_connection()?;
        let mut round_stmt = conn.prepare(
            r#"
            SELECT l0_round_seq, COUNT(*) AS message_count
            FROM l0_messages
            WHERE source_type = ?1
              AND l0_round_seq >= ?2
              AND l0_round_seq <= ?3
            GROUP BY l0_round_seq
            ORDER BY l0_round_seq ASC
            "#,
        )?;
        let round_rows = round_stmt.query_map(params![source_type, cursor_seq, to_seq], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)? as usize))
        })?;

        let mut selected_message_count = 0usize;
        let mut selected_round_count = 0usize;
        let mut batch_to_seq = cursor_seq - 1;
        for row in round_rows {
            let (round_seq, message_count) = row?;
            if selected_round_count > 0
                && selected_message_count + message_count > max_messages.max(1)
            {
                break;
            }
            selected_round_count += 1;
            selected_message_count += message_count;
            batch_to_seq = round_seq;
        }

        if selected_round_count == 0 {
            return Ok(L1ReadBatch {
                source_type: source_type.to_string(),
                batch_from_seq: cursor_seq,
                batch_to_seq: cursor_seq - 1,
                message_count: 0,
                round_count: 0,
                rounds: Vec::new(),
                has_more: false,
            });
        }

        let messages = self.fetch_messages_between(source_type, cursor_seq, batch_to_seq)?;
        let rounds = group_l1_messages_into_rounds(messages);

        Ok(L1ReadBatch {
            source_type: source_type.to_string(),
            batch_from_seq: cursor_seq,
            batch_to_seq,
            message_count: selected_message_count,
            round_count: selected_round_count,
            rounds,
            has_more: batch_to_seq < to_seq,
        })
    }

    pub(crate) fn fetch_background_messages(
        &self,
        source_type: &str,
        conversation_id: &str,
        before_seq: i64,
        limit: usize,
    ) -> Result<Vec<L0MessageForL1>> {
        if limit == 0 {
            return Ok(Vec::new());
        }

        let conn = self.open_connection()?;
        let mut stmt = conn.prepare(
            r#"
            SELECT message_key, source_type, conversation_id, round_index,
                   message_id, role, content, timestamp_ms, recorded_at, l0_round_seq
            FROM l0_messages
            WHERE source_type = ?1
              AND conversation_id = ?2
              AND l0_round_seq < ?3
            ORDER BY l0_round_seq DESC, timestamp_ms DESC, message_id DESC
            LIMIT ?4
            "#,
        )?;
        let rows = stmt.query_map(
            params![source_type, conversation_id, before_seq, limit as i64],
            read_l0_message_for_l1,
        )?;

        let mut messages = Vec::new();
        for row in rows {
            messages.push(row?);
        }
        messages.reverse();
        Ok(messages)
    }

    fn fetch_messages_between(
        &self,
        source_type: &str,
        from_seq: i64,
        to_seq: i64,
    ) -> Result<Vec<L0MessageForL1>> {
        let conn = self.open_connection()?;
        let mut stmt = conn.prepare(
            r#"
            SELECT message_key, source_type, conversation_id, round_index,
                   message_id, role, content, timestamp_ms, recorded_at, l0_round_seq
            FROM l0_messages
            WHERE source_type = ?1
              AND l0_round_seq >= ?2
              AND l0_round_seq <= ?3
            ORDER BY l0_round_seq ASC, timestamp_ms ASC, message_id ASC
            "#,
        )?;
        let rows = stmt.query_map(
            params![source_type, from_seq, to_seq],
            read_l0_message_for_l1,
        )?;

        let mut messages = Vec::new();
        for row in rows {
            messages.push(row?);
        }
        Ok(messages)
    }

    fn open_connection(&self) -> Result<Connection> {
        if let Some(parent) = self.sqlite_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(&self.sqlite_path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        Ok(conn)
    }
}

#[derive(Debug, Clone)]
pub(crate) struct L1CheckpointProgress {
    pub(crate) last_l1_l0_round_seq: i64,
    pub(crate) pending_round_count: usize,
}

const L0_INDEX_SCHEMA_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS l0_messages (
  message_key TEXT PRIMARY KEY,
  source_type TEXT NOT NULL,
  conversation_id TEXT NOT NULL,
  round_index INTEGER NOT NULL,
  message_id TEXT NOT NULL,
  role TEXT NOT NULL CHECK(role IN ('user', 'assistant')),
  content TEXT NOT NULL,
  recorded_at TEXT NOT NULL,
  timestamp_ms INTEGER NOT NULL DEFAULT 0,
  l0_round_seq INTEGER NOT NULL
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_l0_messages_unique_message
  ON l0_messages(source_type, conversation_id, round_index, message_id);

CREATE INDEX IF NOT EXISTS idx_l0_messages_source_round_seq
  ON l0_messages(source_type, l0_round_seq);

CREATE INDEX IF NOT EXISTS idx_l0_messages_source_conversation_round
  ON l0_messages(source_type, conversation_id, round_index);

CREATE INDEX IF NOT EXISTS idx_l0_messages_conversation
  ON l0_messages(conversation_id);

CREATE INDEX IF NOT EXISTS idx_l0_messages_recorded_at
  ON l0_messages(recorded_at);

CREATE INDEX IF NOT EXISTS idx_l0_messages_timestamp_ms
  ON l0_messages(timestamp_ms);
"#;

fn l0_message_key(record: &L0MessageRecord) -> String {
    format!(
        "{}:{}:{}:{}",
        record.source_type, record.conversation_id, record.round_index, record.message_id
    )
}

fn external_role_as_str(role: &crate::import::ExternalMessageRole) -> &'static str {
    match role {
        crate::import::ExternalMessageRole::User => "user",
        crate::import::ExternalMessageRole::Assistant => "assistant",
    }
}

fn read_l0_message_for_l1(row: &rusqlite::Row<'_>) -> rusqlite::Result<L0MessageForL1> {
    Ok(L0MessageForL1 {
        message_key: row.get(0)?,
        source_type: row.get(1)?,
        conversation_id: row.get(2)?,
        round_index: row.get::<_, i64>(3)? as usize,
        message_id: row.get(4)?,
        role: row.get(5)?,
        content: row.get(6)?,
        timestamp_ms: row.get(7)?,
        recorded_at: row.get(8)?,
        l0_round_seq: row.get(9)?,
    })
}

fn group_l1_messages_into_rounds(messages: Vec<L0MessageForL1>) -> Vec<L0RoundForL1> {
    let mut grouped: BTreeMap<i64, Vec<L0MessageForL1>> = BTreeMap::new();
    for message in messages {
        grouped
            .entry(message.l0_round_seq)
            .or_default()
            .push(message);
    }

    grouped
        .into_iter()
        .filter_map(|(l0_round_seq, messages)| {
            let first = messages.first()?;
            Some(L0RoundForL1 {
                source_type: first.source_type.clone(),
                conversation_id: first.conversation_id.clone(),
                round_index: first.round_index,
                l0_round_seq,
                messages,
            })
        })
        .collect()
}

pub(crate) struct PipelineManager {
    runner: Arc<L1Runner>,
    source_locks: Mutex<BTreeMap<String, Arc<Mutex<()>>>>,
}

impl PipelineManager {
    pub(crate) fn new(runner: Arc<L1Runner>) -> Self {
        Self {
            runner,
            source_locks: Mutex::new(BTreeMap::new()),
        }
    }

    pub(crate) async fn start(&self) -> Result<()> {
        Ok(())
    }

    pub(crate) async fn notify_l0_rounds_written(
        &self,
        source_type: &str,
        round_count: usize,
    ) -> Result<PipelineNotifyResult> {
        if round_count == 0 {
            return Ok(PipelineNotifyResult {
                notified: false,
                notified_round_count: 0,
                l1_triggered: false,
                reason: Some("no_new_rounds".to_string()),
            });
        }

        let source_lock = self.source_lock(source_type).await;
        let _guard = source_lock.lock().await;
        let run = self.runner.run_source(source_type, false, None).await?;

        Ok(PipelineNotifyResult {
            notified: true,
            notified_round_count: round_count,
            l1_triggered: run.triggered,
            reason: if run.triggered {
                Some(format!(
                    "l1_processed_rounds={}, store_events={}, merge_events={}, update_events={}",
                    run.processed_round_count,
                    run.store_event_count,
                    run.merge_event_count,
                    run.update_event_count
                ))
            } else {
                Some("l1_threshold_not_reached".to_string())
            },
        })
    }

    pub(crate) async fn flush_source(&self, source_type: &str) -> Result<FlushSourceOutput> {
        let source_lock = self.source_lock(source_type).await;
        let _guard = source_lock.lock().await;
        let run = self.runner.run_source(source_type, true, None).await?;

        Ok(FlushSourceOutput {
            source_type: source_type.to_string(),
            flushed: true,
            l1_triggered: run.triggered,
            reason: if run.triggered {
                Some(format!(
                    "l1_flushed_rounds={}, store_events={}, merge_events={}, update_events={}",
                    run.processed_round_count,
                    run.store_event_count,
                    run.merge_event_count,
                    run.update_event_count
                ))
            } else {
                Some("no_pending_l1_rounds".to_string())
            },
        })
    }

    pub(crate) async fn shutdown(&self) -> Result<()> {
        Ok(())
    }

    async fn source_lock(&self, source_type: &str) -> Arc<Mutex<()>> {
        let mut locks = self.source_locks.lock().await;
        locks
            .entry(source_type.to_string())
            .or_insert_with(|| Arc::new(Mutex::new(())))
            .clone()
    }
}

#[derive(Debug, Default)]
pub(crate) struct BackgroundTaskRegistry {
    pending: AtomicUsize,
}

impl BackgroundTaskRegistry {
    pub(crate) fn len(&self) -> usize {
        self.pending.load(Ordering::SeqCst)
    }

    pub(crate) async fn drain_with_timeout(&self, _timeout: Duration) -> Result<()> {
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct MemoryCheckpoint {
    schema_version: u32,
    #[serde(default)]
    import_progress: BTreeMap<String, SourceImportProgress>,
    #[serde(default)]
    promotion_progress: BTreeMap<String, SourcePromotionProgress>,
    #[serde(default)]
    persona_progress: PersonaProgress,
}

impl Default for MemoryCheckpoint {
    fn default() -> Self {
        Self {
            schema_version: 1,
            import_progress: BTreeMap::new(),
            promotion_progress: BTreeMap::new(),
            persona_progress: PersonaProgress::default(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct SourceImportProgress {
    #[serde(default)]
    last_import_run_id: Option<String>,
    #[serde(default)]
    last_imported_at: Option<String>,
    #[serde(default)]
    conversations: BTreeMap<String, ConversationImportProgress>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ConversationImportProgress {
    last_recorded_round_index: usize,
    updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SourcePromotionProgress {
    #[serde(default)]
    last_l1_l0_round_seq: i64,
    #[serde(default, alias = "last_l2_l1_memory_seq")]
    last_l2_l1_event_seq: i64,
    #[serde(default)]
    pending_round_count: usize,
    #[serde(default, alias = "pending_l1_memory_count")]
    pending_l1_event_count: usize,
    #[serde(default = "default_next_l0_round_seq")]
    next_l0_round_seq: i64,
    #[serde(default)]
    last_l1_run_at: Option<String>,
    #[serde(default)]
    last_l2_run_at: Option<String>,
    #[serde(default)]
    l1_run_count: usize,
    #[serde(default)]
    l2_run_count: usize,
}

impl Default for SourcePromotionProgress {
    fn default() -> Self {
        Self {
            last_l1_l0_round_seq: 0,
            last_l2_l1_event_seq: 0,
            pending_round_count: 0,
            pending_l1_event_count: 0,
            next_l0_round_seq: 1,
            last_l1_run_at: None,
            last_l2_run_at: None,
            l1_run_count: 0,
            l2_run_count: 0,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct PersonaProgress {
    #[serde(default, alias = "last_persona_l1_memory_seq")]
    last_persona_l1_event_seq: i64,
    #[serde(default)]
    last_persona_time: Option<String>,
    #[serde(default, alias = "memories_since_last_persona")]
    events_since_last_persona: usize,
    #[serde(default)]
    scenes_processed: usize,
    #[serde(default)]
    request_persona_update: bool,
    #[serde(default)]
    persona_update_reason: Option<String>,
}

fn default_next_l0_round_seq() -> i64 {
    1
}

fn checkpoint_tmp_path(path: &Path) -> PathBuf {
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("checkpoint.json");
    path.with_file_name(format!("{}.tmp", file_name))
}

fn now_rfc3339() -> String {
    chrono::Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true)
}
