//! runs.subscribe handler.

use crate::run_registry::get_run_registry;
use crate::ws::handler::SubscriptionTracker;
use crate::ws::message::*;

/// runs.subscribe - 订阅 Run 事件
pub async fn handle_runs_subscribe(
    msg: &ClientMessage,
    event_tx: &tokio::sync::mpsc::Sender<crate::run_registry::TaskMessage>,
    subscription_tracker: &SubscriptionTracker,
) -> ServerMessage {
    let params: Result<RunsSubscribeParams, _> = msg.parse_payload();

    match params {
        Ok(p) => {
            let registry = get_run_registry();

            // 检查是否已有 Task 级别订阅
            if subscription_tracker.is_task_subscribed(&p.task_id).await {
                return ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                    "subscribed": true,
                    "message": "Already subscribed at task level"
                }));
            }

            // 尝试订阅特定 agent
            if let Some(mut rx) = registry.subscribe(&p.task_id, &p.agent_id).await {
                let tx = event_tx.clone();
                let task_id = p.task_id.clone();
                let agent_id = p.agent_id.clone();

                tokio::spawn(async move {
                    tracing::info!("Started run event subscription for ({}, {})", task_id, agent_id);
                    while let Ok(event) = rx.recv().await {
                        if tx.send(crate::run_registry::TaskMessage::TraceEvent(event)).await.is_err() {
                            break;
                        }
                    }
                    tracing::info!("Stopped run event subscription for ({}, {})", task_id, agent_id);
                });

                ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                    "subscribed": true
                }))
            } else {
                // Run 不存在，但仍然返回成功（等待 run 启动）
                ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                    "subscribed": true,
                    "message": "Subscription registered, waiting for run to start"
                }))
            }
        }
        Err(_) => ServerMessage::error(&msg.msg_type, msg.id.clone(), ErrorCode::InvalidParams, "Invalid parameters"),
    }
}