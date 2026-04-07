//! Artifact related method implementations
//!
//! 所有 artifact 操作都使用 SQLite 存储：
//! - artifacts.list/mark/unmark: per-task 的用户标记操作
//! - artifacts.global_list/search/get/trace/reindex: cross-workspace 的查询操作

use crate::ws::message::*;
use crate::config::get_workspace_root;
use artifacttrace_indexer::{ArtifactStore, Indexer};
use std::sync::{Arc, Mutex};
use tokio::sync::RwLock;
use once_cell::sync::Lazy;

/// Index status
static INDEX_STATUS: Lazy<Arc<RwLock<IndexStatus>>> =
    Lazy::new(|| Arc::new(RwLock::new(IndexStatus::NotIndexed)));

#[derive(Debug, Clone, PartialEq)]
enum IndexStatus {
    NotIndexed,
    Indexing,
    Indexed,
    Error(String),
}

/// Handle artifacts.* methods
pub async fn handle_artifacts(msg: &ClientMessage) -> ServerMessage {
    match msg.msg_type.as_str() {
        // 原有的 per-task 方法
        MSG_ARTIFACTS_LIST => handle_artifacts_list(msg).await,
        MSG_ARTIFACTS_MARK => handle_artifacts_mark(msg).await,
        MSG_ARTIFACTS_UNMARK => handle_artifacts_unmark(msg).await,

        // 新增的 cross-workspace 方法
        MSG_ARTIFACTS_GLOBAL_LIST => handle_artifacts_global_list(msg).await,
        MSG_ARTIFACTS_SEARCH => handle_artifacts_search(msg).await,
        MSG_ARTIFACTS_GET => handle_artifacts_get(msg).await,
        MSG_ARTIFACTS_TRACE => handle_artifacts_trace(msg).await,
        MSG_ARTIFACTS_REINDEX => handle_artifacts_reindex(msg).await,
        MSG_ARTIFACTS_FILTERS => handle_artifacts_filters(msg).await,

        // 调试/手动初始化接口
        MSG_ARTIFACTS_INIT_INDEX => handle_artifacts_init_index(msg).await,
        MSG_ARTIFACTS_INDEX_STATUS => handle_artifacts_index_status(msg).await,

        _ => ServerMessage::error_str(&msg.msg_type, msg.id.clone(), ErrorCode::MethodNotFound.as_str(), "Unknown artifact method"),
    }
}

/// 获取全局 ArtifactStore 单例
fn get_store() -> Result<Arc<Mutex<ArtifactStore>>, String> {
    let workspace_root = get_workspace_root();
    ArtifactStore::get_or_create(&workspace_root)
        .map_err(|e| format!("Failed to get artifact store: {}", e))
}

/// 获取 store 并检查是否需要首次索引
async fn get_or_init_store() -> Result<Arc<Mutex<ArtifactStore>>, String> {
    // Check index status
    let status = INDEX_STATUS.read().await.clone();
    if status == IndexStatus::Indexing {
        return Err("Index is being built, please wait".to_string());
    }

    let store = get_store()?;

    // Check if we need to run first-time index
    if status == IndexStatus::NotIndexed {
        let store_guard = store.lock().unwrap();
        let has_data = store_guard.count_artifacts(None, None, None, None).unwrap_or(0) > 0;
        drop(store_guard);

        if !has_data {
            tracing::info!("Database is empty, running first-time index...");

            // Set indexing status
            let mut status_guard = INDEX_STATUS.write().await;
            *status_guard = IndexStatus::Indexing;
            drop(status_guard);

            // Run index
            let workspace_root = get_workspace_root();
            let indexer = Indexer::new(workspace_root.clone())
                .map_err(|e| format!("Failed to create indexer: {}", e))?;

            let result = indexer.full_index().await
                .map_err(|e| format!("Failed to run index: {}", e))?;

            tracing::info!("First-time index completed: {:?}", result);

            // Set indexed status
            let mut status = INDEX_STATUS.write().await;
            *status = IndexStatus::Indexed;
        } else {
            tracing::info!("Database already has data, skipping index");
            let mut status = INDEX_STATUS.write().await;
            *status = IndexStatus::Indexed;
        }
    }

    Ok(store)
}

