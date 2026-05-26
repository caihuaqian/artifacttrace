//! WebSocket 处理器
//!
//! JSON-RPC 风格的消息处理，支持订阅模式

use actix_ws::{Message, Session};
use actix_web::web;
use futures_util::StreamExt;
use std::time::{Duration, Instant};
use tokio::time::interval;
use tokio::sync::{mpsc, broadcast};
use std::collections::HashSet;
use std::sync::Arc;
use tokio::sync::RwLock;
use artifacttrace_core::TraceEventType;

use crate::ws::message::*;
use crate::ws::methods::*;
use crate::ws::methods::run::handle_runs_with_sub;
use crate::ws::methods::agent::handle_agents_with_sub;
use crate::ws::methods::trace::handle_trace;
use crate::run_registry::TaskMessage;

/// 心跳超时时间（秒）- 后端兜底，正常情况由前端主动心跳
const HEARTBEAT_TIMEOUT_SECS: u64 = 180;
/// 心跳间隔（秒）- 后端发送 ping 的间隔（用于兜底检测）
const HEARTBEAT_INTERVAL_SECS: u64 = 60;

/// 订阅追踪器 - 防止同一 WebSocket 连接重复订阅
#[derive(Clone)]
pub struct SubscriptionTracker {
    /// 已订阅的 task_id 集合（task 级别订阅）
    task_subscriptions: Arc<RwLock<HashSet<String>>>,
    /// 已订阅的 (task_id, agent_id) 集合（run 级别订阅）
    run_subscriptions: Arc<RwLock<HashSet<(String, String)>>>,
}

impl SubscriptionTracker {
    pub fn new() -> Self {
        Self {
            task_subscriptions: Arc::new(RwLock::new(HashSet::new())),
            run_subscriptions: Arc::new(RwLock::new(HashSet::new())),
        }
    }

    /// 检查 task 是否已订阅（task 级别）
    pub async fn is_task_subscribed(&self, task_id: &str) -> bool {
        let subs = self.task_subscriptions.read().await;
        subs.contains(task_id)
    }

    /// 添加 task 级别订阅，返回 true 如果是新订阅
    pub async fn try_subscribe_task(&self, task_id: &str) -> bool {
        let mut subs = self.task_subscriptions.write().await;
        if subs.contains(task_id) {
            tracing::debug!("Already subscribed to task {}", task_id);
            false
        } else {
            subs.insert(task_id.to_string());
            tracing::debug!("New task subscription to {}", task_id);
            true
        }
    }

    /// 移除 task 级别订阅
    pub async fn unsubscribe_task(&self, task_id: &str) {
        let mut subs = self.task_subscriptions.write().await;
        subs.remove(task_id);
        tracing::debug!("Unsubscribed from task {}", task_id);
    }

    /// 检查是否应该跳过 run 级别订阅（如果已订阅 task 级别）
    /// 返回 true 表示可以订阅，false 表示应该跳过（因为已有 task 级别订阅）
    pub async fn should_subscribe_run(&self, task_id: &str, agent_id: &str) -> bool {
        // 如果已经订阅了 task 级别，则跳过 run 级别订阅
        if self.is_task_subscribed(task_id).await {
            tracing::debug!(
                "Skipping run-level subscribe ({}, {}) - already covered by task subscription",
                task_id, agent_id
            );
            return false;
        }

        // 检查是否已经订阅了这个特定的 run
        let key = (task_id.to_string(), agent_id.to_string());
        let mut subs = self.run_subscriptions.write().await;
        if subs.contains(&key) {
            tracing::debug!("Already subscribed to run ({}, {})", task_id, agent_id);
            false
        } else {
            subs.insert(key);
            tracing::debug!("New run subscription to ({}, {})", task_id, agent_id);
            true
        }
    }

    /// 检查是否已订阅 run（旧方法，保持兼容）
    pub async fn try_subscribe(&self, task_id: &str, agent_id: &str) -> bool {
        self.should_subscribe_run(task_id, agent_id).await
    }

    /// 移除 run 级别订阅
    pub async fn unsubscribe(&self, task_id: &str, agent_id: &str) {
        let key = (task_id.to_string(), agent_id.to_string());
        let mut subs = self.run_subscriptions.write().await;
        subs.remove(&key);
        tracing::debug!("Unsubscribed from ({}, {})", task_id, agent_id);
    }
}

