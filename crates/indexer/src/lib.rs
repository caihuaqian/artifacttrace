//! ArtifactTrace Indexer - Artifact 索引与搜索
//!
//! 从 trace.jsonl 提取 artifact 信息，存储到 SQLite 中，
//! 支持跨 workspace 的 artifact 浏览、搜索、筛选和追溯。

use std::sync::{Arc, Mutex};

pub mod schema;
pub mod scanner;
pub mod trace_parser;
pub mod store;
pub mod error;

pub use schema::{ArtifactRecord, RunRecord, RunFileRelation, RelationType, ArtifactSyncStatus};
pub use scanner::WorkspaceScanner;
pub use store::ArtifactStore;
pub use error::IndexerError;

/// 索引器主入口
pub struct Indexer {
    store: Arc<Mutex<ArtifactStore>>,
    scanner: WorkspaceScanner,
}

impl Indexer {
    /// 创建新的索引器
    pub fn new(workspace_root: std::path::PathBuf) -> Result<Self, IndexerError> {
        tracing::debug!("Indexer::new: workspace_root={:?}", workspace_root);

        // 检查 workspace_root 是否是目录
        if workspace_root.exists() && !workspace_root.is_dir() {
            tracing::error!("workspace_root {:?} is not a directory!", workspace_root);
            return Err(IndexerError::InvalidTraceFile(format!(
                "workspace_root {:?} is not a directory", workspace_root
            )));
        }

        let store = ArtifactStore::get_or_create(&workspace_root)?;
        let scanner = WorkspaceScanner::new(workspace_root);
        Ok(Self { store, scanner })
    }

    /// 执行完整索引（扫描所有 trace.jsonl）
    pub async fn full_index(&self) -> Result<IndexResult, IndexerError> {
        tracing::debug!("Indexer::full_index: starting scan...");

        let scan_result = self.scanner.scan_all()?;
        let mut stats = IndexStats::default();

        tracing::debug!(
            "Scan completed: {} runs, {} relations",
            scan_result.runs.len(),
            scan_result.relations.len()
        );

        let store = self.store.lock().unwrap();

        // Insert runs
        for run_info in &scan_result.runs {
            tracing::debug!("Inserting run: run_id={}, task_id={}", run_info.run_id, run_info.task_id);
            store.insert_run(run_info)?;
            stats.runs_count += 1;
        }

        // Note: artifacts 表只存储用户手动 mark 的文件，不再自动创建

        // Insert relations
        for relation in &scan_result.relations {
            tracing::debug!(
                "Inserting relation: run_id={}, step_id={:?}, task_id={}, data_id={}, data_type={}, type={:?}",
                relation.run_id,
                relation.step_id,
                relation.task_id,
                relation.data_id,
                relation.data_type,
                relation.relation_type
            );
            store.insert_relation(&relation)?;
            stats.relations_count += 1;
        }

        tracing::debug!("Index completed: {:?}", stats);

        Ok(IndexResult {
            stats,
            duration_ms: scan_result.duration_ms,
        })
    }

    /// 获取 ArtifactStore
    pub fn store(&self) -> Arc<Mutex<ArtifactStore>> {
        self.store.clone()
    }

    /// 检查索引是否存在
    pub fn is_indexed(&self) -> bool {
        self.store.lock().unwrap().exists()
    }
}

/// 索引结果
#[derive(Debug, Clone)]
pub struct IndexResult {
    pub stats: IndexStats,
    pub duration_ms: u64,
}

/// 索引统计
#[derive(Debug, Clone, Default)]
pub struct IndexStats {
    pub runs_count: usize,
    pub artifacts_count: usize,
    pub relations_count: usize,
}