//! Artifact operations.

use rusqlite::{params, OptionalExtension};

use crate::error::Result;
use crate::schema::ArtifactRecord;

use super::ArtifactStore;

/// Insert Artifact record.
pub fn insert_artifact(store: &ArtifactStore, artifact: &ArtifactRecord) -> Result<()> {
    let conn = store.get_conn()?;
    conn.execute(
        "INSERT OR REPLACE INTO artifacts
         (id, path, name, ext, task_id, role, size, created_at, updated_at, is_deleted)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            artifact.id,
            artifact.path,
            artifact.name,
            artifact.ext,
            artifact.task_id,
            artifact.role,
            artifact.size,
            artifact.created_at,
            artifact.updated_at,
            artifact.is_deleted as i32
        ],
    )?;
    Ok(())
}

/// Batch insert Artifact records.
pub fn insert_artifacts_batch(store: &ArtifactStore, artifacts: &[ArtifactRecord]) -> Result<()> {
    let mut conn = store.get_conn()?;
    let tx = conn.transaction()?;

    for artifact in artifacts {
        tx.execute(
            "INSERT OR REPLACE INTO artifacts
             (id, path, name, ext, task_id, role, size, created_at, updated_at, is_deleted)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                artifact.id,
                artifact.path,
                artifact.name,
                artifact.ext,
                artifact.task_id,
                artifact.role,
                artifact.size,
                artifact.created_at,
                artifact.updated_at,
                artifact.is_deleted as i32
            ],
        )?;
    }

    tx.commit()?;
    Ok(())
}

/// Get Artifact by ID.
pub fn get_artifact_by_id(store: &ArtifactStore, id: &str) -> Result<Option<ArtifactRecord>> {
    let conn = store.get_conn()?;

    let mut stmt = conn.prepare(
        "SELECT id, path, name, ext, task_id, role, size, created_at, updated_at, is_deleted
         FROM artifacts WHERE id = ?"
    )?;

    let result = stmt
        .query_row(params![id], |row| {
            Ok(ArtifactRecord {
                id: row.get(0)?,
                path: row.get(1)?,
                name: row.get(2)?,
                ext: row.get(3)?,
                task_id: row.get(4)?,
                role: row.get(5)?,
                size: row.get(6)?,
                created_at: row.get(7)?,
                updated_at: row.get(8)?,
                is_deleted: row.get::<_, i32>(9)? != 0,
            })
        })
        .optional()?;

    Ok(result)
}

/// Get Artifact by path.
pub fn get_artifact_by_path(store: &ArtifactStore, path: &str) -> Result<Option<ArtifactRecord>> {
    let conn = store.get_conn()?;

    let mut stmt = conn.prepare(
        "SELECT id, path, name, ext, task_id, role, size, created_at, updated_at, is_deleted
         FROM artifacts WHERE path = ?"
    )?;

    let result = stmt
        .query_row(params![path], |row| {
            Ok(ArtifactRecord {
                id: row.get(0)?,
                path: row.get(1)?,
                name: row.get(2)?,
                ext: row.get(3)?,
                task_id: row.get(4)?,
                role: row.get(5)?,
                size: row.get(6)?,
                created_at: row.get(7)?,
                updated_at: row.get(8)?,
                is_deleted: row.get::<_, i32>(9)? != 0,
            })
        })
        .optional()?;

    Ok(result)
}

/// Mark file as artifact (user manual marking).
pub fn mark_artifact(store: &ArtifactStore, task_id: &str, path: &str) -> Result<()> {
    let conn = store.get_conn()?;

    let id = format!("art_{}", uuid::Uuid::new_v4().hyphenated());
    let now = chrono::Utc::now().timestamp_millis();

    let name = std::path::Path::new(path)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_string());
    let ext = std::path::Path::new(path)
        .extension()
        .map(|e| e.to_string_lossy().to_string());

    conn.execute(
        "INSERT OR REPLACE INTO artifacts
         (id, path, name, ext, task_id, role, size, created_at, updated_at, is_deleted)
         VALUES (?1, ?2, ?3, ?4, ?5, 'marked', 0, ?6, ?6, 0)",
        params![id, path, name, ext, task_id, now],
    )?;

    Ok(())
}

/// Unmark artifact.
pub fn unmark_artifact(store: &ArtifactStore, task_id: &str, path: &str) -> Result<()> {
    let conn = store.get_conn()?;

    let result = conn.execute(
        "UPDATE artifacts SET is_deleted = 1, updated_at = ?1
         WHERE task_id = ?2 AND path = ?3 AND role = 'marked'",
        params![chrono::Utc::now().timestamp_millis(), task_id, path],
    )?;

    if result == 0 {
        tracing::debug!("No marked artifact found for task={} path={}", task_id, path);
    }

    Ok(())
}

/// List marked artifacts for a task.
pub fn list_marked_artifacts(store: &ArtifactStore, task_id: &str) -> Result<Vec<ArtifactRecord>> {
    let conn = store.get_conn()?;

    let mut stmt = conn.prepare(
        "SELECT id, path, name, ext, task_id, role, size, created_at, updated_at, is_deleted
         FROM artifacts WHERE task_id = ? AND role = 'marked' AND is_deleted = 0
         ORDER BY created_at DESC"
    )?;

    let artifacts = stmt
        .query_map(params![task_id], |row: &rusqlite::Row| {
            Ok(ArtifactRecord {
                id: row.get(0)?,
                path: row.get(1)?,
                name: row.get(2)?,
                ext: row.get(3)?,
                task_id: row.get(4)?,
                role: row.get(5)?,
                size: row.get(6)?,
                created_at: row.get(7)?,
                updated_at: row.get(8)?,
                is_deleted: row.get::<_, i32>(9)? != 0,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;

    Ok(artifacts)
}

/// Check if path is marked as artifact.
pub fn is_marked_artifact(store: &ArtifactStore, task_id: &str, path: &str) -> Result<bool> {
    let conn = store.get_conn()?;

    let count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM artifacts
         WHERE task_id = ? AND path = ? AND role = 'marked' AND is_deleted = 0",
        params![task_id, path],
        |row: &rusqlite::Row| row.get(0),
    )?;

    Ok(count > 0)
}