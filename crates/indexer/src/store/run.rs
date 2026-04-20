//! Run operations.

use rusqlite::{OptionalExtension, params};

use crate::error::Result;
use crate::schema::RunRecord;

use super::ArtifactStore;

/// Insert Run record.
pub fn insert_run(store: &ArtifactStore, run: &RunRecord) -> Result<()> {
    let conn = store.get_conn()?;
    conn.execute(
        "INSERT OR REPLACE INTO runs
         (run_id, task_id, agent_id, status, started_at, finished_at, input_tokens, output_tokens)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            run.run_id,
            run.task_id,
            run.agent_id,
            run.status,
            run.started_at,
            run.finished_at,
            run.input_tokens,
            run.output_tokens
        ],
    )?;
    Ok(())
}

/// Update Run token statistics.
pub fn update_run_tokens(store: &ArtifactStore, run_id: &str, input_tokens: i64, output_tokens: i64) -> Result<()> {
    let conn = store.get_conn()?;
    conn.execute(
        "UPDATE runs SET input_tokens = ?1, output_tokens = ?2 WHERE run_id = ?3",
        params![input_tokens, output_tokens, run_id],
    )?;
    Ok(())
}

/// Get Task token statistics.
pub fn get_task_token_stats(store: &ArtifactStore, task_id: &str) -> Result<(i64, i64)> {
    let conn = store.get_conn()?;

    let result = conn.query_row(
        "SELECT COALESCE(SUM(input_tokens), 0), COALESCE(SUM(output_tokens), 0) FROM runs WHERE task_id = ?",
        params![task_id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    ).optional()?;

    Ok(result.unwrap_or((0, 0)))
}

/// Get Task Agent token statistics.
pub fn get_agent_token_stats(store: &ArtifactStore, task_id: &str, agent_id: &str) -> Result<(i64, i64)> {
    let conn = store.get_conn()?;

    let result = conn.query_row(
        "SELECT COALESCE(SUM(input_tokens), 0), COALESCE(SUM(output_tokens), 0) FROM runs WHERE task_id = ? AND agent_id = ?",
        params![task_id, agent_id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    ).optional()?;

    Ok(result.unwrap_or((0, 0)))
}

/// Get Run by ID.
pub fn get_run_by_id(store: &ArtifactStore, run_id: &str) -> Result<Option<RunRecord>> {
    let conn = store.get_conn()?;

    let mut stmt = conn.prepare(
        "SELECT run_id, task_id, agent_id, status, started_at, finished_at, input_tokens, output_tokens
         FROM runs WHERE run_id = ?"
    )?;

    let result = stmt
        .query_row(params![run_id], |row| {
            Ok(RunRecord {
                run_id: row.get(0)?,
                task_id: row.get(1)?,
                agent_id: row.get(2)?,
                status: row.get(3)?,
                started_at: row.get(4)?,
                finished_at: row.get(5)?,
                input_tokens: row.get(6)?,
                output_tokens: row.get(7)?,
            })
        })
        .optional()?;

    Ok(result)
}

/// Get all Runs for a Task (sorted by time).
pub fn get_runs_by_task_id(store: &ArtifactStore, task_id: &str) -> Result<Vec<RunRecord>> {
    let conn = store.get_conn()?;

    tracing::debug!("get_runs_by_task_id: task_id={}", task_id);

    let mut stmt = conn.prepare(
        "SELECT run_id, task_id, agent_id, status, started_at, finished_at, input_tokens, output_tokens
         FROM runs WHERE task_id = ?
         ORDER BY started_at ASC"
    )?;

    let runs = stmt
        .query_map(params![task_id], |row| {
            Ok(RunRecord {
                run_id: row.get(0)?,
                task_id: row.get(1)?,
                agent_id: row.get(2)?,
                status: row.get(3)?,
                started_at: row.get(4)?,
                finished_at: row.get(5)?,
                input_tokens: row.get(6)?,
                output_tokens: row.get(7)?,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;

    tracing::debug!("get_runs_by_task_id: found {} runs", runs.len());
    Ok(runs)
}

/// Get Run predecessor (previous Run in same Task by time).
/// History relation: predecessor is current Run's History Summary source.
pub fn get_run_predecessor(store: &ArtifactStore, run_id: &str) -> Result<Option<RunRecord>> {
    // Get current Run info first, return None if not found
    let current_run = match get_run_by_id(store, run_id)? {
        Some(run) => run,
        None => return Ok(None),
    };

    let conn = store.get_conn()?;

    // Find max started_at < current Run in same Task (immediate predecessor)
    let mut stmt = conn.prepare(
        "SELECT run_id, task_id, agent_id, status, started_at, finished_at, input_tokens, output_tokens
         FROM runs
         WHERE task_id = ? AND started_at < ?
         ORDER BY started_at DESC
         LIMIT 1"
    )?;

    let result = stmt
        .query_row(params![current_run.task_id, current_run.started_at], |row| {
            Ok(RunRecord {
                run_id: row.get(0)?,
                task_id: row.get(1)?,
                agent_id: row.get(2)?,
                status: row.get(3)?,
                started_at: row.get(4)?,
                finished_at: row.get(5)?,
                input_tokens: row.get(6)?,
                output_tokens: row.get(7)?,
            })
        })
        .optional()?;

    Ok(result)
}

/// Get Run successor (next Run in same Task by time).
/// History relation: successor uses current Run's History Summary.
pub fn get_run_successor(store: &ArtifactStore, run_id: &str) -> Result<Option<RunRecord>> {
    // Get current Run info first, return None if not found
    let current_run = match get_run_by_id(store, run_id)? {
        Some(run) => run,
        None => return Ok(None),
    };

    let conn = store.get_conn()?;

    // Find min started_at > current Run in same Task (immediate successor)
    let mut stmt = conn.prepare(
        "SELECT run_id, task_id, agent_id, status, started_at, finished_at, input_tokens, output_tokens
         FROM runs
         WHERE task_id = ? AND started_at > ?
         ORDER BY started_at ASC
         LIMIT 1"
    )?;

    let result = stmt
        .query_row(params![current_run.task_id, current_run.started_at], |row| {
            Ok(RunRecord {
                run_id: row.get(0)?,
                task_id: row.get(1)?,
                agent_id: row.get(2)?,
                status: row.get(3)?,
                started_at: row.get(4)?,
                finished_at: row.get(5)?,
                input_tokens: row.get(6)?,
                output_tokens: row.get(7)?,
            })
        })
        .optional()?;

    Ok(result)
}

/// Helper to parse RunRecord from row.
pub fn parse_run_from_row(row: &rusqlite::Row) -> std::result::Result<RunRecord, rusqlite::Error> {
    Ok(RunRecord {
        run_id: row.get(0)?,
        task_id: row.get(1)?,
        agent_id: row.get(2)?,
        status: row.get(3)?,
        started_at: row.get(4)?,
        finished_at: row.get(5)?,
        input_tokens: row.get(6)?,
        output_tokens: row.get(7)?,
    })
}