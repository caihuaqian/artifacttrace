//! Run-File relation operations.

use rusqlite::params;

use crate::error::Result;
use crate::schema::{RunFileRelation, RunRecord, RelationType};

use super::ArtifactStore;
use super::run::parse_run_from_row;

/// Insert relation record.
pub fn insert_relation(store: &ArtifactStore, relation: &RunFileRelation) -> Result<()> {
    let conn = store.get_conn()?;
    conn.execute(
        "INSERT INTO run_file_relations
         (run_id, step_id, task_id, data_id, data_type, relation_type, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            relation.run_id,
            relation.step_id,
            relation.task_id,
            relation.data_id,
            relation.data_type,
            relation.relation_type.as_str(),
            relation.created_at
        ],
    )?;
    Ok(())
}

/// Batch insert relation records.
pub fn insert_relations_batch(store: &ArtifactStore, relations: &[RunFileRelation]) -> Result<()> {
    let mut conn = store.get_conn()?;
    let tx = conn.transaction()?;

    for relation in relations {
        tx.execute(
            "INSERT INTO run_file_relations
             (run_id, step_id, task_id, data_id, data_type, relation_type, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                relation.run_id,
                relation.step_id,
                relation.task_id,
                relation.data_id,
                relation.data_type,
                relation.relation_type.as_str(),
                relation.created_at
            ],
        )?;
    }

    tx.commit()?;
    Ok(())
}

/// Get file upstream relations (which Runs created/modified this file).
pub fn get_produced_by_runs(store: &ArtifactStore, data_id: &str) -> Result<Vec<RunRecord>> {
    let conn = store.get_conn()?;

    tracing::debug!("get_produced_by_runs: data_id={}", data_id);

    let mut stmt = conn.prepare(
        "SELECT r.run_id, r.task_id, r.agent_id, r.status, r.started_at, r.finished_at, r.input_tokens, r.output_tokens
         FROM runs r
         JOIN run_file_relations rel ON r.run_id = rel.run_id
         WHERE rel.data_id = ? AND rel.relation_type IN ('write', 'modify')"
    )?;

    let runs = stmt
        .query_map(params![data_id], parse_run_from_row)?
        .collect::<std::result::Result<Vec<_>, _>>()?;

    tracing::debug!("get_produced_by_runs: found {} runs", runs.len());
    Ok(runs)
}

/// Get file downstream relations (which Runs read this data).
pub fn get_used_by_runs(store: &ArtifactStore, data_id: &str) -> Result<Vec<RunRecord>> {
    let conn = store.get_conn()?;

    tracing::debug!("get_used_by_runs: data_id={}", data_id);

    let mut stmt = conn.prepare(
        "SELECT r.run_id, r.task_id, r.agent_id, r.status, r.started_at, r.finished_at, r.input_tokens, r.output_tokens
         FROM runs r
         JOIN run_file_relations rel ON r.run_id = rel.run_id
         WHERE rel.data_id = ? AND rel.relation_type = 'read'"
    )?;

    let runs = stmt
        .query_map(params![data_id], parse_run_from_row)?
        .collect::<std::result::Result<Vec<_>, _>>()?;

    tracing::debug!("get_used_by_runs: found {} runs", runs.len());
    Ok(runs)
}

/// Get all relations for a data_id (with full step_id, data_type info).
pub fn get_relations_by_data_id(
    store: &ArtifactStore,
    data_id: &str,
    task_id: Option<&str>,
) -> Result<Vec<RunFileRelation>> {
    let conn = store.get_conn()?;

    tracing::debug!("get_relations_by_data_id: data_id={}, task_id={:?}", data_id, task_id);

    let (sql, params_vec): (String, Vec<Box<dyn rusqlite::ToSql>>) = if let Some(tid) = task_id {
        (
            "SELECT run_id, step_id, task_id, data_id, data_type, relation_type, created_at
             FROM run_file_relations
             WHERE data_id = ? AND task_id = ?
             ORDER BY created_at DESC".to_string(),
            vec![Box::new(data_id.to_string()), Box::new(tid.to_string())]
        )
    } else {
        (
            "SELECT run_id, step_id, task_id, data_id, data_type, relation_type, created_at
             FROM run_file_relations
             WHERE data_id = ?
             ORDER BY created_at DESC".to_string(),
            vec![Box::new(data_id.to_string())]
        )
    };

    let params_refs: Vec<&dyn rusqlite::ToSql> = params_vec.iter().map(|p| p.as_ref()).collect();

    let mut stmt = conn.prepare(&sql)?;
    let relations = stmt
        .query_map(params_refs.as_slice(), parse_relation_from_row)?
        .collect::<std::result::Result<Vec<_>, _>>()?;

    tracing::debug!("get_relations_by_data_id: found {} relations", relations.len());
    Ok(relations)
}

/// Get all relations for a Run.
pub fn get_relations_by_run_id(store: &ArtifactStore, run_id: &str) -> Result<Vec<RunFileRelation>> {
    let conn = store.get_conn()?;

    tracing::debug!("get_relations_by_run_id: run_id={}", run_id);

    let mut stmt = conn.prepare(
        "SELECT run_id, step_id, task_id, data_id, data_type, relation_type, created_at
         FROM run_file_relations
         WHERE run_id = ?
         ORDER BY created_at ASC"
    )?;

    let relations = stmt
        .query_map(params![run_id], parse_relation_from_row)?
        .collect::<std::result::Result<Vec<_>, _>>()?;

    tracing::debug!("get_relations_by_run_id: found {} relations", relations.len());
    Ok(relations)
}

/// Helper to parse RunFileRelation from row.
fn parse_relation_from_row(row: &rusqlite::Row) -> std::result::Result<RunFileRelation, rusqlite::Error> {
    let relation_type_str: String = row.get(5)?;
    let relation_type = RelationType::from_str(&relation_type_str)
        .unwrap_or(RelationType::Read);

    Ok(RunFileRelation {
        run_id: row.get(0)?,
        step_id: row.get(1)?,
        task_id: row.get(2)?,
        data_id: row.get(3)?,
        data_type: row.get(4)?,
        relation_type,
        created_at: row.get(6)?,
    })
}