//! SQLite 存储操作
//!
//! 使用全局单例模式，避免重复打开数据库

use rusqlite::{Connection, OptionalExtension, params};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use crate::error::{IndexerError, Result};
use crate::schema::{ArtifactRecord, RunRecord, RunFileRelation, RelationType, SCHEMA_SQL};

/// 全局 ArtifactStore 单例
static GLOBAL_STORE: Mutex<Option<Arc<Mutex<ArtifactStore>>>> = Mutex::new(None);

/// Artifact 存储索引
///
/// 使用全局单例模式，避免重复打开数据库连接
#[derive(Debug)]
pub struct ArtifactStore {
    db_path: PathBuf,
    conn: Mutex<Connection>,
}

impl ArtifactStore {
    /// 获取全局单例
    ///
    /// 第一次调用时创建，后续调用直接返回已创建的实例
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

    /// 创建 ArtifactStore 实例（内部方法）
    fn create_internal(db_path: &PathBuf) -> Result<Self> {
        // 确保 .at 目录存在
        if let Some(parent) = db_path.parent() {
            if parent.exists() && !parent.is_dir() {
                return Err(IndexerError::InvalidTraceFile(format!(
                    "Path {:?} exists but is not a directory", parent
                )));
            }
            std::fs::create_dir_all(parent).map_err(IndexerError::Io)?;
        }

        // 打开数据库并初始化 schema
        let conn = Connection::open(db_path).map_err(IndexerError::Sqlite)?;
        conn.execute_batch(SCHEMA_SQL).map_err(IndexerError::Sqlite)?;
        conn.pragma_update(None, "journal_mode", &"WAL").ok(); // 启用 WAL 模式提升性能

        // 迁移：检查并添加 token 字段（版本1 -> 版本2）
        Self::migrate_v2(&conn)?;

        tracing::info!("ArtifactStore: database opened at {:?}", db_path);
        Ok(Self {
            db_path: db_path.clone(),
            conn: Mutex::new(conn),
        })
    }

    /// 迁移到版本2：添加 token 字段
    fn migrate_v2(conn: &Connection) -> Result<()> {
        // 检查 schema_version 是否已有版本2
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

        // 检查 input_tokens 列是否存在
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

        // 标记版本2已应用
        conn.execute(
            "INSERT OR REPLACE INTO schema_version (version, applied_at) VALUES (2, strftime('%s', 'now') * 1000)",
            [],
        )
        .map_err(IndexerError::Sqlite)?;

        tracing::info!("Schema migration to version 2 completed");
        Ok(())
    }

    /// 创建新的数据库连接（用于批量操作）
    pub fn new_connection(&self) -> Result<Connection> {
        Ok(Connection::open(&self.db_path)?)
    }

    /// 检查数据库是否存在
    pub fn exists(&self) -> bool {
        self.db_path.exists()
    }

    /// 获取数据库路径
    pub fn path(&self) -> &PathBuf {
        &self.db_path
    }

