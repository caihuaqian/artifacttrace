use crate::error::{FileMemoryError, Result};
use crate::service::valid_sha256;
use rusqlite::{
    params, params_from_iter, Connection, ErrorCode, OptionalExtension, TransactionBehavior,
};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::thread;
use std::time::Duration;

const SCHEMA_VERSION: i64 = 6;
const MAX_BUSY_RETRIES: usize = 6;

#[derive(Debug, Clone)]
pub(crate) struct Store {
    path: PathBuf,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FacetDependencyRow {
    pub ordinal: usize,
    pub repo: String,
    pub path: String,
    pub content_hash: String,
    pub workspace_relative_path: String,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FacetRow {
    pub id: i64,
    pub facet: String,
    pub dependency_digest: String,
    pub dependencies: Vec<FacetDependencyRow>,
}
#[derive(Debug, Clone)]
pub(crate) struct FacetInsert {
    pub facet: String,
    pub dependency_digest: String,
    pub dependencies: Vec<FacetDependencyRow>,
}

impl Store {
    pub(crate) fn new(path: PathBuf) -> Self {
        Self { path }
    }
    fn connect(&self) -> Result<Connection> {
        let conn = Connection::open(&self.path)?;
        conn.busy_timeout(Duration::from_millis(250))?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        Ok(conn)
    }
    pub(crate) fn initialize(&self) -> Result<()> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut conn = self.connect()?;
        let version = schema_version(&conn)?;
        if version > SCHEMA_VERSION {
            return Err(FileMemoryError::Task(format!(
                "unsupported file-memory schema version {version}"
            )));
        }
        let unversioned = version == 0 && known_tables_exist(&conn)?;
        if unversioned {
            if has_v6_shape(&conn)? {
                return migrate(&mut conn, false, false);
            }
            if has_v1_shape(&conn)? {
                return migrate(&mut conn, true, false);
            }
            return Err(FileMemoryError::Task(
                "unversioned file-memory database has an unknown or partial known schema".into(),
            ));
        }
        if version == 0 {
            return migrate(&mut conn, false, false);
        }
        if !valid_versioned_shape(&conn, version)? {
            return Err(FileMemoryError::Task(format!(
                "file-memory schema version {version} has an unknown or partial shape"
            )));
        }
        if version == SCHEMA_VERSION {
            conn.pragma_update(None, "journal_mode", "WAL")?;
            return Ok(());
        }
        migrate(&mut conn, version == 1, version >= 4)
    }

    #[cfg(test)]
    pub(crate) fn create_v5_for_test(
        &self,
        repo: &str,
        path: &str,
        hash: &str,
        fingerprint: &str,
        summary: &str,
    ) -> Result<()> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = self.connect()?;
        create_legacy_v5_schema(&conn)?;
        conn.execute("DELETE FROM schema_version", [])?;
        conn.execute(
            "INSERT INTO schema_version(version,applied_at) VALUES (5,0)",
            [],
        )?;
        conn.execute(
            "INSERT INTO file_summaries(repo,path,content_hash,generator_fingerprint,summary,model,created_at) VALUES (?1,?2,?3,?4,?5,'fake',0)",
            params![repo,path,hash,fingerprint,summary],
        )?;
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn create_partial_version_for_test(&self, version: i64) -> Result<()> {
        let conn = self.connect()?;
        conn.execute_batch("CREATE TABLE schema_version(version INTEGER PRIMARY KEY,applied_at INTEGER NOT NULL); CREATE TABLE file_summaries(generator_fingerprint TEXT NOT NULL,summary TEXT NOT NULL,marker TEXT NOT NULL); INSERT INTO file_summaries VALUES('fp','keep','row'); CREATE TABLE file_facets(id INTEGER PRIMARY KEY,dependency_digest TEXT NOT NULL); INSERT INTO file_facets VALUES(1,'digest'); CREATE TABLE facet_dependencies(facet_id INTEGER,ordinal INTEGER); INSERT INTO facet_dependencies VALUES(1,0);")?;
        conn.execute(
            "INSERT INTO schema_version(version,applied_at) VALUES (?1,0)",
            [version],
        )?;
        if version >= 4 {
            conn.execute_batch("CREATE TABLE facet_claims(facet_id INTEGER,ordinal INTEGER); INSERT INTO facet_claims VALUES(1,0); CREATE TABLE facet_claim_spans(facet_id INTEGER,claim_ordinal INTEGER,ordinal INTEGER); INSERT INTO facet_claim_spans VALUES(1,0,0);")?;
        }
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn raw_table_count_for_test(&self, table: &str) -> Result<usize> {
        Ok(self
            .connect()?
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
                row.get(0)
            })?)
    }