// ============================================================================
// per-task 的用户标记方法 (使用 SQLite)
// ============================================================================

/// artifacts.list - list all marked artifacts for a task
async fn handle_artifacts_list(msg: &ClientMessage) -> ServerMessage {
    let params: Result<ArtifactsListParams, _> = msg.parse_payload();

    match params {
        Ok(p) => {
            match get_or_init_store().await {
                Ok(store_arc) => {
                    let store = store_arc.lock().unwrap();
                    match store.list_marked_artifacts(&p.task_id) {
                        Ok(artifacts) => {
                            let paths: Vec<String> = artifacts.iter().map(|a| a.path.clone()).collect();
                            ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                                "artifacts": paths
                            }))
                        }
                        Err(e) => ServerMessage::error_str(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError.as_str(), &e.to_string()),
                    }
                }
                Err(e) => ServerMessage::error_str(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError.as_str(), &e),
            }
        }
        Err(_) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid parameters. Required: task_id"),
    }
}

/// artifacts.mark - mark a file as artifact
async fn handle_artifacts_mark(msg: &ClientMessage) -> ServerMessage {
    let params: Result<ArtifactsMarkParams, _> = msg.parse_payload();

    match params {
        Ok(p) => {
            // 验证 task 是否存在
            let workspace_root = get_workspace_root();
            let task_dir = workspace_root.join("tasks").join(&p.task_id);
            if !task_dir.exists() || !task_dir.is_dir() {
                return ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::TaskNotFound, &format!("Task {} not found", p.task_id));
            }

            match get_or_init_store().await {
                Ok(store_arc) => {
                    let store = store_arc.lock().unwrap();
                    match store.mark_artifact(&p.task_id, &p.path) {
                        Ok(_) => ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                            "marked": true,
                            "path": p.path
                        })),
                        Err(e) => ServerMessage::error_str(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError.as_str(), &e.to_string()),
                    }
                }
                Err(e) => ServerMessage::error_str(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError.as_str(), &e),
            }
        }
        Err(_) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid parameters. Required: task_id, path"),
    }
}

/// artifacts.unmark - unmark a file as artifact
async fn handle_artifacts_unmark(msg: &ClientMessage) -> ServerMessage {
    let params: Result<ArtifactsUnmarkParams, _> = msg.parse_payload();

    match params {
        Ok(p) => {
            match get_or_init_store().await {
                Ok(store_arc) => {
                    let store = store_arc.lock().unwrap();
                    match store.unmark_artifact(&p.task_id, &p.path) {
                        Ok(_) => ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                            "unmarked": true,
                            "path": p.path
                        })),
                        Err(e) => ServerMessage::error_str(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError.as_str(), &e.to_string()),
                    }
                }
                Err(e) => ServerMessage::error_str(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError.as_str(), &e),
            }
        }
        Err(_) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid parameters. Required: task_id, path"),
    }
}

// ============================================================================
// 新增的 cross-workspace 方法
// ============================================================================

/// artifacts.global_list - list artifacts across workspace with filtering
async fn handle_artifacts_global_list(msg: &ClientMessage) -> ServerMessage {
    let params: Result<ArtifactsGlobalListParams, _> = msg.parse_payload();

    match params {
        Ok(p) => {
            tracing::info!("handle_artifacts_global_list: calling get_or_init_store");
            match get_or_init_store().await {
                Ok(store_arc) => {
                    tracing::info!("handle_artifacts_global_list: store initialized, listing artifacts");
                    let store = store_arc.lock().unwrap();
                    let offset = p.offset.unwrap_or(0);
                    let limit = p.limit.unwrap_or(50).min(100);

                    let artifacts = store.list_artifacts(
                        p.task_id.as_deref(),
                        p.ext.as_deref(),
                        p.role.as_deref(),
                        p.search.as_deref(),
                        offset,
                        limit,
                    );

                    match artifacts {
                        Ok(artifacts) => {
                            tracing::info!("handle_artifacts_global_list: found {} artifacts", artifacts.len());
                            let total = store.count_artifacts(
                                p.task_id.as_deref(),
                                p.ext.as_deref(),
                                p.role.as_deref(),
                                p.search.as_deref(),
                            ).unwrap_or(0);

                            ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                                "artifacts": artifacts,
                                "total": total,
                                "offset": offset,
                                "limit": limit
                            }))
                        }
                        Err(e) => {
                            tracing::error!("handle_artifacts_global_list: list_artifacts failed: {}", e);
                            ServerMessage::error_str(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError.as_str(), &e.to_string())
                        }
                    }
                }
                Err(e) => {
                    tracing::error!("handle_artifacts_global_list: get_or_init_store failed: {}", e);
                    ServerMessage::error_str(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError.as_str(), &e)
                }
            }
        }
        Err(e) => {
            tracing::error!("handle_artifacts_global_list: invalid params: {:?}", e);
            ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid parameters")
        }
    }
}