    /// 插入 Artifact 记录
    pub fn insert_artifact(&self, artifact: &ArtifactRecord) -> Result<()> {
        let conn = self.conn.lock().map_err(|_| IndexerError::LockError)?;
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

    /// 批量插入 Artifact 记录
    pub fn insert_artifacts_batch(&self, artifacts: &[ArtifactRecord]) -> Result<()> {
        let mut conn = self.conn.lock().map_err(|_| IndexerError::LockError)?;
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

    /// 插入 Run 记录
    pub fn insert_run(&self, run: &RunRecord) -> Result<()> {
        let conn = self.conn.lock().map_err(|_| IndexerError::LockError)?;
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

    /// 更新 Run 的 token 统计
    pub fn update_run_tokens(&self, run_id: &str, input_tokens: i64, output_tokens: i64) -> Result<()> {
        let conn = self.conn.lock().map_err(|_| IndexerError::LockError)?;
        conn.execute(
            "UPDATE runs SET input_tokens = ?1, output_tokens = ?2 WHERE run_id = ?3",
            params![input_tokens, output_tokens, run_id],
        )?;
        Ok(())
    }

    /// 获取 Task 的 token 统计
    pub fn get_task_token_stats(&self, task_id: &str) -> Result<(i64, i64)> {
        let conn = self.conn.lock().map_err(|_| IndexerError::LockError)?;

        let result = conn.query_row(
            "SELECT COALESCE(SUM(input_tokens), 0), COALESCE(SUM(output_tokens), 0) FROM runs WHERE task_id = ?",
            params![task_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        ).optional()?;

        Ok(result.unwrap_or((0, 0)))
    }

    /// 获取 Task 下某个 Agent 的 token 统计
    pub fn get_agent_token_stats(&self, task_id: &str, agent_id: &str) -> Result<(i64, i64)> {
        let conn = self.conn.lock().map_err(|_| IndexerError::LockError)?;

        let result = conn.query_row(
            "SELECT COALESCE(SUM(input_tokens), 0), COALESCE(SUM(output_tokens), 0) FROM runs WHERE task_id = ? AND agent_id = ?",
            params![task_id, agent_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        ).optional()?;

        Ok(result.unwrap_or((0, 0)))
    }

    /// 根据 ID 获取 Run 记录
    pub fn get_run_by_id(&self, run_id: &str) -> Result<Option<RunRecord>> {
        let conn = self.conn.lock().map_err(|_| IndexerError::LockError)?;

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

    /// 获取 Task 下所有 Run（按时间排序）
    pub fn get_runs_by_task_id(&self, task_id: &str) -> Result<Vec<RunRecord>> {
        let conn = self.conn.lock().map_err(|_| IndexerError::LockError)?;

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

    /// 获取 Run 的前驱 Run（同 Task 下时间上紧邻的前一个 Run）
    /// History 关系：predecessor 是当前 Run 的 History Summary 来源
    pub fn get_run_predecessor(&self, run_id: &str) -> Result<Option<RunRecord>> {
        // 先获取当前 Run 信息，如果不存在则返回 None
        let current_run = match self.get_run_by_id(run_id)? {
            Some(run) => run,
            None => return Ok(None),
        };

        let conn = self.conn.lock().map_err(|_| IndexerError::LockError)?;

        // 查找同 Task 下 started_at 小于当前 Run 的最大值（即紧邻的前一个）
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

    /// 获取 Run 的后继 Run（同 Task 下时间上紧邻的后一个 Run）
    /// History 关系：successor 是使用当前 Run 的 History Summary 的下一个 Run
    pub fn get_run_successor(&self, run_id: &str) -> Result<Option<RunRecord>> {
        // 先获取当前 Run 信息，如果不存在则返回 None
        let current_run = match self.get_run_by_id(run_id)? {
            Some(run) => run,
            None => return Ok(None),
        };

        let conn = self.conn.lock().map_err(|_| IndexerError::LockError)?;

        // 查找同 Task 下 started_at 大于当前 Run 的最小值（即紧邻的后一个）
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

    /// 插入关系记录
    pub fn insert_relation(&self, relation: &RunFileRelation) -> Result<()> {
        let conn = self.conn.lock().map_err(|_| IndexerError::LockError)?;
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

    /// 批量插入关系记录
    pub fn insert_relations_batch(&self, relations: &[RunFileRelation]) -> Result<()> {
        let mut conn = self.conn.lock().map_err(|_| IndexerError::LockError)?;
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

    /// 查询 Artifact 列表（分页、筛选）
    pub fn list_artifacts(
        &self,
        task_id: Option<&str>,
        ext: Option<&str>,
        role: Option<&str>,
        search: Option<&str>,
        offset: usize,
        limit: usize,
    ) -> Result<Vec<ArtifactRecord>> {
        let conn = self.conn.lock().map_err(|_| IndexerError::LockError)?;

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

    /// 统计 Artifact 数量
    pub fn count_artifacts(
        &self,
        task_id: Option<&str>,
        ext: Option<&str>,
        role: Option<&str>,
        search: Option<&str>,
    ) -> Result<usize> {
        let conn = self.conn.lock().map_err(|_| IndexerError::LockError)?;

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

    /// 根据 ID 获取 Artifact
    pub fn get_artifact_by_id(&self, id: &str) -> Result<Option<ArtifactRecord>> {
        let conn = self.conn.lock().map_err(|_| IndexerError::LockError)?;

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

    /// 根据路径获取 Artifact
    pub fn get_artifact_by_path(&self, path: &str) -> Result<Option<ArtifactRecord>> {
        let conn = self.conn.lock().map_err(|_| IndexerError::LockError)?;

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

    /// 获取文件的上游关系（哪些 Run/Step 创建/修改了这个文件）
    pub fn get_produced_by_runs(&self, data_id: &str) -> Result<Vec<RunRecord>> {
        let conn = self.conn.lock().map_err(|_| IndexerError::LockError)?;

        tracing::debug!("get_produced_by_runs: data_id={}", data_id);

        let mut stmt = conn.prepare(
            "SELECT r.run_id, r.task_id, r.agent_id, r.status, r.started_at, r.finished_at, r.input_tokens, r.output_tokens
             FROM runs r
             JOIN run_file_relations rel ON r.run_id = rel.run_id
             WHERE rel.data_id = ? AND rel.relation_type IN ('write', 'modify')"
        )?;

        let runs = stmt
            .query_map(params![data_id], |row| {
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

        tracing::debug!("get_produced_by_runs: found {} runs", runs.len());
        Ok(runs)
    }

    /// 获取文件的下游关系（哪些 Run/Step 读取了这个数据）
    pub fn get_used_by_runs(&self, data_id: &str) -> Result<Vec<RunRecord>> {
        let conn = self.conn.lock().map_err(|_| IndexerError::LockError)?;

        tracing::debug!("get_used_by_runs: data_id={}", data_id);

        let mut stmt = conn.prepare(
            "SELECT r.run_id, r.task_id, r.agent_id, r.status, r.started_at, r.finished_at, r.input_tokens, r.output_tokens
             FROM runs r
             JOIN run_file_relations rel ON r.run_id = rel.run_id
             WHERE rel.data_id = ? AND rel.relation_type = 'read'"
        )?;

        let runs = stmt
            .query_map(params![data_id], |row| {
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

        tracing::debug!("get_used_by_runs: found {} runs", runs.len());
        Ok(runs)
    }

    /// 获取数据的所有关系记录（包含完整的 step_id, data_type 等信息）
    pub fn get_relations_by_data_id(&self, data_id: &str, task_id: Option<&str>) -> Result<Vec<RunFileRelation>> {
        let conn = self.conn.lock().map_err(|_| IndexerError::LockError)?;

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
            .query_map(params_refs.as_slice(), |row| {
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
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        tracing::debug!("get_relations_by_data_id: found {} relations", relations.len());
        Ok(relations)
    }

    /// 获取 Run 的所有关系记录
    pub fn get_relations_by_run_id(&self, run_id: &str) -> Result<Vec<RunFileRelation>> {
        let conn = self.conn.lock().map_err(|_| IndexerError::LockError)?;

        tracing::debug!("get_relations_by_run_id: run_id={}", run_id);

        let mut stmt = conn.prepare(
            "SELECT run_id, step_id, task_id, data_id, data_type, relation_type, created_at
             FROM run_file_relations
             WHERE run_id = ?
             ORDER BY created_at ASC"
        )?;

        let relations = stmt
            .query_map(params![run_id], |row| {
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
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        tracing::debug!("get_relations_by_run_id: found {} relations", relations.len());
        Ok(relations)
    }

    /// 获取所有 Task ID 列表
    pub fn list_task_ids(&self) -> Result<Vec<String>> {
        let conn = self.conn.lock().map_err(|_| IndexerError::LockError)?;

        let mut stmt = conn.prepare(
            "SELECT DISTINCT task_id FROM artifacts WHERE task_id IS NOT NULL ORDER BY task_id"
        )?;

        let task_ids = stmt
            .query_map([], |row| row.get(0))?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        Ok(task_ids)
    }

    /// 获取所有扩展名列表
    pub fn list_extensions(&self) -> Result<Vec<String>> {
        let conn = self.conn.lock().map_err(|_| IndexerError::LockError)?;

        let mut stmt = conn.prepare(
            "SELECT DISTINCT ext FROM artifacts WHERE ext IS NOT NULL ORDER BY ext"
        )?;

        let exts = stmt
            .query_map([], |row| row.get(0))?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        Ok(exts)
    }

    /// 获取所有角色列表
    pub fn list_roles(&self) -> Result<Vec<String>> {
        let conn = self.conn.lock().map_err(|_| IndexerError::LockError)?;

        let mut stmt = conn.prepare(
            "SELECT DISTINCT role FROM artifacts ORDER BY role"
        )?;

        let roles = stmt
            .query_map([], |row| row.get(0))?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        Ok(roles)
    }

    /// 清空所有数据（用于重建索引）
    pub fn clear_all(&self) -> Result<()> {
        let conn = self.conn.lock().map_err(|_| IndexerError::LockError)?;
        conn.execute("DELETE FROM run_file_relations", [])?;
        conn.execute("DELETE FROM artifacts", [])?;
        conn.execute("DELETE FROM runs", [])?;
        Ok(())
    }

    // ========================================================================
    // Mark/Unmark artifact (用户手动标记)
    // ========================================================================

    /// 标记文件为 artifact（用户手动标记）
    pub fn mark_artifact(&self, task_id: &str, path: &str) -> Result<()> {
        let conn = self.conn.lock().map_err(|_| IndexerError::LockError)?;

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

    /// 取消标记 artifact
    pub fn unmark_artifact(&self, task_id: &str, path: &str) -> Result<()> {
        let conn = self.conn.lock().map_err(|_| IndexerError::LockError)?;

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

    /// 列出指定 task 的手动标记 artifacts
    pub fn list_marked_artifacts(&self, task_id: &str) -> Result<Vec<ArtifactRecord>> {
        let conn = self.conn.lock().map_err(|_| IndexerError::LockError)?;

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

    /// 检查指定路径是否被标记为 artifact
    pub fn is_marked_artifact(&self, task_id: &str, path: &str) -> Result<bool> {
        let conn = self.conn.lock().map_err(|_| IndexerError::LockError)?;

        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM artifacts
             WHERE task_id = ? AND path = ? AND role = 'marked' AND is_deleted = 0",
            params![task_id, path],
            |row: &rusqlite::Row| row.get(0),
        )?;

        Ok(count > 0)
    }
}