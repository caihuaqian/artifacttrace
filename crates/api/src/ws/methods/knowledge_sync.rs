//! Knowledge Sync WebSocket method
//!
//! 实现 knowledge.sync 接口，带进度反馈
//! - 使用 ArtifactStore 获取 artifacts
//! - 使用 artifact_sync_status 表跟踪同步状态
//! - 每上传完一个文件发送 progress 消息

use crate::ws::message::*;
use crate::config::get_workspace_root;
use crate::run_registry::TaskMessage;
use crate::http::knowledge_client::OplKnowledgeClient;
use artifacttrace_indexer::{ArtifactStore, ArtifactSyncStatus, ArtifactRecord};
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc;
use chrono::Utc;

/// 同步请求参数
#[derive(Debug, serde::Deserialize)]
struct KnowledgeSyncParams {
    /// 目标知识库 ID
    knowledge_id: Option<String>,
    /// 可选：指定要同步的文件路径
    #[serde(default)]
    files: Vec<String>,
}

/// 进度消息 payload
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct SyncProgressPayload {
    total: usize,
    completed: usize,
    failed: usize,
    current_file: String,
    status: String,  // syncing / completed / failed
}

/// 完成消息 payload
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct SyncCompletedPayload {
    total: usize,
    synced: usize,
    failed: usize,
    failed_files: Vec<FailedFileInfo>,
    duration_ms: u64,
}

#[derive(Debug, serde::Serialize)]
struct FailedFileInfo {
    path: String,
    error: String,
}

/// 获取 ArtifactStore
fn get_store() -> Result<Arc<Mutex<ArtifactStore>>, String> {
    let workspace_root = get_workspace_root();
    ArtifactStore::get_or_create(&workspace_root)
        .map_err(|e| format!("Failed to get artifact store: {}", e))
}

/// Handle knowledge.sync WebSocket request
pub async fn handle_knowledge_sync(
    msg: &ClientMessage,
    event_tx: &mpsc::Sender<TaskMessage>,
) -> ServerMessage {
    tracing::info!("=== Knowledge Sync ===");

    let params: Result<KnowledgeSyncParams, _> = msg.parse_payload();

    match params {
        Ok(p) => {
            let workspace_root = get_workspace_root();

            // 1. 检查 web_token 并创建客户端
            let client = match OplKnowledgeClient::from_auth_file(&workspace_root) {
                Ok(c) => c,
                Err(e) => {
                    return ServerMessage::error_str(
                        &msg.msg_type,
                        msg.id.clone(),
                        ErrorCode::InternalError.as_str(),
                        &e
                    );
                }
            };

            // 2. 获取 ArtifactStore
            let store = match get_store() {
                Ok(s) => s,
                Err(e) => {
                    return ServerMessage::error_str(
                        &msg.msg_type,
                        msg.id.clone(),
                        ErrorCode::InternalError.as_str(),
                        &e
                    );
                }
            };

            // 3. 获取或确定知识库 ID
            let knowledge_id = match p.knowledge_id {
                Some(id) => id,
                None => {
                    // 从 auth 文件获取用户选择的 knowledge_id
                    let auth_file = workspace_root.join(".at").join("opl.chat.auth.json");
                    let auth_content = std::fs::read_to_string(&auth_file).unwrap_or_default();
                    let auth: serde_json::Value = serde_json::from_str(&auth_content)
                        .unwrap_or(serde_json::json!({}));

                    match auth["selected_knowledge_id"].as_str() {
                        Some(id) => id.to_string(),
                        None => {
                            return ServerMessage::error_str(
                                &msg.msg_type,
                                msg.id.clone(),
                                ErrorCode::InvalidParams.as_str(),
                                "No knowledge_id provided and no selected_knowledge_id in auth file"
                            );
                        }
                    }
                }
            };

            tracing::info!("Syncing to knowledge_id: {}", knowledge_id);

            // 4. 从数据库获取 artifacts
            let store_guard = store.lock().unwrap();
            let artifacts = match store_guard.list_artifacts(None, None, None, None, 0, 1000) {
                Ok(a) => a,
                Err(e) => {
                    return ServerMessage::error_str(
                        &msg.msg_type,
                        msg.id.clone(),
                        ErrorCode::InternalError.as_str(),
                        &e.to_string()
                    );
                }
            };

            // 5. 确定要同步的文件
            let to_sync: Vec<ArtifactRecord> = if p.files.is_empty() {
                // 同步全部：检查每个 artifact 是否需要同步
                artifacts.iter()
                    .filter(|a| {
                        let artifact_path = workspace_root.join(&a.path);
                        let local_hash = OplKnowledgeClient::compute_file_hash(&artifact_path).ok();

                        // 查询同步状态
                        let sync_status = store_guard.get_sync_status(&a.path, &knowledge_id)
                            .ok().flatten();

                        match sync_status {
                            Some(status) => {
                                // 已同步，检查是否需要更新（hash 变化）
                                local_hash.as_ref() != status.local_hash.as_ref()
                            }
                            None => true  // 未同步
                        }
                    })
                    .cloned()
                    .collect()
            } else {
                // 指定文件
                artifacts.iter()
                    .filter(|a| p.files.contains(&a.path))
                    .cloned()
                    .collect()
            };

            let total = to_sync.len();
            tracing::info!("Files to sync: {} files", total);

            // 释放锁
            drop(store_guard);

            // 6. 在后台任务中执行同步，发送进度消息
            let event_tx_clone = event_tx.clone();
            let store_clone = store.clone();
            let client_clone = client.clone();
            let knowledge_id_clone = knowledge_id.clone();

            tokio::spawn(async move {
                do_sync(
                    to_sync,
                    workspace_root,
                    store_clone,
                    client_clone,
                    knowledge_id_clone,
                    event_tx_clone,
                ).await;
            });

            // 7. 返回同步开始响应
            ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                "status": "started",
                "knowledge_id": knowledge_id,
                "total_files": total
            }))
        }
        Err(_) => {
            ServerMessage::error(
                &msg.msg_type,
                msg.id.clone(),
                ErrorCode::InvalidParams,
                "Invalid parameters"
            )
        }
    }
}