/// artifacts.search - search artifacts by name/path
async fn handle_artifacts_search(msg: &ClientMessage) -> ServerMessage {
    let params: Result<ArtifactsSearchParams, _> = msg.parse_payload();

    match params {
        Ok(p) => {
            match get_or_init_store().await {
                Ok(store_arc) => {
                    let store = store_arc.lock().unwrap();
                    let offset = p.offset.unwrap_or(0);
                    let limit = p.limit.unwrap_or(50).min(100);

                    let artifacts = store.list_artifacts(
                        p.task_id.as_deref(),
                        None,
                        None,
                        Some(&p.query),
                        offset,
                        limit,
                    );

                    match artifacts {
                        Ok(artifacts) => {
                            let total = store.count_artifacts(
                                p.task_id.as_deref(),
                                None,
                                None,
                                Some(&p.query),
                            ).unwrap_or(0);

                            ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                                "artifacts": artifacts,
                                "total": total,
                                "query": p.query,
                                "offset": offset,
                                "limit": limit
                            }))
                        }
                        Err(e) => ServerMessage::error_str(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError.as_str(), &e.to_string()),
                    }
                }
                Err(e) => ServerMessage::error_str(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError.as_str(), &e),
            }
        }
        Err(_) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid parameters. Required: query"),
    }
}

/// artifacts.get - get single artifact detail
async fn handle_artifacts_get(msg: &ClientMessage) -> ServerMessage {
    let params: Result<ArtifactsGetParams, _> = msg.parse_payload();

    match params {
        Ok(p) => {
            match get_or_init_store().await {
                Ok(store_arc) => {
                    let store = store_arc.lock().unwrap();
                    let artifact = store.get_artifact_by_id(&p.artifact_id);

                    match artifact {
                        Ok(Some(artifact)) => {
                            ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                                "artifact": artifact
                            }))
                        }
                        Ok(None) => ServerMessage::error_str(&msg.msg_type, msg.id.clone(), "ARTIFACT_NOT_FOUND", "Artifact not found"),
                        Err(e) => ServerMessage::error_str(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError.as_str(), &e.to_string()),
                    }
                }
                Err(e) => ServerMessage::error_str(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError.as_str(), &e),
            }
        }
        Err(_) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid parameters. Required: artifact_id"),
    }
}

/// artifacts.trace - get artifact upstream/downstream runs
async fn handle_artifacts_trace(msg: &ClientMessage) -> ServerMessage {
    let params: Result<ArtifactsTraceParams, _> = msg.parse_payload();

    match params {
        Ok(p) => {
            match get_or_init_store().await {
                Ok(store_arc) => {
                    let store = store_arc.lock().unwrap();
                    // First get artifact to get its path (data_id)
                    let artifact = store.get_artifact_by_id(&p.artifact_id);

                    match artifact {
                        Ok(Some(artifact)) => {
                            // Use artifact.path as data_id to query run_file_relations
                            let data_id = &artifact.path;
                            tracing::debug!("handle_artifacts_trace: artifact_id={}, data_id={}", p.artifact_id, data_id);

                            let produced_by = store.get_produced_by_runs(data_id);
                            let used_by = store.get_used_by_runs(data_id);

                            match (produced_by, used_by) {
                                (Ok(produced), Ok(used)) => {
                                    ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                                        "artifact_id": p.artifact_id,
                                        "data_id": data_id,
                                        "produced_by": produced,
                                        "used_by": used
                                    }))
                                }
                                (Err(e), _) | (_, Err(e)) => {
                                    ServerMessage::error_str(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError.as_str(), &e.to_string())
                                }
                            }
                        }
                        Ok(None) => ServerMessage::error_str(&msg.msg_type, msg.id.clone(), "ARTIFACT_NOT_FOUND", "Artifact not found"),
                        Err(e) => ServerMessage::error_str(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError.as_str(), &e.to_string()),
                    }
                }
                Err(e) => ServerMessage::error_str(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError.as_str(), &e),
            }
        }
        Err(_) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid parameters. Required: artifact_id"),
    }
}

