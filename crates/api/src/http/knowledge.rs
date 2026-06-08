//! 知识库同步 HTTP API
//!
//! 提供 /api/knowledge/* 接口用于同步 artifacts 到 OPL 知识库

use actix_web::{get, post, web, HttpResponse};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use crate::http::knowledge_client::OplKnowledgeClient;
use artifacttrace_indexer::{ArtifactStore, ArtifactRecord, ArtifactSyncStatus};
use crate::config::get_workspace_root;

// ==================== 响应类型 ====================

/// 知识库列表响应
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KnowledgeListApiResponse {
    success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    items: Vec<KnowledgeItem>,
    total: u32,
}

/// 知识库项
#[derive(Serialize)]
pub struct KnowledgeItem {
    id: String,
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<String>,
}

/// 同步状态响应
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KnowledgeStatusResponse {
    success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    has_web_token: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    knowledge_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    knowledge_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    last_sync_at: Option<String>,
    total_artifacts: u32,
    synced_count: u32,
    pending_count: u32,
    updated_count: u32,
    artifacts: Vec<ArtifactSyncStatusItem>,
}

/// 单个 artifact 同步状态（API 响应格式）
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactSyncStatusItem {
    path: String,
    synced: bool,
    needs_update: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    synced_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    local_hash: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    remote_hash: Option<String>,
}

/// 同步请求
#[derive(Deserialize)]
pub struct KnowledgeSyncRequest {
    /// 目标知识库 ID（前端选择）
    #[serde(default)]
    knowledge_id: Option<String>,
    /// 可选：指定要同步的文件路径，不传则同步全部
    #[serde(default)]
    files: Vec<String>,
}

/// 同步响应
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KnowledgeSyncResponse {
    success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    knowledge_id: String,
    synced_files: Vec<SyncedFile>,
    skipped_files: Vec<String>,
    failed_files: Vec<FailedFile>,
    synced_at: String,
}

/// 已同步文件
#[derive(Serialize)]
pub struct SyncedFile {
    path: String,
    file_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    size: Option<u64>,
}

/// 同步失败的文件
#[derive(Serialize)]
pub struct FailedFile {
    path: String,
    error: String,
}

// ==================== API 端点 ====================

/// 获取 ArtifactStore
fn get_store() -> Result<Arc<Mutex<ArtifactStore>>, String> {
    let workspace_root = get_workspace_root();
    ArtifactStore::get_or_create(&workspace_root)
        .map_err(|e| format!("Failed to get artifact store: {}", e))
}

/// GET /api/knowledge/list - 获取知识库列表
pub async fn knowledge_list() -> HttpResponse {
    tracing::info!("=== Knowledge List ===");

    let workspace_root = crate::config::get_workspace_root();

    // 创建客户端
    let client = match OplKnowledgeClient::from_auth_file(&workspace_root) {
        Ok(c) => c,
        Err(e) => {
            return HttpResponse::Ok().json(KnowledgeListApiResponse {
                success: false,
                error: Some(e),
                items: vec![],
                total: 0,
            });
        }
    };

    // 调用 OPL API 获取列表
    match client.list_knowledge().await {
        Ok(knowledge_bases) => {
            let items: Vec<KnowledgeItem> = knowledge_bases
                .into_iter()
                .map(|k| KnowledgeItem {
                    id: k.id,
                    name: k.name,
                    description: k.description,
                })
                .collect();

            let total = items.len() as u32;

            HttpResponse::Ok().json(KnowledgeListApiResponse {
                success: true,
                error: None,
                items,
                total,
            })
        }
        Err(e) => {
            HttpResponse::Ok().json(KnowledgeListApiResponse {
                success: false,
                error: Some(e),
                items: vec![],
                total: 0,
            })
        }
    }
}

