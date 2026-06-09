//! Artifacts HTTP API
//!
//! 提供 artifacts 相关的 HTTP 接口（从 WebSocket 迁移）

use actix_web::{get, post, web, HttpResponse};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};
use artifacttrace_indexer::{ArtifactStore, Indexer};
use crate::config::get_workspace_root;

// ==================== 响应类型 ====================

/// Artifact 记录（API响应格式）
#[derive(Debug, Serialize)]
pub struct ArtifactRecordResponse {
    pub id: String,
    pub name: String,
    pub path: String,
    pub task_id: Option<String>,
    pub ext: Option<String>,
    pub role: String,
    pub size: Option<i64>,
    pub created_at: Option<i64>,
    pub synced_knowledge_id: Option<String>,
    pub synced_at: Option<i64>,
}

/// 全局列表响应
#[derive(Serialize)]
pub struct ArtifactsGlobalListResponse {
    success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    artifacts: Vec<ArtifactRecordResponse>,
    total: usize,
    offset: u64,
    limit: u64,
}

/// 过滤器响应
#[derive(Serialize)]
pub struct ArtifactsFiltersResponse {
    success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    task_ids: Vec<String>,
    extensions: Vec<String>,
    roles: Vec<String>,
}

/// 索引状态响应
#[derive(Serialize)]
pub struct ArtifactsIndexStatusResponse {
    success: bool,
    status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    stats: Option<serde_json::Value>,
}

// ==================== 辅助函数 ====================

/// 获取 ArtifactStore
fn get_store() -> Result<Arc<Mutex<ArtifactStore>>, String> {
    let workspace_root = get_workspace_root();
    ArtifactStore::get_or_create(&workspace_root)
        .map_err(|e| format!("Failed to get artifact store: {}", e))
}

/// 获取 store（自动初始化索引）
async fn get_or_init_store() -> Result<Arc<Mutex<ArtifactStore>>, String> {
    let store = get_store()?;

    // 检查是否有数据
    let store_guard = store.lock().unwrap();
    let count = store_guard.count_artifacts(None, None, None, None).unwrap_or(0);
    drop(store_guard);

    if count == 0 {
        tracing::info!("Database is empty, running index...");
        let workspace_root = get_workspace_root();
        let indexer = Indexer::new(workspace_root)
            .map_err(|e| format!("Failed to create indexer: {}", e))?;

        indexer.full_index().await
            .map_err(|e| format!("Failed to index: {}", e))?;

        tracing::info!("Index completed");
    }

    Ok(store)
}

// ==================== API 端点 ====================

/// GET /api/artifacts/list - 全局 artifacts 列表
#[get("/api/artifacts/list")]
pub async fn artifacts_list(query: web::Query<ArtifactsListQuery>) -> HttpResponse {
    tracing::info!("=== Artifacts List ===");

    match get_or_init_store().await {
        Ok(store_arc) => {
            let store = store_arc.lock().unwrap();

            let offset = query.offset.unwrap_or(0);
            let limit = query.limit.unwrap_or(100).min(1000);

            let result = store.list_artifacts(
                query.task_id.as_deref(),
                query.ext.as_deref(),
                query.role.as_deref(),
                query.search.as_deref(),
                offset as usize,
                limit as usize,
            );

            match result {
                Ok(artifacts) => {
                    let records: Vec<ArtifactRecordResponse> = artifacts
                        .into_iter()
                        .map(|a| ArtifactRecordResponse {
                            id: a.id,
                            name: a.name,
                            path: a.path,
                            task_id: a.task_id,
                            ext: a.ext,
                            role: a.role,
                            size: a.size,
                            created_at: a.created_at,
                            synced_knowledge_id: None, // TODO: 从数据库读取
                            synced_at: None,
                        })
                        .collect();

                    let total = store.count_artifacts(
                        query.task_id.as_deref(),
                        query.ext.as_deref(),
                        query.role.as_deref(),
                        query.search.as_deref(),
                    ).unwrap_or(0);

                    HttpResponse::Ok().json(ArtifactsGlobalListResponse {
                        success: true,
                        error: None,
                        artifacts: records,
                        total,
                        offset,
                        limit,
                    })
                }
                Err(e) => {
                    HttpResponse::InternalServerError().json(ArtifactsGlobalListResponse {
                        success: false,
                        error: Some(e.to_string()),
                        artifacts: vec![],
                        total: 0,
                        offset: 0,
                        limit: 0,
                    })
                }
            }
        }
        Err(e) => {
            HttpResponse::InternalServerError().json(ArtifactsGlobalListResponse {
                success: false,
                error: Some(e),
                artifacts: vec![],
                total: 0,
                offset: 0,
                limit: 0,
            })
        }
    }
}

/// 查询参数
#[derive(Debug, Deserialize)]
pub struct ArtifactsListQuery {
    #[serde(default)]
    task_id: Option<String>,
    #[serde(default)]
    ext: Option<String>,
    #[serde(default)]
    role: Option<String>,
    #[serde(default)]
    search: Option<String>,
    #[serde(default)]
    offset: Option<u64>,
    #[serde(default)]
    limit: Option<u64>,
}

/// GET /api/artifacts/filters - 获取过滤选项
#[get("/api/artifacts/filters")]
pub async fn artifacts_filters() -> HttpResponse {
    tracing::info!("=== Artifacts Filters ===");

    match get_or_init_store().await {
        Ok(store_arc) => {
            let store = store_arc.lock().unwrap();

            let task_ids = store.list_task_ids().unwrap_or_default();
            let extensions = store.list_extensions().unwrap_or_default();
            let roles = store.list_roles().unwrap_or_default();

            HttpResponse::Ok().json(ArtifactsFiltersResponse {
                success: true,
                error: None,
                task_ids,
                extensions,
                roles,
            })
        }
        Err(e) => {
            HttpResponse::InternalServerError().json(ArtifactsFiltersResponse {
                success: false,
                error: Some(e),
                task_ids: vec![],
                extensions: vec![],
                roles: vec![],
            })
        }
    }
}

/// POST /api/artifacts/reindex - 重建索引
#[post("/api/artifacts/reindex")]
pub async fn artifacts_reindex() -> HttpResponse {
    tracing::info!("=== Artifacts Reindex ===");

    let workspace_root = get_workspace_root();

    match Indexer::new(workspace_root) {
        Ok(indexer) => {
            match indexer.full_index().await {
                Ok(result) => {
                    HttpResponse::Ok().json(serde_json::json!({
                        "success": true,
                        "stats": {
                            "runs_count": result.stats.runs_count,
                            "artifacts_count": result.stats.artifacts_count,
                            "relations_count": result.stats.relations_count,
                        },
                        "duration_ms": result.duration_ms
                    }))
                }
                Err(e) => {
                    HttpResponse::InternalServerError().json(serde_json::json!({
                        "success": false,
                        "error": e.to_string()
                    }))
                }
            }
        }
        Err(e) => {
            HttpResponse::InternalServerError().json(serde_json::json!({
                "success": false,
                "error": e.to_string()
            }))
        }
    }
}