/// artifacts.reindex - rebuild artifact index
async fn handle_artifacts_reindex(msg: &ClientMessage) -> ServerMessage {
    let params: Result<ArtifactsReindexParams, _> = msg.parse_payload();

    match params {
        Ok(p) => {
            // Check if already indexing
            let status = INDEX_STATUS.read().await.clone();
            if status == IndexStatus::Indexing {
                return ServerMessage::error_str(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError.as_str(), "Index is already being built");
            }

            // Set indexing status
            let mut status_guard = INDEX_STATUS.write().await;
            *status_guard = IndexStatus::Indexing;
            drop(status_guard);

            let workspace_root = get_workspace_root();

            // Create new indexer
            let indexer = Indexer::new(workspace_root.clone())
                .map_err(|e| format!("Failed to create indexer: {}", e));

            if let Err(e) = indexer {
                let mut status_guard = INDEX_STATUS.write().await;
                *status_guard = IndexStatus::Error(e.clone());
                return ServerMessage::error_str(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError.as_str(), &e);
            }

            let indexer = indexer.unwrap();

            // Clear existing data if force
            if p.force.unwrap_or(false) {
                let store = indexer.store();
                let store_guard = store.lock().unwrap();
                if let Err(e) = store_guard.clear_all() {
                    let mut status_guard = INDEX_STATUS.write().await;
                    *status_guard = IndexStatus::Error(e.to_string());
                    return ServerMessage::error_str(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError.as_str(), &e.to_string());
                }
            }

            // Run full index
            let result = indexer.full_index().await;

            match result {
                Ok(index_result) => {
                    // Set indexed status
                    let mut status_guard = INDEX_STATUS.write().await;
                    *status_guard = IndexStatus::Indexed;

                    ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                        "success": true,
                        "stats": {
                            "runs_count": index_result.stats.runs_count,
                            "artifacts_count": index_result.stats.artifacts_count,
                            "relations_count": index_result.stats.relations_count,
                        },
                        "duration_ms": index_result.duration_ms
                    }))
                }
                Err(e) => {
                    let mut status_guard = INDEX_STATUS.write().await;
                    *status_guard = IndexStatus::Error(e.to_string());
                    ServerMessage::error_str(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError.as_str(), &e.to_string())
                }
            }
        }
        Err(_) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid parameters"),
    }
}

/// artifacts.filters - get available filter options
async fn handle_artifacts_filters(msg: &ClientMessage) -> ServerMessage {
    match get_or_init_store().await {
        Ok(store_arc) => {
            let store = store_arc.lock().unwrap();
            let task_ids = store.list_task_ids();
            let extensions = store.list_extensions();
            let roles = store.list_roles();

            match (task_ids, extensions, roles) {
                (Ok(tasks), Ok(exts), Ok(roles)) => {
                    ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                        "task_ids": tasks,
                        "extensions": exts,
                        "roles": roles
                    }))
                }
                (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => {
                    ServerMessage::error_str(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError.as_str(), &e.to_string())
                }
            }
        }
        Err(e) => ServerMessage::error_str(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError.as_str(), &e),
    }
}

/// Check if a file is an artifact (utility function for other handlers)
pub async fn is_artifact_file(task_id: &str, path: &str) -> bool {
    if let Ok(store_arc) = get_or_init_store().await {
        let store = store_arc.lock().unwrap();
        store.is_marked_artifact(task_id, path).unwrap_or(false)
    } else {
        false
    }
}

