//! SQLite Artifact Store module.
//!
//! Uses singleton pattern to avoid repeated database connections.

mod artifact;
mod run;
mod relation;
mod query;

use rusqlite::{Connection, OptionalExtension, params};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use crate::error::{IndexerError, Result};
use crate::schema::SCHEMA_SQL;

/// Global ArtifactStore singleton
static GLOBAL_STORE: Mutex<Option<Arc<Mutex<ArtifactStore>>>> = Mutex::new(None);

/// Artifact Storage Index
///
/// Uses singleton pattern to avoid repeated database connections
#[derive(Debug)]
pub struct ArtifactStore {
    db_path: PathBuf,
    conn: Mutex<Connection>,
}

impl ArtifactStore {
    /// Get or create global singleton
    ///
    /// Created on first call, returned on subsequent calls
    pub fn get_or_create(workspace_root: &PathBuf) -> Result<Arc<Mutex<Self>>> {
        let db_path = workspace_root.join(".at").join("state.db");

        let mut guard = GLOBAL_STORE.lock().map_err(|_| IndexerError::LockError)?;
        if let Some(store) = guard.as_ref() {
            return Ok(store.clone());
        }

        tracing::info!("ArtifactStore: initializing for workspace {:?}", workspace_root);
        let store = Self::create_internal(&db_path)?;
        let arc = Arc::new(Mutex::new(store));
        *guard = Some(arc.clone());
        Ok(arc)
    }

    /// Create ArtifactStore instance (internal method)
    fn create_internal(db_path: &PathBuf) -> Result<Self> {
        // Ensure .at directory exists
        if let Some(parent) = db_path.parent() {
            if parent.exists() && !parent.is_dir() {
                return Err(IndexerError::InvalidTraceFile(format!(
                    "Path {:?} exists but is not a directory", parent
                )));
            }
            std::fs::create_dir_all(parent).map_err(IndexerError::Io)?;
        }

        // Open database and initialize schema
        let conn = Connection::open(db_path).map_err(IndexerError::Sqlite)?;
        conn.execute_batch(SCHEMA_SQL).map_err(IndexerError::Sqlite)?;
        conn.pragma_update(None, "journal_mode", &"WAL").ok(); // Enable WAL mode for performance

        // Migration: check and add token fields (version1 -> version2)
        Self::migrate_v2(&conn)?;

        tracing::info!("ArtifactStore: database opened at {:?}", db_path);
        Ok(Self {
            db_path: db_path.clone(),
            conn: Mutex::new(conn),
        })
    }

    /// Migrate to version2: add token fields
    fn migrate_v2(conn: &Connection) -> Result<()> {
        // Check schema_version for version2
        let version: i64 = conn
            .query_row(
                "SELECT COALESCE(MAX(version), 0) FROM schema_version",
                [],
                |row| row.get(0),
            )
            .unwrap_or(1);

        if version >= 2 {
            tracing::debug!("Schema already at version 2, skipping migration");
            return Ok(());
        }

        // Check if input_tokens column exists
        let has_input_tokens: bool = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('runs') WHERE name='input_tokens'",
                [],
                |row| row.get::<_, i64>(0),
            )
            .unwrap_or(0) > 0;

        if !has_input_tokens {
            tracing::info!("Migrating schema to version 2: adding token columns to runs table");
            conn.execute("ALTER TABLE runs ADD COLUMN input_tokens INTEGER DEFAULT 0", [])
                .map_err(IndexerError::Sqlite)?;
            conn.execute("ALTER TABLE runs ADD COLUMN output_tokens INTEGER DEFAULT 0", [])
                .map_err(IndexerError::Sqlite)?;
        }

        // Mark version2 as applied
        conn.execute(
            "INSERT OR REPLACE INTO schema_version (version, applied_at) VALUES (2, strftime('%s', 'now') * 1000)",
            [],
        )
        .map_err(IndexerError::Sqlite)?;

        tracing::info!("Schema migration to version 2 completed");
        Ok(())
    }

    /// Create new database connection (for batch operations)
    pub fn new_connection(&self) -> Result<Connection> {
        Ok(Connection::open(&self.db_path)?)
    }

    /// Check if database exists
    pub fn exists(&self) -> bool {
        self.db_path.exists()
    }

    /// Get database path
    pub fn path(&self) -> &PathBuf {
        &self.db_path
    }

    /// Get connection lock
    fn get_conn(&self) -> Result<std::sync::MutexGuard<Connection>> {
        self.conn.lock().map_err(|_| IndexerError::LockError)
    }

    /// Clear all data (for re-indexing)
    pub fn clear_all(&self) -> Result<()> {
        let conn = self.get_conn()?;
        conn.execute("DELETE FROM run_file_relations", [])?;
        conn.execute("DELETE FROM artifacts", [])?;
        conn.execute("DELETE FROM runs", [])?;
        Ok(())
    }
}