    #[cfg(test)]
    pub(crate) fn schema_version_for_test(&self) -> Result<i64> {
        schema_version(&self.connect()?)
    }

    pub(crate) fn summary(
        &self,
        repo: &str,
        path: &str,
        hash: &str,
        fingerprint: &str,
    ) -> Result<Option<String>> {
        self.connect()?.query_row("SELECT summary FROM file_summaries WHERE repo=?1 AND path=?2 AND content_hash=?3 AND generator_fingerprint=?4", params![repo,path,hash,fingerprint], |row| row.get(0)).optional().map_err(Into::into)
    }
    pub(crate) fn insert_summary(
        &self,
        repo: &str,
        path: &str,
        hash: &str,
        fingerprint: &str,
        summary: &str,
        model: &str,
    ) -> Result<bool> {
        Ok(self.connect()?.execute("INSERT INTO file_summaries(repo,path,content_hash,generator_fingerprint,summary,model,created_at) VALUES (?1,?2,?3,?4,?5,?6,?7) ON CONFLICT(repo,path,content_hash,generator_fingerprint) DO NOTHING", params![repo,path,hash,fingerprint,summary,model,now_millis()])? == 1)
    }
    pub(crate) fn facets(
        &self,
        repo: &str,
        path: &str,
        hash: &str,
        summary_fp: &str,
        facet_fp: &str,
    ) -> Result<Vec<FacetRow>> {
        let conn = self.connect()?;
        let mut roots = conn.prepare("SELECT id,facet,dependency_digest FROM file_facets WHERE repo=?1 AND path=?2 AND content_hash=?3 AND summary_fingerprint=?4 AND facet_pipeline_fingerprint=?5 ORDER BY id")?;
        let roots = roots
            .query_map(params![repo, path, hash, summary_fp, facet_fp], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut deps = conn.prepare("SELECT ordinal,dependency_repo,dependency_path,dependency_content_hash,workspace_relative_path FROM facet_dependencies WHERE facet_id=?1 ORDER BY ordinal")?;
        roots
            .into_iter()
            .map(|(id, facet, dependency_digest)| {
                let dependencies = deps
                    .query_map([id], |row| {
                        Ok(FacetDependencyRow {
                            ordinal: row.get(0)?,
                            repo: row.get(1)?,
                            path: row.get(2)?,
                            content_hash: row.get(3)?,
                            workspace_relative_path: row.get(4)?,
                        })
                    })?
                    .collect::<rusqlite::Result<Vec<_>>>()?;
                Ok(FacetRow {
                    id,
                    facet,
                    dependency_digest,
                    dependencies,
                })
            })
            .collect()
    }
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn insert_facets(
        &self,
        repo: &str,
        path: &str,
        hash: &str,
        summary_fp: &str,
        facet_fp: &str,
        inserts: &[FacetInsert],
        run_id: &str,
        agent: &str,
        limit: usize,
        stale_ids: &[i64],
        expected: &[(i64, String)],
    ) -> Result<usize> {
        for insert in inserts {
            validate_facet_input(&insert.dependencies)?;
        }
        for attempt in 0..=MAX_BUSY_RETRIES {
            match self.insert_facets_once(
                repo, path, hash, summary_fp, facet_fp, inserts, run_id, agent, limit, stale_ids,
                expected,
            ) {
                Ok(value) => return Ok(value),
                Err(error) if transient(&error) && attempt < MAX_BUSY_RETRIES => {
                    thread::sleep(Duration::from_millis(10 * (1 << attempt.min(5))))
                }
                Err(error) => return Err(error),
            }
        }
        unreachable!()
    }
    #[allow(clippy::too_many_arguments)]
    fn insert_facets_once(
        &self,
        repo: &str,
        path: &str,
        hash: &str,
        summary_fp: &str,
        facet_fp: &str,
        inserts: &[FacetInsert],
        run_id: &str,
        agent: &str,
        limit: usize,
        stale_ids: &[i64],
        expected: &[(i64, String)],
    ) -> Result<usize> {
        let mut conn = self.connect()?;
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let current = {
            let mut s=tx.prepare("SELECT id,dependency_digest FROM file_facets WHERE repo=?1 AND path=?2 AND content_hash=?3 AND summary_fingerprint=?4 AND facet_pipeline_fingerprint=?5 ORDER BY id")?;
            let rows = s
                .query_map(params![repo, path, hash, summary_fp, facet_fp], |r| {
                    Ok((r.get(0)?, r.get(1)?))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            rows
        };
        let stale = stale_ids.iter().copied().collect::<BTreeSet<_>>();
        if !stale
            .iter()
            .all(|id| current.iter().any(|row| row.0 == *id))
            || current
                .iter()
                .filter(|row| !stale.contains(&row.0))
                .cloned()
                .collect::<Vec<_>>()
                != expected
        {
            tx.commit()?;
            return Ok(0);
        }
        if !stale_ids.is_empty() {
            let placeholders = (0..stale_ids.len())
                .map(|_| "?")
                .collect::<Vec<_>>()
                .join(",");
            let sql=format!("DELETE FROM file_facets WHERE repo=? AND path=? AND content_hash=? AND summary_fingerprint=? AND facet_pipeline_fingerprint=? AND id IN ({placeholders})");
            let mut values = vec![
                repo.to_owned().into(),
                path.to_owned().into(),
                hash.to_owned().into(),
                summary_fp.to_owned().into(),
                facet_fp.to_owned().into(),
            ];
            values.extend(stale_ids.iter().copied().map(rusqlite::types::Value::from));
            tx.execute(&sql, params_from_iter(values))?;
        }
        let mut count:usize=tx.query_row("SELECT COUNT(*) FROM file_facets WHERE repo=?1 AND path=?2 AND content_hash=?3 AND summary_fingerprint=?4 AND facet_pipeline_fingerprint=?5",params![repo,path,hash,summary_fp,facet_fp],|r|r.get(0))?;
        let mut seen=tx.prepare("SELECT facet FROM file_facets WHERE repo=?1 AND path=?2 AND content_hash=?3 AND summary_fingerprint=?4 AND facet_pipeline_fingerprint=?5")?.query_map(params![repo,path,hash,summary_fp,facet_fp],|r|r.get::<_,String>(0))?.collect::<rusqlite::Result<BTreeSet<_>>>()?;
        let mut inserted = 0;
        for insert in inserts {
            if count >= limit {
                break;
            }
            if !seen.insert(insert.facet.clone()) {
                continue;
            }
            if tx.execute("INSERT OR IGNORE INTO file_facets(repo,path,content_hash,summary_fingerprint,facet_pipeline_fingerprint,facet,dependency_digest,run_id,agent,created_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",params![repo,path,hash,summary_fp,facet_fp,insert.facet,insert.dependency_digest,run_id,agent,now_millis()])?==0 { continue; }
            let id = tx.last_insert_rowid();
            for d in &insert.dependencies {
                tx.execute("INSERT INTO facet_dependencies(facet_id,ordinal,dependency_repo,dependency_path,dependency_content_hash,workspace_relative_path) VALUES (?1,?2,?3,?4,?5,?6)",params![id,d.ordinal,d.repo,d.path,d.content_hash,d.workspace_relative_path])?;
            }
            count += 1;
            inserted += 1;
        }
        tx.commit()?;
        Ok(inserted)
    }
    #[cfg(test)]
    pub(crate) fn counts(&self) -> Result<(usize, usize)> {
        let c = self.connect()?;
        Ok((
            c.query_row("SELECT COUNT(*) FROM file_summaries", [], |r| r.get(0))?,
            c.query_row("SELECT COUNT(*) FROM file_facets", [], |r| r.get(0))?,
        ))
    }
    #[cfg(test)]
    pub(crate) fn delete_summary_for_test(
        &self,
        repo: &str,
        path: &str,
        hash: &str,
        fp: &str,
    ) -> Result<()> {
        self.connect()?.execute("DELETE FROM file_summaries WHERE repo=?1 AND path=?2 AND content_hash=?3 AND generator_fingerprint=?4",params![repo,path,hash,fp])?;
        Ok(())
    }
}

fn validate_facet_input(deps: &[FacetDependencyRow]) -> Result<()> {
    if deps.is_empty() {
        return Err(FileMemoryError::Task(
            "facet dependency set is empty".into(),
        ));
    }
    let mut identities = BTreeSet::new();
    for (ordinal, row) in deps.iter().enumerate() {
        if row.ordinal != ordinal {
            return Err(FileMemoryError::Task(
                "facet dependency ordinals are not contiguous".into(),
            ));
        }
        if !valid_sha256(&row.content_hash) {
            return Err(FileMemoryError::Task(
                "facet dependency hash is invalid".into(),
            ));
        }
        if !identities.insert((&row.repo, &row.path, &row.workspace_relative_path)) {
            return Err(FileMemoryError::Task(
                "facet dependency identity is duplicated".into(),
            ));
        }
    }
    Ok(())
}
fn create_v6_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch("CREATE TABLE IF NOT EXISTS schema_version(version INTEGER PRIMARY KEY,applied_at INTEGER NOT NULL); CREATE TABLE IF NOT EXISTS file_summaries(repo TEXT NOT NULL,path TEXT NOT NULL,content_hash TEXT NOT NULL,generator_fingerprint TEXT NOT NULL,summary TEXT NOT NULL,model TEXT NOT NULL,created_at INTEGER NOT NULL,PRIMARY KEY(repo,path,content_hash,generator_fingerprint)); CREATE TABLE IF NOT EXISTS file_facets(id INTEGER PRIMARY KEY AUTOINCREMENT,repo TEXT NOT NULL,path TEXT NOT NULL,content_hash TEXT NOT NULL,summary_fingerprint TEXT NOT NULL,facet_pipeline_fingerprint TEXT NOT NULL,facet TEXT NOT NULL,dependency_digest TEXT NOT NULL,run_id TEXT NOT NULL,agent TEXT NOT NULL,created_at INTEGER NOT NULL,UNIQUE(repo,path,content_hash,summary_fingerprint,facet_pipeline_fingerprint,facet,dependency_digest),FOREIGN KEY(repo,path,content_hash,summary_fingerprint) REFERENCES file_summaries(repo,path,content_hash,generator_fingerprint) ON DELETE CASCADE); CREATE TABLE IF NOT EXISTS facet_dependencies(facet_id INTEGER NOT NULL,ordinal INTEGER NOT NULL,dependency_repo TEXT NOT NULL,dependency_path TEXT NOT NULL,dependency_content_hash TEXT NOT NULL,workspace_relative_path TEXT NOT NULL,PRIMARY KEY(facet_id,ordinal),FOREIGN KEY(facet_id) REFERENCES file_facets(id) ON DELETE CASCADE); CREATE INDEX IF NOT EXISTS idx_file_facets_lookup ON file_facets(repo,path,content_hash,summary_fingerprint,facet_pipeline_fingerprint,id); CREATE INDEX IF NOT EXISTS idx_facet_dependencies_facet ON facet_dependencies(facet_id,ordinal);")?;
    Ok(())
}
fn migrate(conn: &mut Connection, rebuild_summaries: bool, preserve_facets: bool) -> Result<()> {
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "foreign_keys", "OFF")?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute_batch(
        "DROP TABLE IF EXISTS facet_claim_spans;
         DROP TABLE IF EXISTS facet_claims;",
    )?;
    if !preserve_facets {
        tx.execute_batch(
            "DROP TABLE IF EXISTS facet_dependencies;
             DROP TABLE IF EXISTS file_facets;",
        )?;
    }
    if rebuild_summaries {
        tx.execute_batch("DROP TABLE IF EXISTS file_summaries;")?;
    }
    create_v6_schema(&tx)?;
    ensure_schema_version(&tx)?;
    tx.commit()?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    Ok(())
}

#[cfg(test)]
fn create_legacy_v5_schema(conn: &Connection) -> Result<()> {
    create_v6_schema(conn)?;
    conn.execute_batch(
        "CREATE TABLE facet_claims(facet_id INTEGER NOT NULL,ordinal INTEGER NOT NULL,claim_text TEXT NOT NULL,PRIMARY KEY(facet_id,ordinal),FOREIGN KEY(facet_id) REFERENCES file_facets(id) ON DELETE CASCADE);
         CREATE TABLE facet_claim_spans(facet_id INTEGER NOT NULL,claim_ordinal INTEGER NOT NULL,ordinal INTEGER NOT NULL,dependency_ordinal INTEGER NOT NULL,start_line INTEGER NOT NULL,end_line INTEGER NOT NULL,quote_sha256 TEXT NOT NULL,PRIMARY KEY(facet_id,claim_ordinal,ordinal),FOREIGN KEY(facet_id,claim_ordinal) REFERENCES facet_claims(facet_id,ordinal) ON DELETE CASCADE);",
    )?;
    Ok(())
}
fn schema_version(conn: &Connection) -> Result<i64> {
    if !table_exists(conn, "schema_version")? {
        return Ok(0);
    }
    conn.query_row(
        "SELECT COALESCE(MAX(version),0) FROM schema_version",
        [],
        |r| r.get(0),
    )
    .map_err(Into::into)
}
fn table_exists(conn: &Connection, table: &str) -> Result<bool> {
    conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",
        [table],
        |r| r.get(0),
    )
    .map_err(Into::into)
}
fn column_exists(conn: &Connection, table: &str, column: &str) -> Result<bool> {
    conn.query_row(
        &format!("SELECT EXISTS(SELECT 1 FROM pragma_table_info('{table}') WHERE name=?1)"),
        [column],
        |r| r.get(0),
    )
    .map_err(Into::into)
}