// ============================================================================
// 调试/手动初始化接口
// ============================================================================

/// artifacts.init_index - 手动初始化索引（调试用）
///
/// 强制执行索引，即使已经有索引存在。
/// 返回索引进度信息。
async fn handle_artifacts_init_index(msg: &ClientMessage) -> ServerMessage {
    // 检查是否正在索引
    let status = INDEX_STATUS.read().await.clone();
    if status == IndexStatus::Indexing {
        return ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
            "status": "indexing",
            "message": "Index is already in progress"
        }));
    }

    // 设置索引状态
    let mut status_guard = INDEX_STATUS.write().await;
    *status_guard = IndexStatus::Indexing;
    drop(status_guard);

    let workspace_root = get_workspace_root();
    let start_time = std::time::Instant::now();

    tracing::info!("Starting artifact index initialization...");

    // 创建索引器
    let indexer = match Indexer::new(workspace_root.clone()) {
        Ok(i) => i,
        Err(e) => {
            let mut status_guard = INDEX_STATUS.write().await;
            *status_guard = IndexStatus::Error(e.to_string());
            return ServerMessage::error_str(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError.as_str(), &format!("Failed to create indexer: {}", e));
        }
    };

    // 执行索引
    match indexer.full_index().await {
        Ok(result) => {
            let duration_ms = start_time.elapsed().as_millis();

            // 更新状态
            let mut status_guard = INDEX_STATUS.write().await;
            *status_guard = IndexStatus::Indexed;

            // 获取 db_path
            let db_path = indexer.store().lock().unwrap().path().clone();

            tracing::info!(
                "Artifact index initialized: {} artifacts, {} runs, {} relations in {}ms",
                result.stats.artifacts_count,
                result.stats.runs_count,
                result.stats.relations_count,
                duration_ms
            );

            ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                "status": "completed",
                "stats": {
                    "runs_count": result.stats.runs_count,
                    "artifacts_count": result.stats.artifacts_count,
                    "relations_count": result.stats.relations_count
                },
                "duration_ms": duration_ms,
                "db_path": db_path.to_string_lossy().to_string()
            }))
        }
        Err(e) => {
            let mut status_guard = INDEX_STATUS.write().await;
            *status_guard = IndexStatus::Error(e.to_string());

            ServerMessage::error_str(&msg.msg_type, msg.id.clone(), ErrorCode::InternalError.as_str(), &format!("Indexing failed: {}", e))
        }
    }
}

/// artifacts.index_status - 获取索引状态（调试用）
///
/// 返回当前索引状态和统计信息。
async fn handle_artifacts_index_status(msg: &ClientMessage) -> ServerMessage {
    let status = INDEX_STATUS.read().await.clone();

    let (status_str, error, is_indexed) = match status {
        IndexStatus::NotIndexed => ("not_indexed", None, false),
        IndexStatus::Indexing => ("indexing", None, false),
        IndexStatus::Indexed => ("indexed", None, true),
        IndexStatus::Error(ref e) => ("error", Some(e.clone()), false),
    };

    // 如果已索引，获取统计信息
    let stats = if is_indexed {
        if let Ok(store_arc) = get_store() {
            let store = store_arc.lock().unwrap();
            let artifacts_count = store.count_artifacts(None, None, None, None).unwrap_or(0);
            let task_ids = store.list_task_ids().unwrap_or_default();
            let db_path = store.path().clone();
            Some((serde_json::json!({
                "artifacts_count": artifacts_count,
                "tasks_count": task_ids.len(),
            }), db_path.to_string_lossy().to_string()))
        } else {
            None
        }
    } else {
        None
    };

    let mut response = serde_json::json!({
        "status": status_str,
    });

    if let Some(e) = error {
        response["error"] = serde_json::json!(e);
    }

    if let Some((s, db_path)) = stats {
        response["stats"] = s;
        response["db_path"] = serde_json::json!(db_path);
    }

    ServerMessage::success(&msg.msg_type, msg.id.clone(), response)
}