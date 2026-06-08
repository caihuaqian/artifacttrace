use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;

use chrono::SecondsFormat;
use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;

use super::types::{
    L1DedupAction, L1DedupDecision, L1Evidence, L1MemoryEvent, L1MemoryRecord, L1MemoryStatus,
};
use crate::engine::Result;

#[derive(Debug)]
pub(crate) struct L1Store {
    jsonl_dir: PathBuf,
    sqlite_path: PathBuf,
}

#[derive(Debug, Clone)]
pub(crate) struct L1WriteOutcome {
    pub store_event_count: usize,
    pub merge_event_count: usize,
    pub update_event_count: usize,
    pub skipped_count: usize,
}

impl L1Store {
    pub(crate) fn new(jsonl_dir: PathBuf, sqlite_path: PathBuf) -> Self {
        Self {
            jsonl_dir,
            sqlite_path,
        }
    }

    pub(crate) async fn start(&self) -> Result<()> {
        fs::create_dir_all(&self.jsonl_dir)?;
        if let Some(parent) = self.sqlite_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let conn = self.open_connection()?;
        conn.execute_batch(L1_SCHEMA_SQL)?;
        Ok(())
    }

    pub(crate) async fn shutdown(&self) -> Result<()> {
        Ok(())
    }

    pub(crate) fn previous_scene_name(
        &self,
        source_type: &str,
        conversation_id: &str,
    ) -> Result<Option<String>> {
        let conn = self.open_connection()?;
        let scene = conn
            .query_row(
                r#"
                SELECT last_scene_name
                FROM l1_conversation_state
                WHERE source_type = ?1 AND conversation_id = ?2
                "#,
                params![source_type, conversation_id],
                |row| row.get::<_, Option<String>>(0),
            )
            .optional()?
            .flatten();
        Ok(scene)
    }

    pub(crate) fn commit_scene_state(
        &self,
        source_type: &str,
        conversation_id: &str,
        scene_name: &str,
        last_l0_round_seq: i64,
    ) -> Result<()> {
        let conn = self.open_connection()?;
        conn.execute(
            r#"
            INSERT INTO l1_conversation_state (
              source_type,
              conversation_id,
              last_scene_name,
              last_l0_round_seq,
              updated_at
            )
            VALUES (?1, ?2, ?3, ?4, ?5)
            ON CONFLICT(source_type, conversation_id) DO UPDATE SET
              last_scene_name = excluded.last_scene_name,
              last_l0_round_seq = excluded.last_l0_round_seq,
              updated_at = excluded.updated_at
            "#,
            params![
                source_type,
                conversation_id,
                scene_name,
                last_l0_round_seq,
                now_rfc3339()
            ],
        )?;
        Ok(())
    }

    pub(crate) fn find_memory_by_dedupe_key(
        &self,
        dedupe_key: &str,
    ) -> Result<Option<L1MemoryRecord>> {
        let conn = self.open_connection()?;
        conn.query_row(
            r#"
            SELECT memory_id, source_type, conversation_id, scene_name, memory_type,
                   content, priority, confidence, status, dedupe_key, evidence_json,
                   first_l0_round_seq, last_l0_round_seq, created_at, updated_at
            FROM l1_memories
            WHERE dedupe_key = ?1
            "#,
            params![dedupe_key],
            read_memory_record,
        )
        .optional()
        .map_err(Into::into)
    }

    pub(crate) fn write_decisions(&self, decisions: &[L1DedupDecision]) -> Result<L1WriteOutcome> {
        let mut outcome = L1WriteOutcome {
            store_event_count: 0,
            merge_event_count: 0,
            update_event_count: 0,
            skipped_count: 0,
        };

        for decision in decisions {
            match self.write_decision(decision)? {
                L1DedupAction::Store => outcome.store_event_count += 1,
                L1DedupAction::Merge => outcome.merge_event_count += 1,
                L1DedupAction::Update => outcome.update_event_count += 1,
                L1DedupAction::Skip => outcome.skipped_count += 1,
            }
        }

        Ok(outcome)
    }