fn exact_columns(conn: &Connection, table: &str, expected: &[(&str, bool, usize)]) -> Result<bool> {
    if !table_exists(conn, table)? {
        return Ok(false);
    }
    let mut statement = conn.prepare(&format!("PRAGMA table_info('{table}')"))?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(1)?,
                row.get::<_, i64>(3)? != 0,
                row.get::<_, usize>(5)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows.len() == expected.len()
        && expected.iter().all(|(name, not_null, pk)| {
            rows.iter()
                .any(|row| row.0 == *name && row.1 == *not_null && row.2 == *pk)
        }))
}

fn has_foreign_key(
    conn: &Connection,
    table: &str,
    target: &str,
    from: &str,
    to: &str,
) -> Result<bool> {
    let mut statement = conn.prepare(&format!("PRAGMA foreign_key_list('{table}')"))?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows
        .iter()
        .any(|row| row == &(target.into(), from.into(), to.into())))
}
fn known_tables_exist(conn: &Connection) -> Result<bool> {
    for t in [
        "schema_version",
        "file_summaries",
        "file_facets",
        "facet_dependencies",
        "facet_claims",
        "facet_claim_spans",
    ] {
        if table_exists(conn, t)? {
            return Ok(true);
        }
    }
    Ok(false)
}
fn has_v1_shape(conn: &Connection) -> Result<bool> {
    Ok(table_exists(conn, "file_summaries")?
        && !column_exists(conn, "file_summaries", "generator_fingerprint")?)
}
fn has_schema_version_shape(conn: &Connection) -> Result<bool> {
    exact_columns(
        conn,
        "schema_version",
        &[("version", false, 1), ("applied_at", true, 0)],
    )
}

