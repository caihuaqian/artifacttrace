//! HTTP 文件版本接口
//!
//! 提供 REST API 用于文件版本管理
//!
//! API 列表：
//! - GET /api/tasks/{taskId}/files/{path}/versions - 获取版本列表
//! - GET /api/tasks/{taskId}/files/{path}/versions/{blobId} - 获取版本内容
//! - POST /api/tasks/{taskId}/files/{path}/restore/{runId} - 恢复到指定版本
//! - DELETE /api/tasks/{taskId}/files/{path}/versions/{blobId} - 删除版本

use actix_web::{web, HttpResponse};
use std::path::PathBuf;
use crate::config::get_workspace_root;
use artifacttrace_executor::runner::blob_store::{BlobStore, IndexRecord, CommitType};
use serde::{Deserialize, Serialize};

// ============================================================================
// Response Types
// ============================================================================

#[derive(Debug, Serialize)]
pub struct FileVersion {
    pub blob_id: String,
    pub run_id: String,
    #[serde(rename = "type")]
    pub commit_type: String,
    pub timestamp_ms: i64,  // 毫秒级，方便前端直接使用
    pub timestamp_str: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub commit_message: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct FileVersionContent {
    pub blob_id: String,
    pub run_id: String,
    #[serde(rename = "type")]
    pub commit_type: String,
    pub content: String,
    pub timestamp_ms: i64,  // 毫秒级
}

// ============================================================================
// API Handlers
// ============================================================================

/// GET /api/tasks/{taskId}/files/{path}/versions - 获取版本列表
pub async fn list_versions(
    path: web::Path<(String, String)>,
) -> HttpResponse {
    let (task_id, file_path) = path.into_inner();
    let workspace_root = get_workspace_root();
    let task_dir = workspace_root.join("tasks").join(&task_id);

    // 检查 task 是否存在
    if !task_dir.exists() || !task_dir.is_dir() {
        return HttpResponse::NotFound().json(serde_json::json!({
            "error": "TASK_NOT_FOUND",
            "message": format!("Task {} not found", task_id)
        }));
    }

    // 初始化 BlobStore
    let store = match BlobStore::new(&task_dir) {
        Ok(s) => s,
        Err(e) => return HttpResponse::InternalServerError().json(serde_json::json!({
            "error": "BLOB_STORE_ERROR",
            "message": format!("Failed to init BlobStore: {}", e)
        })),
    };

    // 获取版本列表
    let versions = match store.get_versions(&file_path) {
        Ok(v) => v,
        Err(e) => return HttpResponse::InternalServerError().json(serde_json::json!({
            "error": "GET_VERSIONS_ERROR",
            "message": format!("Failed to get versions: {}", e)
        })),
    };

    // 转换为 API 格式
    let api_versions: Vec<FileVersion> = versions
        .into_iter()
        .filter_map(|record| {
            match record {
                IndexRecord::Version { blob_id, run_id, timestamp, commit_type, commit_message } => {
                    // timestamp 是秒级，转换为毫秒级给前端
                    let timestamp_ms = timestamp * 1000;
                    let timestamp_str = chrono::DateTime::from_timestamp(timestamp, 0)
                        .map(|dt| dt.to_rfc3339())
                        .unwrap_or_default();

                    Some(FileVersion {
                        blob_id,
                        run_id,
                        commit_type: format!("{:?}", commit_type).to_lowercase(),
                        timestamp_ms,
                        timestamp_str,
                        commit_message,
                    })
                }
                IndexRecord::Meta { .. } => None, // 跳过 meta 记录
                IndexRecord::Delete { .. } => None, // 跳过删除记录
            }
        })
        .collect();

    HttpResponse::Ok().json(serde_json::json!({
        "versions": api_versions
    }))
}

/// GET /api/tasks/{taskId}/files/{path}/versions/{blobId} - 获取版本内容
pub async fn get_version_content(
    path: web::Path<(String, String, String)>,
) -> HttpResponse {
    let (task_id, file_path, blob_id) = path.into_inner();
    let workspace_root = get_workspace_root();
    let task_dir = workspace_root.join("tasks").join(&task_id);

    // 检查 task 是否存在
    if !task_dir.exists() || !task_dir.is_dir() {
        return HttpResponse::NotFound().json(serde_json::json!({
            "error": "TASK_NOT_FOUND",
            "message": format!("Task {} not found", task_id)
        }));
    }

    // 初始化 BlobStore
    let store = match BlobStore::new(&task_dir) {
        Ok(s) => s,
        Err(e) => return HttpResponse::InternalServerError().json(serde_json::json!({
            "error": "BLOB_STORE_ERROR",
            "message": format!("Failed to init BlobStore: {}", e)
        })),
    };

    // 获取 blob 内容
    let content = match store.get_content(&blob_id) {
        Ok(c) => c,
        Err(e) => return HttpResponse::NotFound().json(serde_json::json!({
            "error": "BLOB_NOT_FOUND",
            "message": format!("Blob {} not found: {}", blob_id, e)
        })),
    };

    // 从版本索引获取元信息
    let versions = match store.get_versions(&file_path) {
        Ok(v) => v,
        Err(_) => vec![], // 如果没有索引，使用空列表
    };

    // 找到对应的版本记录
    let (run_id, commit_type, timestamp_ms) = versions
        .iter()
        .filter_map(|record| {
            match record {
                IndexRecord::Version { blob_id: bid, run_id, timestamp, commit_type, .. }
                    if bid == &blob_id => {
                    Some((run_id.clone(), format!("{:?}", commit_type).to_lowercase(), timestamp * 1000))
                }
                _ => None,
            }
        })
        .next()
        .unwrap_or(("unknown".to_string(), "unknown".to_string(), 0));

    // 转换内容为字符串
    let content_str = String::from_utf8_lossy(&content).to_string();

    HttpResponse::Ok().json(FileVersionContent {
        blob_id,
        run_id,
        commit_type,
        content: content_str,
        timestamp_ms,
    })
}

/// POST /api/tasks/{taskId}/files/{path}/restore/{blobId} - 恢复到指定版本
pub async fn restore_version(
    path: web::Path<(String, String, String)>,
) -> HttpResponse {
    let (task_id, file_path, blob_id) = path.into_inner();
    let workspace_root = get_workspace_root();
    let task_dir = workspace_root.join("tasks").join(&task_id);

    // 检查 task 是否存在
    if !task_dir.exists() || !task_dir.is_dir() {
        return HttpResponse::NotFound().json(serde_json::json!({
            "error": "TASK_NOT_FOUND",
            "message": format!("Task {} not found", task_id)
        }));
    }

    // 初始化 BlobStore
    let store = match BlobStore::new(&task_dir) {
        Ok(s) => s,
        Err(e) => return HttpResponse::InternalServerError().json(serde_json::json!({
            "error": "BLOB_STORE_ERROR",
            "message": format!("Failed to init BlobStore: {}", e)
        })),
    };

    // 获取 blob 内容
    let content = match store.get_content(&blob_id) {
        Ok(c) => c,
        Err(e) => return HttpResponse::NotFound().json(serde_json::json!({
            "error": "BLOB_NOT_FOUND",
            "message": format!("Blob {} not found: {}", blob_id, e)
        })),
    };

    // 写入文件
    let full_path = task_dir.join(&file_path);
    match std::fs::write(&full_path, &content) {
        Ok(_) => {
            // Commit 新版本（恢复操作也会创建新版本）
            if let Ok(_) = store.commit(&file_path, &content, &format!("restore_{}", blob_id), CommitType::Write, Some("Restored version")) {
                tracing::info!("Restored {} to version {}", file_path, blob_id);
            }

            HttpResponse::Ok().json(serde_json::json!({
                "success": true,
                "message": format!("File restored to version {}", blob_id)
            }))
        }
        Err(e) => HttpResponse::InternalServerError().json(serde_json::json!({
            "error": "WRITE_ERROR",
            "message": format!("Failed to write file: {}", e)
        })),
    }
}

/// DELETE /api/tasks/{taskId}/files/{path}/versions/{blobId} - 删除版本
pub async fn delete_version(
    path: web::Path<(String, String, String)>,
) -> HttpResponse {
    let (task_id, file_path, blob_id) = path.into_inner();
    let workspace_root = get_workspace_root();
    let task_dir = workspace_root.join("tasks").join(&task_id);

    // 检查 task 是否存在
    if !task_dir.exists() || !task_dir.is_dir() {
        return HttpResponse::NotFound().json(serde_json::json!({
            "error": "TASK_NOT_FOUND",
            "message": format!("Task {} not found", task_id)
        }));
    }

    // 初始化 BlobStore
    let store = match BlobStore::new(&task_dir) {
        Ok(s) => s,
        Err(e) => return HttpResponse::InternalServerError().json(serde_json::json!({
            "error": "BLOB_STORE_ERROR",
            "message": format!("Failed to init BlobStore: {}", e)
        })),
    };

    // 删除索引中的版本记录
    // 注意：这里只删除索引记录，不删除 blob 文件
    // 因为 blob 可能被多个文件引用
    let index_file = store.versions_dir().join(format!("{}.jsonl", BlobStore::path_hash(&file_path)));

    if !index_file.exists() {
        return HttpResponse::NotFound().json(serde_json::json!({
            "error": "VERSION_NOT_FOUND",
            "message": format!("No versions found for {}", file_path)
        }));
    }

    // 读取并过滤版本记录
    let content = match std::fs::read_to_string(&index_file) {
        Ok(c) => c,
        Err(e) => return HttpResponse::InternalServerError().json(serde_json::json!({
            "error": "READ_ERROR",
            "message": format!("Failed to read index: {}", e)
        })),
    };

    let mut new_lines: Vec<String> = Vec::new();
    let mut found = false;

    for line in content.lines() {
        if line.is_empty() {
            continue;
        }

        if let Ok(record) = serde_json::from_str::<IndexRecord>(line) {
            match &record {
                IndexRecord::Version { blob_id: bid, .. } if bid == &blob_id => {
                    found = true;
                    // 跳过这条记录（删除）
                    continue;
                }
                _ => {
                    // 保留其他记录
                    new_lines.push(line.to_string());
                }
            }
        } else {
            // 保留无法解析的行（可能是 meta）
            new_lines.push(line.to_string());
        }
    }

    if !found {
        return HttpResponse::NotFound().json(serde_json::json!({
            "error": "BLOB_NOT_IN_INDEX",
            "message": format!("Blob {} not found in index", blob_id)
        }));
    }

    // 写回索引文件
    let new_content = new_lines.join("\n");
    match std::fs::write(&index_file, new_content) {
        Ok(_) => HttpResponse::Ok().json(serde_json::json!({
            "success": true,
            "message": "Version deleted"
        })),
        Err(e) => HttpResponse::InternalServerError().json(serde_json::json!({
            "error": "WRITE_ERROR",
            "message": format!("Failed to write index: {}", e)
        })),
    }
}