/// 执行同步，发送进度消息
async fn do_sync(
    artifacts: Vec<ArtifactRecord>,
    workspace_root: std::path::PathBuf,
    store: Arc<Mutex<ArtifactStore>>,
    client: OplKnowledgeClient,
    knowledge_id: String,
    event_tx: mpsc::Sender<TaskMessage>,
) {
    let total = artifacts.len();
    let mut completed = 0;
    let mut failed_count = 0;
    let mut failed_files: Vec<FailedFileInfo> = Vec::new();
    let start_time = std::time::Instant::now();

    for artifact in &artifacts {
        let artifact_path = workspace_root.join(&artifact.path);

        // 发送进度消息（开始同步当前文件）
        send_progress(&event_tx, total, completed, failed_count, &artifact.path, "syncing");

        // 计算本地 hash
        let local_hash = OplKnowledgeClient::compute_file_hash(&artifact_path)
            .unwrap_or_else(|_| "unknown".to_string());

        // 计算远程文件名
        let remote_name = artifact.path.replace("/", "-");

        // 上传文件
        match client.upload_file(&artifact_path, &remote_name).await {
            Ok(upload_result) => {
                let file_id = upload_result.id.clone();

                // 添加到知识库
                match client.add_file_to_knowledge(&knowledge_id, &file_id).await {
                    Ok(_) => {
                        // 更新数据库同步状态
                        let sync_status = ArtifactSyncStatus {
                            id: 0,
                            artifact_path: artifact.path.clone(),
                            knowledge_id: knowledge_id.clone(),
                            knowledge_file_id: Some(file_id.clone()),
                            local_hash: Some(local_hash.clone()),
                            remote_hash: None,
                            synced_at: Some(Utc::now().timestamp_millis()),
                            status: "synced".to_string(),
                            error: None,
                            created_at: Some(Utc::now().timestamp_millis()),
                        };

                        if let Err(e) = store.lock().unwrap().upsert_sync_status(&sync_status) {
                            tracing::error!("Failed to update sync status: {}", e);
                        }

                        completed += 1;
                        tracing::info!("Synced: {} -> {}", artifact.path, file_id);
                    }
                    Err(e) => {
                        failed_count += 1;
                        failed_files.push(FailedFileInfo {
                            path: artifact.path.clone(),
                            error: e.clone(),
                        });
                        tracing::error!("Failed to add to knowledge {}: {}", artifact.path, e);
                    }
                }
            }
            Err(e) => {
                failed_count += 1;
                failed_files.push(FailedFileInfo {
                    path: artifact.path.clone(),
                    error: e.clone(),
                });
                tracing::error!("Failed to upload {}: {}", artifact.path, e);
            }
        }

        // 发送进度消息（完成/失败当前文件）
        send_progress(&event_tx, total, completed, failed_count, &artifact.path, 
            if failed_count > 0 { "syncing" } else { "syncing" });
    }

    let duration_ms = start_time.elapsed().as_millis() as u64;

    // 发送完成消息
    let completed_payload = SyncCompletedPayload {
        total,
        synced: completed,
        failed: failed_count,
        failed_files,
        duration_ms,
    };

    let completed_event = serde_json::json!({
        "type": MSG_KNOWLEDGE_SYNC_COMPLETED,
        "payload": completed_payload
    });

    if let Err(e) = event_tx.send(TaskMessage::RawEvent(completed_event)).await {
        tracing::error!("Failed to send sync completed event: {}", e);
    }

    tracing::info!(
        "Sync completed: {} synced, {} failed, {}ms",
        completed,
        failed_count,
        duration_ms
    );
}

/// 发送进度消息
fn send_progress(
    event_tx: &mpsc::Sender<TaskMessage>,
    total: usize,
    completed: usize,
    failed: usize,
    current_file: &str,
    status: &str,
) {
    let progress_payload = SyncProgressPayload {
        total,
        completed,
        failed,
        current_file: current_file.to_string(),
        status: status.to_string(),
    };

    let progress_event = serde_json::json!({
        "type": MSG_KNOWLEDGE_SYNC_PROGRESS,
        "payload": progress_payload
    });

    // 不等待发送完成，避免阻塞同步流程
    let event_tx_clone = event_tx.clone();
    tokio::spawn(async move {
        if let Err(e) = event_tx_clone.send(TaskMessage::RawEvent(progress_event)).await {
            tracing::error!("Failed to send sync progress event: {}", e);
        }
    });
}
