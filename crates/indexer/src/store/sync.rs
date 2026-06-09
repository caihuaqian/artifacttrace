//! Artifact sync status operations
//!
//! 管理 artifact 同步到知识库的状态记录

use rusqlite::{params, OptionalExtension, Connection};
use std::sync::MutexGuard;

use crate::error::{IndexerError, Result};
use crate::schema::ArtifactSyncStatus;
use super::ArtifactStore;

/// 插入或更新同步记录
pub fn upsert_sync_status(
    store: &ArtifactStore,
    status: &ArtifactSyncStatus,
) -> Result<()> {
    let conn = store.get_conn()?;

    conn.execute(
        "INSERT OR REPLACE INTO artifact_sync_status
         (id, artifact_path, knowledge_id, knowledge_file_id, local_hash, remote_hash, synced_at, status, error, created_at)
         VALUES (
            COALESCE((SELECT id FROM artifact_sync_status WHERE artifact_path = ?1 AND knowledge_id = ?2), 0),
            ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9
         )",
        params![
            status.artifact_path,
            status.knowledge_id,
            status.knowledge_file_id,
            status.local_hash,
            status.remote_hash,
            status.synced_at,
            status.status,
            status.error,
            status.created_at,
        ],
    ).map_err(IndexerError::Sqlite)?;

    Ok(())
}

/// 获取单个 artifact 的同步状态
pub fn get_sync_status(
    store: &ArtifactStore,
    artifact_path: &str,
    knowledge_id: &str,
) -> Result<Option<ArtifactSyncStatus>> {
    let conn = store.get_conn()?;

    let result = conn
        .query_row(
            "SELECT id, artifact_path, knowledge_id, knowledge_file_id, local_hash, remote_hash, synced_at, status, error, created_at
             FROM artifact_sync_status
             WHERE artifact_path = ?1 AND knowledge_id = ?2",
            params![artifact_path, knowledge_id],
            |row| {
                Ok(ArtifactSyncStatus {
                    id: row.get(0)?,
                    artifact_path: row.get(1)?,
                    knowledge_id: row.get(2)?,
                    knowledge_file_id: row.get(3)?,
                    local_hash: row.get(4)?,
                    remote_hash: row.get(5)?,
                    synced_at: row.get(6)?,
                    status: row.get(7)?,
                    error: row.get(8)?,
                    created_at: row.get(9)?,
                })
            },
        )
        .optional()
        .map_err(IndexerError::Sqlite)?;

    Ok(result)
}

/// 获取某个知识库的所有同步状态
pub fn list_sync_status_by_knowledge(
    store: &ArtifactStore,
    knowledge_id: &str,
) -> Result<Vec<ArtifactSyncStatus>> {
    let conn = store.get_conn()?;

    let mut stmt = conn.prepare(
        "SELECT id, artifact_path, knowledge_id, knowledge_file_id, local_hash, remote_hash, synced_at, status, error, created_at
         FROM artifact_sync_status
         WHERE knowledge_id = ?1
         ORDER BY synced_at DESC",
    ).map_err(IndexerError::Sqlite)?;

    let records = stmt
        .query_map(params![knowledge_id], |row| {
            Ok(ArtifactSyncStatus {
                id: row.get(0)?,
                artifact_path: row.get(1)?,
                knowledge_id: row.get(2)?,
                knowledge_file_id: row.get(3)?,
                local_hash: row.get(4)?,
                remote_hash: row.get(5)?,
                synced_at: row.get(6)?,
                status: row.get(7)?,
                error: row.get(8)?,
                created_at: row.get(9)?,
            })
        })
        .map_err(IndexerError::Sqlite)?
        .collect::<std::result::Result<Vec<_>, _>>()?;

    Ok(records)
}

/// 获取某个 artifact 在所有知识库的同步状态
pub fn list_sync_status_by_artifact(
    store: &ArtifactStore,
    artifact_path: &str,
) -> Result<Vec<ArtifactSyncStatus>> {
    let conn = store.get_conn()?;

    let mut stmt = conn.prepare(
        "SELECT id, artifact_path, knowledge_id, knowledge_file_id, local_hash, remote_hash, synced_at, status, error, created_at
         FROM artifact_sync_status
         WHERE artifact_path = ?1
         ORDER BY synced_at DESC",
    ).map_err(IndexerError::Sqlite)?;

    let records = stmt
        .query_map(params![artifact_path], |row| {
            Ok(ArtifactSyncStatus {
                id: row.get(0)?,
                artifact_path: row.get(1)?,
                knowledge_id: row.get(2)?,
                knowledge_file_id: row.get(3)?,
                local_hash: row.get(4)?,
                remote_hash: row.get(5)?,
                synced_at: row.get(6)?,
                status: row.get(7)?,
                error: row.get(8)?,
                created_at: row.get(9)?,
            })
        })
        .map_err(IndexerError::Sqlite)?
        .collect::<std::result::Result<Vec<_>, _>>()?;

    Ok(records)
}

/// 删除同步记录
pub fn delete_sync_status(
    store: &ArtifactStore,
    artifact_path: &str,
    knowledge_id: &str,
) -> Result<()> {
    let conn = store.get_conn()?;

    conn.execute(
        "DELETE FROM artifact_sync_status WHERE artifact_path = ?1 AND knowledge_id = ?2",
        params![artifact_path, knowledge_id],
    ).map_err(IndexerError::Sqlite)?;

    Ok(())
}

/// 获取某个知识库中需要同步的 artifacts（本地 hash 变化或未同步）
pub fn list_artifacts_needing_sync(
    store: &ArtifactStore,
    knowledge_id: &str,
    current_hashes: &std::collections::HashMap<String, String>,
) -> Result<Vec<(String, Option<ArtifactSyncStatus>)>> {
    let conn = store.get_conn()?;

    // 获取所有已同步到该知识库的记录
    let synced_records = list_sync_status_by_knowledge(store, knowledge_id)?;

    let mut needs_sync = Vec::new();

    // 对于每个当前 artifact，检查是否需要同步
    for (path, current_hash) in current_hashes {
        let synced = synced_records.iter().find(|r| r.artifact_path == *path);

        match synced {
            Some(record) => {
                // 如果 hash 变化，需要重新同步
                if record.local_hash.as_ref() != Some(current_hash) {
                    needs_sync.push((path.clone(), Some(record.clone())));
                }
            }
            None => {
                // 未同步过
                needs_sync.push((path.clone(), None));
            }
        }
    }

    Ok(needs_sync)
}