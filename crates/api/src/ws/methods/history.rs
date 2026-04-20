//! History WebSocket 消息处理函数

use crate::ws::message::*;
use crate::history::{get_history_manager, CompactResult};
use crate::run_registry::get_run_registry;
use tokio::sync::mpsc;
use crate::run_registry::TaskMessage;

/// 处理 history.xxx 方法
pub async fn handle_history(
    msg: &ClientMessage,
    event_tx: &mpsc::Sender<TaskMessage>,
) -> ServerMessage {
    match msg.msg_type.as_str() {
        MSG_HISTORY_COMPACT => handle_history_compact(msg, event_tx).await,
        _ => ServerMessage::error_str(&msg.msg_type, msg.id.clone(), ErrorCode::MethodNotFound.as_str(), "Unknown history method"),
    }
}

/// history.compact - 压缩历史消息
///
/// 改进：注册为 compact run，支持：
/// 1. 阻塞同 Task 的其他 Run
/// 2. 前端实时显示进度
/// 3. 刷新页面恢复进度显示
async fn handle_history_compact(
    msg: &ClientMessage,
    _event_tx: &mpsc::Sender<TaskMessage>,
) -> ServerMessage {
    let params: Result<HistoryCompactParams, _> = msg.parse_payload();

    match params {
        Ok(p) => {
            // 如果 keep_recent 为 0，使用 settings 中的默认值
            let keep_recent = if p.keep_recent == 0 {
                artifacttrace_core::settings()
                    .map(|s| s.compact_keep_recent)
                    .unwrap_or(5)
            } else {
                p.keep_recent
            };

            tracing::info!("[history.compact] task_id={}, agent_id={:?}, keep_recent={}",
                p.task_id, p.agent_id, keep_recent);

            let registry = get_run_registry();
            let history_manager = get_history_manager();

            // 0. 预检查：是否有足够的 run 可以 compact
            let compactable_count = history_manager.check_can_compact(&p.task_id, keep_recent);
            if compactable_count == 0 {
                tracing::info!("[history.compact] No runs to compact for task {}", p.task_id);
                return ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                    "compact_id": null,
                    "status": "skipped",
                    "message": "历史消息太少，无需压缩"
                }));
            }

            // 1. 尝试注册 compact run
            match registry.start_compact(&p.task_id, keep_recent).await {
                Ok(compact_id) => {
                    // 2. 启动 compact worker（后台执行）
                    let task_id = p.task_id.clone();
                    let compact_id_clone = compact_id.clone();
                    let registry_clone = registry.clone();
                    let history_manager = get_history_manager();
                    let workspace_root = registry.workspace_root.clone();

                    tokio::spawn(async move {
                        // Step 1: 加载历史 (20%)
                        registry_clone.update_compact_progress(&task_id, &compact_id_clone, 20, Some("加载历史消息...")).await;

                        // Step 2: 执行压缩 (50%)
                        registry_clone.update_compact_progress(&task_id, &compact_id_clone, 50, Some("调用 LLM 生成摘要...")).await;

                        let result = history_manager.compact(&task_id, p.agent_id.as_deref(), keep_recent).await;

                        match result {
                            Ok(compact_result) => {
                                // Step 3: 保存完成 (80%)
                                registry_clone.update_compact_progress(&task_id, &compact_id_clone, 80, Some("保存摘要...")).await;

                                // 完成
                                registry_clone.complete_compact(
                                    &task_id,
                                    &compact_id_clone,
                                    &compact_result.summary_id,
                                    compact_result.compacted_runs,
                                    compact_result.saved_tokens,
                                ).await;

                                // 发送 history stats 更新
                                let stats = history_manager.get_history_stats(&task_id).await;
                                registry_clone.publish_history_stats(
                                    &task_id,
                                    stats.history_summary_tokens,
                                    stats.history_messages_tokens,
                                    stats.has_summary,
                                    stats.recent_messages_count,
                                ).await;

                                tracing::info!("[history.compact] Success: compacted {} runs", compact_result.compacted_runs);
                            },
                            Err(e) => {
                                tracing::error!("[history.compact] Failed: {}", e);

                                let error_msg = if e.contains("No new runs to compact") {
                                    "历史消息太少，无需压缩"
                                } else {
                                    &e
                                };

                                registry_clone.fail_compact(&task_id, &compact_id_clone, error_msg).await;
                            }
                        }
                    });

                    // 立即返回 compact_id，前端通过事件订阅获取进度
                    ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                        "compact_id": compact_id,
                        "status": "pending",
                        "message": "Compact started"
                    }))
                },
                Err(e) => {
                    tracing::error!("[history.compact] Failed to start: {}", e);
                    ServerMessage::error_str(&msg.msg_type, msg.id.clone(), "COMPACT_BUSY", &e)
                }
            }
        },
        Err(_) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid parameters"),
    }
}