fn has_summary_compatible_shape(conn: &Connection) -> Result<bool> {
    exact_columns(
        conn,
        "file_summaries",
        &[
            ("repo", true, 1),
            ("path", true, 2),
            ("content_hash", true, 3),
            ("generator_fingerprint", true, 4),
            ("summary", true, 0),
            ("model", true, 0),
            ("created_at", true, 0),
        ],
    )
}

fn has_v6_facet_shape(conn: &Connection) -> Result<bool> {
    exact_columns(
        conn,
        "file_facets",
        &[
            ("id", false, 1),
            ("repo", true, 0),
            ("path", true, 0),
            ("content_hash", true, 0),
            ("summary_fingerprint", true, 0),
            ("facet_pipeline_fingerprint", true, 0),
            ("facet", true, 0),
            ("dependency_digest", true, 0),
            ("run_id", true, 0),
            ("agent", true, 0),
            ("created_at", true, 0),
        ],
    )
}

fn has_dependency_shape(conn: &Connection) -> Result<bool> {
    exact_columns(
        conn,
        "facet_dependencies",
        &[
            ("facet_id", true, 1),
            ("ordinal", true, 2),
            ("dependency_repo", true, 0),
            ("dependency_path", true, 0),
            ("dependency_content_hash", true, 0),
            ("workspace_relative_path", true, 0),
        ],
    )
}