/// WebSocket 连接入口
pub async fn ws_index(
    req: actix_web::HttpRequest,
    body: web::Payload,
) -> Result<actix_web::HttpResponse, actix_web::Error> {
    tracing::info!("WebSocket connection request from {:?}", req.peer_addr());

    // 升级 HTTP 到 WebSocket
    let (response, session, msg_stream) = actix_ws::handle(&req, body)?;

    // 启动 WebSocket 处理任务
    actix_web::rt::spawn(ws_handler(session, msg_stream));

    Ok(response)
}

/// WebSocket 处理主逻辑
async fn ws_handler(
    mut session: Session,
    mut msg_stream: actix_ws::MessageStream,
) {
    tracing::info!("WebSocket session started");

    // 发送连接确认
    let session_id = uuid::Uuid::new_v4().to_string();
    let connected_msg = ServerMessage::connected(&session_id);

    if let Ok(json) = connected_msg.to_json() {
        if session.text(json).await.is_err() {
            tracing::error!("Failed to send connected message");
            return;
        }
    }

    tracing::info!("Session {} connected", session_id);

    // 事件聚合通道：所有订阅的事件都发送到这里
    let (event_tx, mut event_rx) = mpsc::channel::<TaskMessage>(256);

    // 订阅追踪器
    let subscription_tracker = SubscriptionTracker::new();

    // 订阅 OAuth 事件广播
    let mut oauth_rx = crate::oauth_event::subscribe_oauth_events();

    // 心跳定时器
    let mut heartbeat = interval(Duration::from_secs(HEARTBEAT_INTERVAL_SECS));
    let mut last_pong = Instant::now();

    loop {
        // 创建 OAuth 事件的 future
        let oauth_future = async {
            if let Some(ref mut rx) = oauth_rx {
                rx.recv().await.ok()
            } else {
                // 如果没有订阅，返回 pending 永不完成
                std::future::pending::<Option<crate::oauth_event::OAuthProviderReady>>().await
            }
        };

        // 使用 biased 模式确保心跳检测能执行，不会被大量事件饿死
        tokio::select! {
            biased;

            // 优先检测心跳超时（兜底机制）
            _ = heartbeat.tick() => {
                let elapsed = last_pong.elapsed();
                if elapsed > Duration::from_secs(HEARTBEAT_TIMEOUT_SECS) {
                    tracing::warn!(
                        "WebSocket heartbeat timeout ({}s > {}s), closing connection for session {}",
                        elapsed.as_secs(),
                        HEARTBEAT_TIMEOUT_SECS,
                        session_id
                    );
                    break;
                }
                // 后端不再主动发 ping，由前端负责心跳
            }

            // 处理 OAuth Provider Ready 事件
            Some(provider) = oauth_future => {
                tracing::info!("Session {} received OAuth provider ready: {}", session_id, provider.provider_name);
                let server_msg = ServerMessage::event("oauth-provider-ready", serde_json::to_value(&provider).unwrap_or(serde_json::Value::Null));
                if let Ok(json) = server_msg.to_json() {
                    if session.text(json).await.is_err() {
                        tracing::error!("Failed to send oauth-provider-ready event");
                    }
                }
            }

            // 处理客户端消息
            msg = msg_stream.next() => {
                match msg {
                    Some(Ok(msg)) => {
                        if !handle_message(&mut session, msg, &event_tx, &subscription_tracker, &mut last_pong).await {
                            break;
                        }
                    }
                    Some(Err(e)) => {
                        tracing::error!("WebSocket error: {}", e);
                        break;
                    }
                    None => break,
                }
            }

            // 处理订阅事件
            event = event_rx.recv() => {
                if let Some(msg) = event {
                    // 根据 TaskMessage 类型构造不同的 ServerMessage
                    let server_msg = match msg {
                        TaskMessage::TraceEvent(event) => {
                            ServerMessage::event(EVT_RUN_EVENT, serde_json::to_value(&event).unwrap_or(serde_json::Value::Null))
                        }
                        TaskMessage::HistoryStats(stats) => {
                            ServerMessage::event(EVT_TASK_HISTORY_STATS_UPDATED, serde_json::to_value(&stats).unwrap_or(serde_json::Value::Null))
                        }
                        TaskMessage::RunDeleted(deleted) => {
                            ServerMessage::event(EVT_RUN_DELETED, serde_json::to_value(&deleted).unwrap_or(serde_json::Value::Null))
                        }
                        TaskMessage::RawEvent(raw) => {
                            // Raw JSON event from external agent operations
                            // Use the "type" field from the JSON if present, otherwise use generic event type
                            let event_type = raw.get("type")
                                .and_then(|t| t.as_str())
                                .unwrap_or("raw_event")
                                .to_string();  // Clone the string before moving raw
                            ServerMessage::event(&event_type, raw)
                        }
                    };
                    if let Ok(json) = server_msg.to_json() {
                        if session.text(json).await.is_err() {
                            tracing::error!("Failed to send event");
                            break;
                        }
                    }
                }
            }
        }
    }

    // 关闭连接
    let _ = session.close(None).await;
    tracing::info!("Session {} closed", session_id);
}