// Re-export methods from sub-modules
impl ArtifactStore {
    // Artifact operations (from artifact.rs)
    pub fn insert_artifact(&self, artifact: &crate::schema::ArtifactRecord) -> Result<()> {
        artifact::insert_artifact(self, artifact)
    }

    pub fn insert_artifacts_batch(&self, artifacts: &[crate::schema::ArtifactRecord]) -> Result<()> {
        artifact::insert_artifacts_batch(self, artifacts)
    }

    pub fn get_artifact_by_id(&self, id: &str) -> Result<Option<crate::schema::ArtifactRecord>> {
        artifact::get_artifact_by_id(self, id)
    }

    pub fn get_artifact_by_path(&self, path: &str) -> Result<Option<crate::schema::ArtifactRecord>> {
        artifact::get_artifact_by_path(self, path)
    }

    // Run operations (from run.rs)
    pub fn insert_run(&self, run: &crate::schema::RunRecord) -> Result<()> {
        run::insert_run(self, run)
    }

    pub fn update_run_tokens(&self, run_id: &str, input_tokens: i64, output_tokens: i64) -> Result<()> {
        run::update_run_tokens(self, run_id, input_tokens, output_tokens)
    }

    pub fn get_run_by_id(&self, run_id: &str) -> Result<Option<crate::schema::RunRecord>> {
        run::get_run_by_id(self, run_id)
    }

    pub fn get_runs_by_task_id(&self, task_id: &str) -> Result<Vec<crate::schema::RunRecord>> {
        run::get_runs_by_task_id(self, task_id)
    }

    pub fn get_run_predecessor(&self, run_id: &str) -> Result<Option<crate::schema::RunRecord>> {
        run::get_run_predecessor(self, run_id)
    }

    pub fn get_run_successor(&self, run_id: &str) -> Result<Option<crate::schema::RunRecord>> {
        run::get_run_successor(self, run_id)
    }

    pub fn get_task_token_stats(&self, task_id: &str) -> Result<(i64, i64)> {
        run::get_task_token_stats(self, task_id)
    }

    pub fn get_agent_token_stats(&self, task_id: &str, agent_id: &str) -> Result<(i64, i64)> {
        run::get_agent_token_stats(self, task_id, agent_id)
    }

    // Relation operations (from relation.rs)
    pub fn insert_relation(&self, relation: &crate::schema::RunFileRelation) -> Result<()> {
        relation::insert_relation(self, relation)
    }

    pub fn insert_relations_batch(&self, relations: &[crate::schema::RunFileRelation]) -> Result<()> {
        relation::insert_relations_batch(self, relations)
    }

    pub fn get_produced_by_runs(&self, data_id: &str) -> Result<Vec<crate::schema::RunRecord>> {
        relation::get_produced_by_runs(self, data_id)
    }

    pub fn get_used_by_runs(&self, data_id: &str) -> Result<Vec<crate::schema::RunRecord>> {
        relation::get_used_by_runs(self, data_id)
    }

    pub fn get_relations_by_data_id(&self, data_id: &str, task_id: Option<&str>) -> Result<Vec<crate::schema::RunFileRelation>> {
        relation::get_relations_by_data_id(self, data_id, task_id)
    }

    pub fn get_relations_by_run_id(&self, run_id: &str) -> Result<Vec<crate::schema::RunFileRelation>> {
        relation::get_relations_by_run_id(self, run_id)
    }

    // Query operations (from query.rs)
    pub fn list_artifacts(
        &self,
        task_id: Option<&str>,
        ext: Option<&str>,
        role: Option<&str>,
        search: Option<&str>,
        offset: usize,
        limit: usize,
    ) -> Result<Vec<crate::schema::ArtifactRecord>> {
        query::list_artifacts(self, task_id, ext, role, search, offset, limit)
    }

    pub fn count_artifacts(
        &self,
        task_id: Option<&str>,
        ext: Option<&str>,
        role: Option<&str>,
        search: Option<&str>,
    ) -> Result<usize> {
        query::count_artifacts(self, task_id, ext, role, search)
    }

    pub fn list_task_ids(&self) -> Result<Vec<String>> {
        query::list_task_ids(self)
    }

    pub fn list_extensions(&self) -> Result<Vec<String>> {
        query::list_extensions(self)
    }

    pub fn list_roles(&self) -> Result<Vec<String>> {
        query::list_roles(self)
    }

    // Mark/Unmark operations (from artifact.rs)
    pub fn mark_artifact(&self, task_id: &str, path: &str) -> Result<()> {
        artifact::mark_artifact(self, task_id, path)
    }

    pub fn unmark_artifact(&self, task_id: &str, path: &str) -> Result<()> {
        artifact::unmark_artifact(self, task_id, path)
    }

    pub fn list_marked_artifacts(&self, task_id: &str) -> Result<Vec<crate::schema::ArtifactRecord>> {
        artifact::list_marked_artifacts(self, task_id)
    }

    pub fn is_marked_artifact(&self, task_id: &str, path: &str) -> Result<bool> {
        artifact::is_marked_artifact(self, task_id, path)
    }
}