/// GET /api/knowledge/status - 获取同步状态
pub async fn knowledge_status() -> HttpResponse {
    tracing::info!("=== Knowledge Status ===");

    let workspace_root = crate::config::get_workspace_root();

    // 1. 检查 web_token
    let has_web_token = check_web_token(&workspace_root);

    // 2. 获取 ArtifactStore
    let store = match get_store() {
        Ok(s) => s,
        Err(e) => {
            return HttpResponse::Ok().json(KnowledgeStatusResponse {
                success: false,
                error: Some(e),
                has_web_token,
                knowledge_id: None,
                knowledge_name: None,
                last_sync_at: None,
                total_artifacts: 0,
                synced_count: 0,
                pending_count: 0,
                updated_count: 0,
                artifacts: vec![],
            });
        }
    };

    let store_guard = store.lock().unwrap();

    // 3. 获取所有 artifacts（从数据库）
    let artifacts = match store_guard.list_artifacts(None, None, None, None, 0, 1000) {
        Ok(a) => a,
        Err(e) => {
            return HttpResponse::Ok().json(KnowledgeStatusResponse {
                success: false,
                error: Some(e.to_string()),
                has_web_token,
                knowledge_id: None,
                knowledge_name: None,
                last_sync_at: None,
                total_artifacts: 0,
                synced_count: 0,
                pending_count: 0,
                updated_count: 0,
                artifacts: vec![],
            });
        }
    };

    // 4. 获取上次同步使用的知识库（从第一条同步记录）
    let (knowledge_id, knowledge_name, last_sync_at) = get_last_synced_knowledge(&store_guard);

    // 5. 计算同步状态
    let mut artifacts_status = Vec::new();
    let mut synced_count = 0u32;
    let mut pending_count = 0u32;
    let mut updated_count = 0u32;

    for artifact in &artifacts {
        // 计算本地 hash
        let artifact_path = workspace_root.join(&artifact.path);
        let local_hash = OplKnowledgeClient::compute_file_hash(&artifact_path).ok();

        // 查询数据库中的同步状态
        let sync_status = if let Some(kid) = &knowledge_id {
            store_guard.get_sync_status(&artifact.path, kid).ok().flatten()
        } else {
            None
        };

        let (synced, needs_update, remote_hash, synced_at_str) = if let Some(status) = sync_status {
            let needs_update = local_hash.as_ref()
                .map(|h| status.local_hash.as_ref() != Some(h))
                .unwrap_or(true);

            if needs_update {
                updated_count += 1;
            } else {
                synced_count += 1;
            }

            let synced_at_str = status.synced_at
                .map(|ts| chrono::DateTime::from_timestamp_millis(ts)
                    .map(|dt| dt.to_rfc3339())
                    .unwrap_or_default());

            (true, needs_update, status.remote_hash, synced_at_str)
        } else {
            pending_count += 1;
            (false, false, None, None)
        };

        artifacts_status.push(ArtifactSyncStatusItem {
            path: artifact.path.clone(),
            synced,
            needs_update,
            synced_at: synced_at_str,
            local_hash,
            remote_hash,
        });
    }

    HttpResponse::Ok().json(KnowledgeStatusResponse {
        success: true,
        error: None,
        has_web_token,
        knowledge_id,
        knowledge_name,
        last_sync_at,
        total_artifacts: artifacts.len() as u32,
        synced_count,
        pending_count,
        updated_count,
        artifacts: artifacts_status,
    })
}