fn has_claim_shape(conn: &Connection) -> Result<bool> {
    exact_columns(
        conn,
        "facet_claims",
        &[
            ("facet_id", true, 1),
            ("ordinal", true, 2),
            ("claim_text", true, 0),
        ],
    )
}

fn has_span_shape(conn: &Connection) -> Result<bool> {
    exact_columns(
        conn,
        "facet_claim_spans",
        &[
            ("facet_id", true, 1),
            ("claim_ordinal", true, 2),
            ("ordinal", true, 3),
            ("dependency_ordinal", true, 0),
            ("start_line", true, 0),
            ("end_line", true, 0),
            ("quote_sha256", true, 0),
        ],
    )
}

fn has_v6_shape(conn: &Connection) -> Result<bool> {
    Ok(has_schema_version_shape(conn)?
        && has_summary_compatible_shape(conn)?
        && has_v6_facet_shape(conn)?
        && has_dependency_shape(conn)?
        && !table_exists(conn, "facet_claims")?
        && !table_exists(conn, "facet_claim_spans")?
        && has_foreign_key(conn, "facet_dependencies", "file_facets", "facet_id", "id")?)
}

fn has_v2_facet_shape(conn: &Connection) -> Result<bool> {
    exact_columns(
        conn,
        "file_facets",
        &[
            ("id", false, 1),
            ("repo", true, 0),
            ("path", true, 0),
            ("content_hash", true, 0),
            ("generator_fingerprint", true, 0),
            ("facet", true, 0),
            ("run_id", true, 0),
            ("agent", true, 0),
            ("created_at", true, 0),
        ],
    )
}

