//! SQLite schema 定义
//!
//! 存储 Artifact 元数据和 Run-Artifact 关系

use chrono::Utc;
use serde::{Deserialize, Serialize};

/// Artifact 记录
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArtifactRecord {
    /// UUID
    pub id: String,
    /// 相对于 workspace 的路径
    pub path: String,
    /// 文件名
    pub name: String,
    /// 扩展名
    pub ext: Option<String>,
    /// 所属 Task ID
    pub task_id: Option<String>,
    /// 角色: input/intermediate/output
    pub role: String,
    /// 文件大小（字节）
    pub size: Option<i64>,
    /// 创建时间（毫秒）
    pub created_at: Option<i64>,
    /// 更新时间（毫秒）
    pub updated_at: Option<i64>,
    /// 是否已删除
    pub is_deleted: bool,
}

impl ArtifactRecord {
    /// 创建新的 artifact 记录
    pub fn new(path: String, task_id: Option<String>, role: String) -> Self {
        let name = std::path::Path::new(&path)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| path.clone());

        let ext = std::path::Path::new(&path)
            .extension()
            .map(|e| e.to_string_lossy().to_string());

        Self {
            id: uuid::Uuid::new_v4().to_string(),
            path,
            name,
            ext,
            task_id,
            role,
            size: None,
            created_at: Some(Utc::now().timestamp_millis()),
            updated_at: None,
            is_deleted: false,
        }
    }
}

/// Run 记录
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunRecord {
    /// Run ID
    pub run_id: String,
    /// Task ID
    pub task_id: String,
    /// Agent ID
    pub agent_id: Option<String>,
    /// 状态
    pub status: String,
    /// 开始时间（毫秒）
    pub started_at: Option<i64>,
    /// 结束时间（毫秒）
    pub finished_at: Option<i64>,
    /// 输入 tokens
    pub input_tokens: Option<i64>,
    /// 输出 tokens
    pub output_tokens: Option<i64>,
}

impl RunRecord {
    /// 创建新的 run 记录
    pub fn new(run_id: String, task_id: String) -> Self {
        Self {
            run_id,
            task_id,
            agent_id: None,
            status: "pending".to_string(),
            started_at: None,
            finished_at: None,
            input_tokens: None,
            output_tokens: None,
        }
    }
}

/// Run-File 关系类型
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum RelationType {
    /// 读取
    Read,
    /// 写入
    Write,
    /// 修改
    Modify,
}

impl RelationType {
    pub fn as_str(&self) -> &'static str {
        match self {
            RelationType::Read => "read",
            RelationType::Write => "write",
            RelationType::Modify => "modify",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "read" => Some(RelationType::Read),
            "write" => Some(RelationType::Write),
            "modify" => Some(RelationType::Modify),
            _ => None,
        }
    }
}

/// Run-File 关系记录
/// 记录 Run/Step 对数据（文件/用户输入/工具输出）的操作
/// 完整唯一标识：run_id + data_id（表内 run_id 下 data_id 不重复）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunFileRelation {
    /// Run ID
    pub run_id: String,
    /// Step ID（可选）
    pub step_id: Option<String>,
    /// Task ID（冗余存储，方便按 task 查询）
    pub task_id: String,
    /// 数据标识（最短形式）
    /// - 文件：相对路径，如 "outputs/report.md"
    /// - 用户输入：如 "user_message"
    /// - 工具输出：如 "functions.write_file:0"
    /// - 模型输出：如 "model_2"
    pub data_id: String,
    /// 数据类型：file / user_input / tool_output / tool_call_request / model_output
    pub data_type: String,
    /// 关系类型
    pub relation_type: RelationType,
    /// 创建时间（毫秒）
    pub created_at: i64,
}

impl RunFileRelation {
    /// 创建新的关系记录
    pub fn new(
        run_id: String,
        step_id: Option<String>,
        task_id: String,
        data_id: String,
        data_type: String,
        relation_type: RelationType,
    ) -> Self {
        Self {
            run_id,
            step_id,
            task_id,
            data_id,
            data_type,
            relation_type,
            created_at: Utc::now().timestamp_millis(),
        }
    }
}

/// Artifact 同步状态记录
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArtifactSyncStatus {
    /// 自增 ID
    pub id: i64,
    /// Artifact 路径
    pub artifact_path: String,
    /// 目标知识库 ID
    pub knowledge_id: String,
    /// 远程知识库中的文件 ID
    pub knowledge_file_id: Option<String>,
    /// 本地文件 hash
    pub local_hash: Option<String>,
    /// 远程文件 hash
    pub remote_hash: Option<String>,
    /// 同步时间（毫秒）
    pub synced_at: Option<i64>,
    /// 状态: synced / pending / failed
    pub status: String,
    /// 错误信息
    pub error: Option<String>,
    /// 创建时间（毫秒）
    pub created_at: Option<i64>,
}