/// POST /api/knowledge/sync - 执行同步
pub async fn knowledge_sync(body: web::Json<KnowledgeSyncRequest>) -> HttpResponse {
    tracing::info!("=== Knowledge Sync ===");
    tracing::info!("Request knowledge_id: {:?}", body.knowledge_id);
    tracing::info!("Files to sync: {:?}", body.files);

    let workspace_root = crate::config::get_workspace_root();

    // 1. 检查 web_token 并创建客户端
    let client = match OplKnowledgeClient::from_auth_file(&workspace_root) {
        Ok(c) => c,
        Err(e) => {
            return HttpResponse::BadRequest().json(KnowledgeSyncResponse {
                success: false,
                error: Some(e),
                knowledge_id: "".to_string(),
                synced_files: vec![],
                skipped_files: vec![],
                failed_files: vec![],
                synced_at: "".to_string(),
            });
        }
    };

    // 2. 获取 ArtifactStore
    let store = match get_store() {
        Ok(s) => s,
        Err(e) => {
            return HttpResponse::BadRequest().json(KnowledgeSyncResponse {
                success: false,
                error: Some(e),
                knowledge_id: "".to_string(),
                synced_files: vec![],
                skipped_files: vec![],
                failed_files: vec![],
                synced_at: "".to_string(),
            });
        }
    };

    // 3. 获取或创建知识库
    let knowledge_id = if let Some(id) = &body.knowledge_id {
        id.clone()
    } else {
        // 自动获取或创建
        match get_or_create_knowledge(&client, &workspace_root, &store).await {
            Ok(id) => id,
            Err(e) => {
                return HttpResponse::InternalServerError().json(KnowledgeSyncResponse {
                    success: false,
                    error: Some(e),
                    knowledge_id: "".to_string(),
                    synced_files: vec![],
                    skipped_files: vec![],
                    failed_files: vec![],
                    synced_at: "".to_string(),
                });
            }
        }
    };

    // 4. 从数据库获取 artifacts
    let store_guard = store.lock().unwrap();
    let artifacts = match store_guard.list_artifacts(None, None, None, None, 0, 1000) {
        Ok(a) => a,
        Err(e) => {
            return HttpResponse::InternalServerError().json(KnowledgeSyncResponse {
                success: false,
                error: Some(e.to_string()),
                knowledge_id,
                synced_files: vec![],
                skipped_files: vec![],
                failed_files: vec![],
                synced_at: "".to_string(),
            });
        }
    };

    // 5. 确定要同步的文件
    let to_sync: Vec<ArtifactRecord> = if body.files.is_empty() {
        // 同步全部：检查每个 artifact 是否需要同步
        artifacts.iter()
            .filter(|a| {
                let artifact_path = workspace_root.join(&a.path);
                let local_hash = OplKnowledgeClient::compute_file_hash(&artifact_path).ok();

                // 查询同步状态
                let sync_status = store_guard.get_sync_status(&a.path, &knowledge_id).ok().flatten();

                match sync_status {
                    Some(status) => {
                        // 已同步，检查是否需要更新（hash 变化）
                        local_hash.as_ref() != status.local_hash.as_ref()
                    }
                    None => {
                        // 未同步
                        true
                    }
                }
            })
            .cloned()
            .collect()
    } else {
        // 指定文件
        artifacts.iter()
            .filter(|a| body.files.contains(&a.path))
            .cloned()
            .collect()
    };

    tracing::info!("Files to sync: {} files", to_sync.len());

    // 6. 执行同步
    let mut synced_files = Vec::new();
    let mut skipped_files = Vec::new();
    let mut failed_files = Vec::new();

    for artifact in &to_sync {
        let artifact_path = workspace_root.join(&artifact.path);

        // 计算本地 hash
        let local_hash = OplKnowledgeClient::compute_file_hash(&artifact_path)
            .unwrap_or_else(|_| "unknown".to_string());

        // 计算远程文件名（加路径前缀避免冲突）
        let remote_name = path_to_remote_name(&artifact.path);

        // 上传文件
        match client.upload_file(&artifact_path, &remote_name).await {
            Ok(upload_result) => {
                let file_id = upload_result.id.clone();

                // 添加到知识库
                match client.add_file_to_knowledge(&knowledge_id, &file_id).await {
                    Ok(_) => {
                        // 更新数据库中的同步状态
                        let sync_status = ArtifactSyncStatus {
                            id: 0,
                            artifact_path: artifact.path.clone(),
                            knowledge_id: knowledge_id.clone(),
                            knowledge_file_id: Some(file_id.clone()),
                            local_hash: Some(local_hash.clone()),
                            remote_hash: None, // TODO: 从 API 获取
                            synced_at: Some(chrono::Utc::now().timestamp_millis()),
                            status: "synced".to_string(),
                            error: None,
                            created_at: Some(chrono::Utc::now().timestamp_millis()),
                        };

                        if let Err(e) = store_guard.upsert_sync_status(&sync_status) {
                            tracing::error!("Failed to update sync status in database: {}", e);
                        }

                        synced_files.push(SyncedFile {
                            path: artifact.path.clone(),
                            file_id,
                            size: upload_result.size.map(|s| s as u64),
                        });
                        tracing::info!("Synced: {} -> {}", artifact.path, upload_result.id);
                    }
                    Err(e) => {
                        failed_files.push(FailedFile {
                            path: artifact.path.clone(),
                            error: e,
                        });
                        tracing::error!("Failed to add to knowledge: {}", artifact.path);
                    }
                }
            }
            Err(e) => {
                failed_files.push(FailedFile {
                    path: artifact.path.clone(),
                    error: e,
                });
                tracing::error!("Failed to upload: {}", artifact.path);
            }
        }
    }

    // 跳过的文件（已同步且无更新）
    for artifact in &artifacts {
        if !to_sync.iter().any(|t| t.path == artifact.path) {
            // 检查是否已同步
            if store_guard.get_sync_status(&artifact.path, &knowledge_id).ok().flatten().is_some() {
                skipped_files.push(artifact.path.clone());
            }
        }
    }

    let synced_at = chrono::Utc::now().to_rfc3339();

    HttpResponse::Ok().json(KnowledgeSyncResponse {
        success: failed_files.is_empty(),
        error: if failed_files.is_empty() { None } else { Some("Some files failed to sync".to_string()) },
        knowledge_id,
        synced_files,
        skipped_files,
        failed_files,
        synced_at,
    })
}