fn has_v3_facet_shape(conn: &Connection) -> Result<bool> {
    exact_columns(
        conn,
        "file_facets",
        &[
            ("id", false, 1),
            ("repo", true, 0),
            ("path", true, 0),
            ("content_hash", true, 0),
            ("generator_fingerprint", true, 0),
            ("facet", true, 0),
            ("dependency_digest", true, 0),
            ("run_id", true, 0),
            ("agent", true, 0),
            ("created_at", true, 0),
        ],
    )
}

fn valid_versioned_shape(conn: &Connection, version: i64) -> Result<bool> {
    if !has_schema_version_shape(conn)? {
        return Ok(false);
    }
    if version == 1 {
        return Ok(has_v1_shape(conn)? && table_exists(conn, "file_facets")?);
    }
    if !(2..=6).contains(&version) || !has_summary_compatible_shape(conn)? {
        return Ok(false);
    }
    match version {
        2 => Ok(has_v2_facet_shape(conn)?
            && !table_exists(conn, "facet_dependencies")?
            && !table_exists(conn, "facet_claims")?
            && !table_exists(conn, "facet_claim_spans")?),
        3 => Ok(has_v3_facet_shape(conn)?
            && has_dependency_shape(conn)?
            && !table_exists(conn, "facet_claims")?
            && !table_exists(conn, "facet_claim_spans")?),
        4 | 5 => Ok(has_v6_facet_shape(conn)?
            && has_dependency_shape(conn)?
            && has_claim_shape(conn)?
            && has_span_shape(conn)?
            && has_foreign_key(conn, "facet_dependencies", "file_facets", "facet_id", "id")?
            && has_foreign_key(conn, "facet_claims", "file_facets", "facet_id", "id")?),
        6 => has_v6_shape(conn),
        _ => Ok(false),
    }
}
fn ensure_schema_version(conn: &Connection) -> Result<()> {
    conn.execute("DELETE FROM schema_version", [])?;
    conn.execute(
        "INSERT INTO schema_version(version,applied_at) VALUES (?1,?2)",
        params![SCHEMA_VERSION, now_millis()],
    )?;
    Ok(())
}
fn transient(error: &FileMemoryError) -> bool {
    matches!(error,FileMemoryError::Sqlite(rusqlite::Error::SqliteFailure(inner,_)) if matches!(inner.code,ErrorCode::DatabaseBusy|ErrorCode::DatabaseLocked))
}
fn now_millis() -> i64 {
    chrono::Utc::now().timestamp_millis()
}