impl ArtifactSyncStatus {
    /// 创建新的同步记录
    pub fn new(artifact_path: String, knowledge_id: String) -> Self {
        Self {
            id: 0,
            artifact_path,
            knowledge_id,
            knowledge_file_id: None,
            local_hash: None,
            remote_hash: None,
            synced_at: None,
            status: "pending".to_string(),
            error: None,
            created_at: Some(Utc::now().timestamp_millis()),
        }
    }
}

/// SQLite schema 创建语句
pub const SCHEMA_SQL: &str = "
-- Artifacts 表（用户标记的文件）
CREATE TABLE IF NOT EXISTS artifacts (
    id TEXT PRIMARY KEY,
    path TEXT UNIQUE NOT NULL,
    name TEXT NOT NULL,
    ext TEXT,
    task_id TEXT,
    role TEXT DEFAULT 'output',
    size INTEGER,
    created_at INTEGER,
    updated_at INTEGER,
    is_deleted INTEGER DEFAULT 0
);

-- Runs 表
CREATE TABLE IF NOT EXISTS runs (
    run_id TEXT PRIMARY KEY,
    task_id TEXT NOT NULL,
    agent_id TEXT,
    status TEXT,
    started_at INTEGER,
    finished_at INTEGER,
    input_tokens INTEGER DEFAULT 0,
    output_tokens INTEGER DEFAULT 0
);

-- Run-Data 关系表（Run/Step 对数据的操作）
-- 完整唯一标识：run_id + data_id
-- 数据可以是：文件、用户输入、工具输出、模型输出等
CREATE TABLE IF NOT EXISTS run_file_relations (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    run_id TEXT NOT NULL,
    step_id TEXT,
    task_id TEXT NOT NULL,
    data_id TEXT NOT NULL,
    data_type TEXT NOT NULL,        -- file / user_input / tool_output / tool_call_request / model_output
    relation_type TEXT NOT NULL,    -- read / write / modify
    created_at INTEGER,
    FOREIGN KEY (run_id) REFERENCES runs(run_id)
);

-- Artifact 同步状态表（记录 artifact 同步到知识库的状态）
CREATE TABLE IF NOT EXISTS artifact_sync_status (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    artifact_path TEXT NOT NULL,        -- artifact 的相对路径（与 artifacts.path 对应）
    knowledge_id TEXT NOT NULL,         -- 目标知识库 ID
    knowledge_file_id TEXT,             -- 远程知识库中的文件 ID
    local_hash TEXT,                    -- 本地文件 hash（用于检测变化）
    remote_hash TEXT,                   -- 远程文件 hash（用于检测变化）
    synced_at INTEGER,                  -- 同步时间（毫秒）
    status TEXT DEFAULT 'synced',       -- synced / pending / failed
    error TEXT,                         -- 同步失败时的错误信息
    created_at INTEGER,
    UNIQUE(artifact_path, knowledge_id) -- 同一文件同步到同一知识库只有一条记录
);

-- 索引
CREATE INDEX IF NOT EXISTS idx_artifacts_path ON artifacts(path);
CREATE INDEX IF NOT EXISTS idx_artifacts_task ON artifacts(task_id);
CREATE INDEX IF NOT EXISTS idx_artifacts_name ON artifacts(name);
CREATE INDEX IF NOT EXISTS idx_relations_run ON run_file_relations(run_id);
CREATE INDEX IF NOT EXISTS idx_relations_task ON run_file_relations(task_id);
CREATE INDEX IF NOT EXISTS idx_relations_data ON run_file_relations(data_id);
CREATE INDEX IF NOT EXISTS idx_relations_step ON run_file_relations(step_id);
CREATE INDEX IF NOT EXISTS idx_sync_artifact ON artifact_sync_status(artifact_path);
CREATE INDEX IF NOT EXISTS idx_sync_knowledge ON artifact_sync_status(knowledge_id);

-- Schema 版本表
CREATE TABLE IF NOT EXISTS schema_version (
    version INTEGER PRIMARY KEY,
    applied_at INTEGER
);

-- 插入初始版本
INSERT OR IGNORE INTO schema_version (version, applied_at) VALUES (1, strftime('%s', 'now') * 1000);

-- 版本2迁移：添加 token 字段到 runs 表
INSERT OR IGNORE INTO schema_version (version, applied_at) VALUES (2, strftime('%s', 'now') * 1000);

-- 版本3迁移：添加 artifact_sync_status 表
INSERT OR IGNORE INTO schema_version (version, applied_at) VALUES (3, strftime('%s', 'now') * 1000);
";

/// 数据库迁移语句（按版本号执行）
pub const MIGRATION_SQL: &str = "
-- 迁移到版本2：为已存在的 runs 表添加 token 字段
-- SQLite 的 ALTER TABLE 不支持 IF NOT EXISTS，需要手动检查
-- 这里用 SELECT 尝试读取列，失败则添加（由代码处理）
";