/// POST /api/knowledge/refresh_token - 刷新 web_token
pub async fn knowledge_refresh_token() -> HttpResponse {
    tracing::info!("=== Knowledge Refresh Token ===");

    // 直接调用 oauth 的 refresh_web_token
    crate::http::oauth::refresh_web_token().await
}

// ==================== 辅助函数 ====================

/// 检查是否有 web_token
fn check_web_token(workspace_root: &PathBuf) -> bool {
    let auth_file = workspace_root.join(".at").join("opl.chat.auth.json");

    if !auth_file.exists() {
        return false;
    }

    let content = std::fs::read_to_string(&auth_file).unwrap_or_default();
    let auth: serde_json::Value = serde_json::from_str(&content).unwrap_or(serde_json::json!({}));

    auth["web_token"].as_str()
        .filter(|t| !t.is_empty())
        .is_some()
}

/// 获取上次同步使用的知识库信息
fn get_last_synced_knowledge(store: &ArtifactStore) -> (Option<String>, Option<String>, Option<String>) {
    // 从 auth 文件获取 knowledge_id（前端选择的）
    let workspace_root = get_workspace_root();
    let auth_file = workspace_root.join(".at").join("opl.chat.auth.json");

    let content = std::fs::read_to_string(&auth_file).unwrap_or_default();
    let auth: serde_json::Value = serde_json::from_str(&content).unwrap_or(serde_json::json!({}));

    let knowledge_id = auth["selected_knowledge_id"].as_str().map(|s| s.to_string());
    let knowledge_name = auth["selected_knowledge_name"].as_str().map(|s| s.to_string());

    // 获取最近同步时间（从同步状态表查询）
    let last_sync_at = knowledge_id.as_ref()
        .and_then(|kid| {
            store.list_sync_status_by_knowledge(kid).ok()
                .and_then(|records| {
                    records.iter()
                        .filter_map(|r| r.synced_at)
                        .max()
                        .map(|ts| chrono::DateTime::from_timestamp_millis(ts)
                            .map(|dt| dt.to_rfc3339())
                            .unwrap_or_default())
                })
        });

    (knowledge_id, knowledge_name, last_sync_at)
}

/// 获取或创建知识库
async fn get_or_create_knowledge(
    client: &OplKnowledgeClient,
    workspace_root: &PathBuf,
    store: &Arc<Mutex<ArtifactStore>>,
) -> Result<String, String> {
    // 1. 检查前端是否有选择的 knowledge_id
    let auth_file = workspace_root.join(".at").join("opl.chat.auth.json");
    let auth_content = std::fs::read_to_string(&auth_file).unwrap_or_default();
    let auth: serde_json::Value = serde_json::from_str(&auth_content).unwrap_or(serde_json::json!({}));

    if let Some(kid) = auth["selected_knowledge_id"].as_str() {
        tracing::info!("Using frontend-selected knowledge_id: {}", kid);
        return Ok(kid.to_string());
    }

    // 2. 从 auth 文件获取用户名
    let user_name = auth["name"].as_str()
        .or_else(|| auth["username"].as_str())
        .unwrap_or("User");

    let knowledge_name = format!("{}'s Artifact", user_name);

    // 3. 查询现有知识库
    let existing_knowledge = client.list_knowledge().await?;
    let found = existing_knowledge.iter().find(|k| k.name == knowledge_name);

    if let Some(k) = found {
        tracing::info!("Found existing knowledge: {} ({})", k.name, k.id);
        return Ok(k.id.clone());
    }

    // 4. 创建新知识库
    tracing::info!("Creating new knowledge: {}", knowledge_name);
    let new_knowledge = client.create_knowledge(&knowledge_name).await?;

    Ok(new_knowledge.id)
}

/// 转换路径为远程文件名（加前缀避免冲突）
fn path_to_remote_name(relative_path: &str) -> String {
    // 将路径中的 / 替换为 -，保留文件名
    relative_path.replace("/", "-")
}