    fn write_decision(&self, decision: &L1DedupDecision) -> Result<L1DedupAction> {
        let created_at = now_rfc3339();
        let op = decision.action.as_str();
        let event_key = l1_event_key(
            &decision.draft.source_type,
            &decision.draft.conversation_id,
            decision.draft.target_start_l0_round_seq,
            decision.draft.target_end_l0_round_seq,
            &decision.draft.memory_id,
            op,
        );

        if decision.action == L1DedupAction::Skip {
            let event = L1MemoryEvent {
                l1_event_seq: None,
                event_key,
                event_id: Uuid::new_v4().to_string(),
                op: op.to_string(),
                memory_id: decision.draft.memory_id.clone(),
                source_type: decision.draft.source_type.clone(),
                conversation_id: decision.draft.conversation_id.clone(),
                scene_name: Some(decision.draft.scene_name.clone()),
                target_start_l0_round_seq: decision.draft.target_start_l0_round_seq,
                target_end_l0_round_seq: decision.draft.target_end_l0_round_seq,
                record: None,
                reason: decision.reason.clone(),
                created_at,
            };
            self.append_event(&event)?;
            return Ok(L1DedupAction::Skip);
        }

        let mut conn = self.open_connection()?;
        let tx = conn.transaction()?;
        let (record, actual_action) = match decision.action {
            L1DedupAction::Store => {
                let record = build_new_record(decision, &created_at);
                upsert_memory(&tx, &record)?;
                rebuild_fts(&tx, &record)?;
                (record, L1DedupAction::Store)
            }
            L1DedupAction::Merge => {
                let existing = self.find_memory_by_id_in_tx(
                    &tx,
                    decision
                        .existing_memory_id
                        .as_deref()
                        .unwrap_or(&decision.draft.memory_id),
                )?;
                let record = match existing {
                    Some(existing) => merge_record(existing, decision, &created_at),
                    None => build_new_record(decision, &created_at),
                };
                upsert_memory(&tx, &record)?;
                rebuild_fts(&tx, &record)?;
                (record, L1DedupAction::Merge)
            }
            L1DedupAction::Update => {
                let record = build_new_record(decision, &created_at);
                upsert_memory(&tx, &record)?;
                rebuild_fts(&tx, &record)?;
                (record, L1DedupAction::Update)
            }
            L1DedupAction::Skip => unreachable!("skip handled before transaction"),
        };

        let event = L1MemoryEvent {
            l1_event_seq: None,
            event_key,
            event_id: Uuid::new_v4().to_string(),
            op: actual_action.as_str().to_string(),
            memory_id: record.memory_id.clone(),
            source_type: record.source_type.clone(),
            conversation_id: record.conversation_id.clone(),
            scene_name: Some(decision.draft.scene_name.clone()),
            target_start_l0_round_seq: decision.draft.target_start_l0_round_seq,
            target_end_l0_round_seq: decision.draft.target_end_l0_round_seq,
            record: Some(record),
            reason: decision.reason.clone(),
            created_at,
        };
        self.append_event(&event)?;

        let inserted = insert_l1_event(&tx, &event)?;
        tx.commit()?;

        if inserted {
            Ok(actual_action)
        } else {
            Ok(L1DedupAction::Skip)
        }
    }

    fn find_memory_by_id_in_tx(
        &self,
        tx: &rusqlite::Transaction<'_>,
        memory_id: &str,
    ) -> Result<Option<L1MemoryRecord>> {
        tx.query_row(
            r#"
            SELECT memory_id, source_type, conversation_id, scene_name, memory_type,
                   content, priority, confidence, status, dedupe_key, evidence_json,
                   first_l0_round_seq, last_l0_round_seq, created_at, updated_at
            FROM l1_memories
            WHERE memory_id = ?1
            "#,
            params![memory_id],
            read_memory_record,
        )
        .optional()
        .map_err(Into::into)
    }