/// 处理单条消息
async fn handle_message(
    session: &mut Session,
    msg: Message,
    event_tx: &mpsc::Sender<TaskMessage>,
    subscription_tracker: &SubscriptionTracker,
    last_pong: &mut Instant,
) -> bool {
    match msg {
        Message::Text(text) => {
            tracing::debug!("Received text: {}", text);

            // 收到任何消息都更新活跃时间（前端心跳或普通请求都算）
            *last_pong = Instant::now();

            // 解析消息
            match serde_json::from_str::<ClientMessage>(&text) {
                Ok(client_msg) => {
                    let response = dispatch_message(&client_msg, event_tx, subscription_tracker).await;

                    if let Ok(json) = response.to_json() {
                        if session.text(json).await.is_err() {
                            tracing::error!("Failed to send response");
                        }
                    }
                }
                Err(e) => {
                    tracing::warn!("Failed to parse message: {}", e);
                    let error_msg = ServerMessage::error_str("unknown", None, ErrorCode::InvalidMessage.as_str(), &format!("Failed to parse message: {}", e));
                    if let Ok(json) = error_msg.to_json() {
                        let _ = session.text(json).await;
                    }
                }
            }
            true
        }

        Message::Ping(bytes) => {
            let _ = session.pong(&bytes).await;
            true
        }

        Message::Pong(_) => {
            *last_pong = Instant::now();
            tracing::trace!("Received pong");
            true
        }

        Message::Close(reason) => {
            tracing::info!("Client requested close: {:?}", reason);
            false
        }

        Message::Binary(data) => {
            tracing::debug!("Received binary data: {} bytes", data.len());
            true
        }

        Message::Continuation(_) => {
            tracing::warn!("Continuation messages not supported");
            true
        }

        Message::Nop => true,
    }
}

/// 消息路由分发
async fn dispatch_message(
    msg: &ClientMessage,
    event_tx: &mpsc::Sender<TaskMessage>,
    subscription_tracker: &SubscriptionTracker,
) -> ServerMessage {
    // ping 消息不打印 INFO，改为 DEBUG
    if msg.msg_type == "ping" {
        tracing::debug!("Dispatching message: type={}, id={:?}", msg.msg_type, msg.id);
    } else {
        tracing::info!("Dispatching message: type={}, id={:?}", msg.msg_type, msg.id);
    }

    let msg_type = msg.msg_type.as_str();

    // 根据消息类型前缀分发
    if msg_type.starts_with("tasks.") {
        handle_tasks(msg, event_tx, subscription_tracker).await
    } else if msg_type.starts_with("agents.") {
        handle_agents_with_sub(msg, event_tx, subscription_tracker).await
    } else if msg_type.starts_with("settings.") {
        handle_settings(msg).await
    } else if msg_type.starts_with("runs.") {
        handle_runs_with_sub(msg, event_tx, subscription_tracker).await
    } else if msg_type.starts_with("steps.") {
        ServerMessage::error_str(msg_type, msg.id.clone(), ErrorCode::MethodNotFound.as_str(), "steps methods not implemented yet")
    } else if msg_type.starts_with("artifacts.") {
        handle_artifacts(msg).await
    } else if msg_type.starts_with("trace.") {
        handle_trace(msg).await
    } else if msg_type.starts_with("tools.") {
        handle_tools(msg, event_tx).await
    } else if msg_type.starts_with("history.") {
        handle_history(msg, event_tx).await
    } else if msg_type.starts_with("external_agents.") {
        handle_external_agents(msg).await
    } else if msg_type == MSG_HELLO || msg_type == MSG_PING {
        handle_system(msg).await
    } else {
        ServerMessage::error_str(msg_type, msg.id.clone(), ErrorCode::MethodNotFound.as_str(), &format!("Unknown method: {}", msg_type))
    }
}