//! Query operations.

use crate::error::Result;
use crate::schema::ArtifactRecord;

use super::ArtifactStore;

/// List artifacts with pagination and filtering.
pub fn list_artifacts(
    store: &ArtifactStore,
    task_id: Option<&str>,
    ext: Option<&str>,
    role: Option<&str>,
    search: Option<&str>,
    offset: usize,
    limit: usize,
) -> Result<Vec<ArtifactRecord>> {
    let conn = store.get_conn()?;

    let mut sql = "SELECT id, path, name, ext, task_id, role, size, created_at, updated_at, is_deleted
                   FROM artifacts WHERE is_deleted = 0".to_string();
    let mut conditions = Vec::new();
    let mut params_vec: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();

    if let Some(t) = task_id {
        conditions.push("task_id = ?");
        params_vec.push(Box::new(t.to_string()));
    }

    if let Some(e) = ext {
        conditions.push("ext = ?");
        params_vec.push(Box::new(e.to_string()));
    }

    if let Some(r) = role {
        conditions.push("role = ?");
        params_vec.push(Box::new(r.to_string()));
    }

    if let Some(s) = search {
        conditions.push("(name LIKE ? OR path LIKE ?)");
        let search_pattern = format!("%{}%", s);
        params_vec.push(Box::new(search_pattern.clone()));
        params_vec.push(Box::new(search_pattern));
    }

    if !conditions.is_empty() {
        sql.push_str(" AND ");
        sql.push_str(&conditions.join(" AND "));
    }

    sql.push_str(" ORDER BY created_at DESC LIMIT ? OFFSET ?");
    params_vec.push(Box::new(limit as i64));
    params_vec.push(Box::new(offset as i64));

    let params_refs: Vec<&dyn rusqlite::ToSql> = params_vec.iter().map(|p| p.as_ref()).collect();

    let mut stmt = conn.prepare(&sql)?;
    let artifacts = stmt
        .query_map(params_refs.as_slice(), |row| {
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

/// Count artifacts with filtering.
pub fn count_artifacts(
    store: &ArtifactStore,
    task_id: Option<&str>,
    ext: Option<&str>,
    role: Option<&str>,
    search: Option<&str>,
) -> Result<usize> {
    let conn = store.get_conn()?;

    let mut sql = "SELECT COUNT(*) FROM artifacts WHERE is_deleted = 0".to_string();
    let mut conditions = Vec::new();
    let mut params_vec: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();

    if let Some(t) = task_id {
        conditions.push("task_id = ?");
        params_vec.push(Box::new(t.to_string()));
    }

    if let Some(e) = ext {
        conditions.push("ext = ?");
        params_vec.push(Box::new(e.to_string()));
    }

    if let Some(r) = role {
        conditions.push("role = ?");
        params_vec.push(Box::new(r.to_string()));
    }

    if let Some(s) = search {
        conditions.push("(name LIKE ? OR path LIKE ?)");
        let search_pattern = format!("%{}%", s);
        params_vec.push(Box::new(search_pattern.clone()));
        params_vec.push(Box::new(search_pattern));
    }

    if !conditions.is_empty() {
        sql.push_str(" AND ");
        sql.push_str(&conditions.join(" AND "));
    }

    let params_refs: Vec<&dyn rusqlite::ToSql> = params_vec.iter().map(|p| p.as_ref()).collect();

    let count: i64 = conn.query_row(&sql, params_refs.as_slice(), |row| row.get(0))?;
    Ok(count as usize)
}

/// List all Task IDs.
pub fn list_task_ids(store: &ArtifactStore) -> Result<Vec<String>> {
    let conn = store.get_conn()?;

    let mut stmt = conn.prepare(
        "SELECT DISTINCT task_id FROM artifacts WHERE task_id IS NOT NULL ORDER BY task_id"
    )?;

    let task_ids = stmt
        .query_map([], |row| row.get(0))?
        .collect::<std::result::Result<Vec<_>, _>>()?;

    Ok(task_ids)
}

/// List all extensions.
pub fn list_extensions(store: &ArtifactStore) -> Result<Vec<String>> {
    let conn = store.get_conn()?;

    let mut stmt = conn.prepare(
        "SELECT DISTINCT ext FROM artifacts WHERE ext IS NOT NULL ORDER BY ext"
    )?;

    let exts = stmt
        .query_map([], |row| row.get(0))?
        .collect::<std::result::Result<Vec<_>, _>>()?;

    Ok(exts)
}

/// List all roles.
pub fn list_roles(store: &ArtifactStore) -> Result<Vec<String>> {
    let conn = store.get_conn()?;

    let mut stmt = conn.prepare(
        "SELECT DISTINCT role FROM artifacts ORDER BY role"
    )?;

    let roles = stmt
        .query_map([], |row| row.get(0))?
        .collect::<std::result::Result<Vec<_>, _>>()?;

    Ok(roles)
}