    fn append_event(&self, event: &L1MemoryEvent) -> Result<()> {
        fs::create_dir_all(&self.jsonl_dir)?;
        let date = event.created_at.get(0..10).unwrap_or("unknown-date");
        let path = self.jsonl_dir.join(format!("{}.jsonl", date));
        let line = serde_json::to_string(event)?;

        let mut file = OpenOptions::new().create(true).append(true).open(path)?;
        file.write_all(line.as_bytes())?;
        file.write_all(b"\n")?;
        file.flush()?;
        Ok(())
    }

    fn open_connection(&self) -> Result<Connection> {
        if let Some(parent) = self.sqlite_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(&self.sqlite_path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        Ok(conn)
    }
}

fn build_new_record(decision: &L1DedupDecision, now: &str) -> L1MemoryRecord {
    let first_l0_round_seq = decision
        .draft
        .evidence
        .iter()
        .map(|item| item.l0_round_seq)
        .min()
        .unwrap_or(decision.draft.target_start_l0_round_seq);
    let last_l0_round_seq = decision
        .draft
        .evidence
        .iter()
        .map(|item| item.l0_round_seq)
        .max()
        .unwrap_or(decision.draft.target_end_l0_round_seq);

    L1MemoryRecord {
        memory_id: decision.draft.memory_id.clone(),
        source_type: decision.draft.source_type.clone(),
        conversation_id: decision.draft.conversation_id.clone(),
        scene_name: decision.draft.scene_name.clone(),
        memory_type: decision.draft.memory_type.as_str().to_string(),
        content: decision.draft.content.clone(),
        priority: decision.draft.priority,
        confidence: 1.0,
        status: L1MemoryStatus::Active,
        dedupe_key: decision.draft.dedupe_key.clone(),
        evidence: decision.draft.evidence.clone(),
        first_l0_round_seq,
        last_l0_round_seq,
        created_at: now.to_string(),
        updated_at: now.to_string(),
    }
}

fn merge_record(
    mut existing: L1MemoryRecord,
    decision: &L1DedupDecision,
    now: &str,
) -> L1MemoryRecord {
    existing.evidence = merge_evidence(existing.evidence, decision.draft.evidence.clone());
    existing.last_l0_round_seq = existing
        .last_l0_round_seq
        .max(decision.draft.target_end_l0_round_seq);
    existing.priority = existing.priority.max(decision.draft.priority);
    existing.updated_at = now.to_string();
    existing
}

fn merge_evidence(existing: Vec<L1Evidence>, incoming: Vec<L1Evidence>) -> Vec<L1Evidence> {
    let mut merged: BTreeMap<(String, usize, i64), L1Evidence> = BTreeMap::new();
    for evidence in existing.into_iter().chain(incoming) {
        let key = (
            evidence.conversation_id.clone(),
            evidence.round_index,
            evidence.l0_round_seq,
        );
        merged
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
    merged.into_values().collect()
}

fn upsert_memory(tx: &rusqlite::Transaction<'_>, record: &L1MemoryRecord) -> Result<()> {
    tx.execute(
        r#"
        INSERT INTO l1_memories (
          memory_id,
          source_type,
          conversation_id,
          scene_name,
          memory_type,
          content,
          priority,
          confidence,
          status,
          dedupe_key,
          evidence_json,
          first_l0_round_seq,
          last_l0_round_seq,
          created_at,
          updated_at
        )
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
        ON CONFLICT(memory_id) DO UPDATE SET
          source_type = excluded.source_type,
          conversation_id = excluded.conversation_id,
          scene_name = l1_memories.scene_name,
          memory_type = excluded.memory_type,
          content = excluded.content,
          priority = excluded.priority,
          confidence = excluded.confidence,
          status = excluded.status,
          dedupe_key = excluded.dedupe_key,
          evidence_json = excluded.evidence_json,
          first_l0_round_seq = MIN(l1_memories.first_l0_round_seq, excluded.first_l0_round_seq),
          last_l0_round_seq = MAX(l1_memories.last_l0_round_seq, excluded.last_l0_round_seq),
          updated_at = excluded.updated_at
        "#,
        params![
            record.memory_id,
            record.source_type,
            record.conversation_id,
            record.scene_name,
            record.memory_type,
            record.content,
            record.priority as i64,
            record.confidence,
            record.status.as_str(),
            record.dedupe_key,
            serde_json::to_string(&record.evidence)?,
            record.first_l0_round_seq,
            record.last_l0_round_seq,
            record.created_at,
            record.updated_at,
        ],
    )?;
    Ok(())
}

fn rebuild_fts(tx: &rusqlite::Transaction<'_>, record: &L1MemoryRecord) -> Result<()> {
    tx.execute(
        "DELETE FROM l1_fts WHERE memory_id = ?1",
        params![record.memory_id],
    )?;
    tx.execute(
        r#"
        INSERT INTO l1_fts (
          content,
          content_original,
          memory_id,
          source_type,
          conversation_id,
          scene_name,
          memory_type,
          status,
          priority,
          updated_at
        )
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
        "#,
        params![
            record.content,
            record.content,
            record.memory_id,
            record.source_type,
            record.conversation_id,
            record.scene_name,
            record.memory_type,
            record.status.as_str(),
            record.priority as i64,
            record.updated_at,
        ],
    )?;
    Ok(())
}

fn insert_l1_event(tx: &rusqlite::Transaction<'_>, event: &L1MemoryEvent) -> Result<bool> {
    let before = tx.changes();
    tx.execute(
        r#"
        INSERT OR IGNORE INTO l1_events (
          event_key,
          event_id,
          op,
          memory_id,
          source_type,
          conversation_id,
          scene_name,
          target_start_l0_round_seq,
          target_end_l0_round_seq,
          event_json,
          created_at
        )
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
        "#,
        params![
            event.event_key,
            event.event_id,
            event.op,
            event.memory_id,
            event.source_type,
            event.conversation_id,
            event.scene_name,
            event.target_start_l0_round_seq,
            event.target_end_l0_round_seq,
            serde_json::to_string(event)?,
            event.created_at,
        ],
    )?;
    Ok(tx.changes() > before)
}

fn read_memory_record(row: &rusqlite::Row<'_>) -> rusqlite::Result<L1MemoryRecord> {
    let evidence_json: String = row.get(10)?;
    let evidence = serde_json::from_str(&evidence_json).map_err(|err| {
        rusqlite::Error::FromSqlConversionFailure(10, rusqlite::types::Type::Text, Box::new(err))
    })?;
    let status: String = row.get(8)?;
    let status = match status.as_str() {
        "disabled" => L1MemoryStatus::Disabled,
        _ => L1MemoryStatus::Active,
    };

    Ok(L1MemoryRecord {
        memory_id: row.get(0)?,
        source_type: row.get(1)?,
        conversation_id: row.get(2)?,
        scene_name: row.get::<_, Option<String>>(3)?.unwrap_or_default(),
        memory_type: row.get(4)?,
        content: row.get(5)?,
        priority: row.get::<_, i64>(6)? as u8,
        confidence: row.get::<_, f64>(7)? as f32,
        status,
        dedupe_key: row.get(9)?,
        evidence,
        first_l0_round_seq: row.get(11)?,
        last_l0_round_seq: row.get(12)?,
        created_at: row.get(13)?,
        updated_at: row.get(14)?,
    })
}

pub(crate) fn l1_dedupe_key(source_type: &str, memory_type: &str, content: &str) -> String {
    stable_hash(&format!(
        "{}\n{}\n{}",
        source_type,
        memory_type,
        normalize_content(content)
    ))
}

pub(crate) fn l1_memory_id(dedupe_key: &str) -> String {
    format!("l1_{}", dedupe_key)
}

fn l1_event_key(
    source_type: &str,
    conversation_id: &str,
    start_seq: i64,
    end_seq: i64,
    memory_id: &str,
    op: &str,
) -> String {
    stable_hash(&format!(
        "{}\n{}\n{}\n{}\n{}\n{}",
        source_type, conversation_id, start_seq, end_seq, memory_id, op
    ))
}

fn normalize_content(content: &str) -> String {
    content
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn stable_hash(input: &str) -> String {
    const FNV_OFFSET: u64 = 0xcbf29ce484222325;
    const FNV_PRIME: u64 = 0x100000001b3;

    let mut hash = FNV_OFFSET;
    for byte in input.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    format!("{:016x}", hash)
}

fn now_rfc3339() -> String {
    chrono::Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true)
}

const L1_SCHEMA_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS l1_events (
  l1_event_seq INTEGER PRIMARY KEY AUTOINCREMENT,
  event_key TEXT NOT NULL UNIQUE,
  event_id TEXT NOT NULL,
  op TEXT NOT NULL CHECK(op IN ('store', 'merge', 'update')),
  memory_id TEXT NOT NULL,
  source_type TEXT NOT NULL,
  conversation_id TEXT NOT NULL,
  scene_name TEXT,
  target_start_l0_round_seq INTEGER NOT NULL,
  target_end_l0_round_seq INTEGER NOT NULL,
  event_json TEXT NOT NULL,
  created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_l1_events_source_seq
  ON l1_events(source_type, l1_event_seq);

CREATE INDEX IF NOT EXISTS idx_l1_events_memory
  ON l1_events(memory_id);

CREATE INDEX IF NOT EXISTS idx_l1_events_op
  ON l1_events(op);

CREATE INDEX IF NOT EXISTS idx_l1_events_l0_range
  ON l1_events(source_type, target_end_l0_round_seq);

CREATE TABLE IF NOT EXISTS l1_memories (
  memory_id TEXT PRIMARY KEY,
  source_type TEXT NOT NULL,
  conversation_id TEXT NOT NULL,
  scene_name TEXT,
  memory_type TEXT NOT NULL,
  content TEXT NOT NULL,
  priority INTEGER NOT NULL,
  confidence REAL NOT NULL,
  status TEXT NOT NULL CHECK(status IN ('active', 'disabled')),
  dedupe_key TEXT NOT NULL,
  evidence_json TEXT NOT NULL,
  first_l0_round_seq INTEGER NOT NULL,
  last_l0_round_seq INTEGER NOT NULL,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_l1_source_type
  ON l1_memories(source_type, memory_type);

CREATE INDEX IF NOT EXISTS idx_l1_source_conversation
  ON l1_memories(source_type, conversation_id);

CREATE INDEX IF NOT EXISTS idx_l1_dedupe_key
  ON l1_memories(dedupe_key);

CREATE INDEX IF NOT EXISTS idx_l1_status
  ON l1_memories(status);

CREATE INDEX IF NOT EXISTS idx_l1_last_l0_round_seq
  ON l1_memories(last_l0_round_seq);

CREATE VIRTUAL TABLE IF NOT EXISTS l1_fts USING fts5(
  content,
  content_original UNINDEXED,
  memory_id UNINDEXED,
  source_type UNINDEXED,
  conversation_id UNINDEXED,
  scene_name UNINDEXED,
  memory_type UNINDEXED,
  status UNINDEXED,
  priority UNINDEXED,
  updated_at UNINDEXED
);

CREATE TABLE IF NOT EXISTS l1_conversation_state (
  source_type TEXT NOT NULL,
  conversation_id TEXT NOT NULL,
  last_scene_name TEXT,
  last_l0_round_seq INTEGER NOT NULL,
  updated_at TEXT NOT NULL,
  PRIMARY KEY(source_type, conversation_id)
);
"#;
