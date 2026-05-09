//! External Agent Queue - 外部智能体队列管理（基于 SESSION_ID）
//!
//! 排队 key：SESSION_ID（从 session.yaml 的 custom_env_vars 中获取）
//!
//! 五种操作共享同一个队列：
//! - init（优先执行，不入队）
//! - send
//! - update_context
//! - takeover
//! - status

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use tokio::sync::RwLock;

use crate::error::ExecutorError;

/// 全局 ExternalAgentQueue 单例
static EXTERNAL_AGENT_QUEUE: std::sync::OnceLock<Arc<ExternalAgentQueue>> = std::sync::OnceLock::new();

/// 获取全局 ExternalAgentQueue
pub fn get_external_agent_queue() -> Arc<ExternalAgentQueue> {
    EXTERNAL_AGENT_QUEUE
        .get_or_init(|| Arc::new(ExternalAgentQueue::new()))
        .clone()
}

/// 外部智能体排队管理（基于 SESSION_ID）
pub struct ExternalAgentQueue {
    /// 正在运行的 session: SESSION_ID -> RunningSession
    running: RwLock<HashMap<String, RunningSession>>,
    /// 队列: SESSION_ID -> VecDeque<QueuedRequest>
    queues: RwLock<HashMap<String, VecDeque<QueuedRequest>>>,
}

/// 正在运行的 Session 信息
#[derive(Debug, Clone)]
pub struct RunningSession {
    /// Session ID（排队 key）
    pub session_id: String,
    /// Run ID
    pub run_id: String,
    /// Agent ID
    pub agent_id: String,
    /// Task ID
    pub task_id: String,
    /// 命令类型：send | update_context | takeover | status
    pub command: String,
    /// 启动时间
    pub started_at: Instant,
    /// 取消标志
    pub cancel_flag: Arc<AtomicBool>,
}

/// 队列中的请求
#[derive(Debug, Clone)]
pub struct QueuedRequest {
    /// 请求唯一 ID
    pub request_id: String,
    /// Session ID
    pub session_id: String,
    /// Agent ID
    pub agent_id: String,
    /// Task ID
    pub task_id: String,
    /// 命令类型：send | update_context | takeover | status
    pub command: String,
    /// 入队时间
    pub enqueued_at: Instant,
    /// 取消标志（入队时创建，取消时设置）
    pub cancel_flag: Arc<AtomicBool>,
    /// 原始请求参数（序列化，用于触发下一个请求）
    pub params: serde_json::Value,
}

/// 队列请求信息（用于 API 返回）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueuedRequestInfo {
    /// 请求唯一 ID
    pub request_id: String,
    /// 命令类型：send | update_context | takeover | status
    pub command: String,
    /// 入队时间（毫秒时间戳）
    pub enqueued_at_ms: i64,
    /// 提示摘要（仅 send 有）
    pub prompt_summary: Option<String>,
}

/// 执行结果
#[derive(Debug, Clone)]
pub enum ExecuteResult {
    /// 立即执行（标记为 running）
    Started {
        /// Run ID
        run_id: String,
        /// 取消标志
        cancel_flag: Arc<AtomicBool>,
    },
    /// 排队等待
    Queued {
        /// Queue ID
        queue_id: String,
        /// 取消标志（可用于取消队列中的请求）
        cancel_flag: Arc<AtomicBool>,
    },
}

impl ExternalAgentQueue {
    /// 创建新的队列
    pub fn new() -> Self {
        Self {
            running: RwLock::new(HashMap::new()),
            queues: RwLock::new(HashMap::new()),
        }
    }

    /// 检查 Session 是否正在运行
    pub async fn is_running(&self, session_id: &str) -> bool {
        let running = self.running.read().await;
        running.contains_key(session_id)
    }

    /// 获取 Session 的队列长度
    pub async fn get_queue_length(&self, session_id: &str) -> usize {
        let queues = self.queues.read().await;
        queues.get(session_id).map(|q| q.len()).unwrap_or(0)
    }

    /// 获取正在运行的 Session 信息
    pub async fn get_running_session(&self, session_id: &str) -> Option<RunningSession> {
        let running = self.running.read().await;
        running.get(session_id).cloned()
    }

    /// 尝试执行或入队
    ///
    /// 如果 Session 空闲，返回 Started 并标记为 running
    /// 如果 Session 正在运行，返回 Queued 并入队等待
    pub async fn try_start_or_enqueue(
        &self,
        session_id: &str,
        run_id: &str,
        agent_id: &str,
        task_id: &str,
        command: &str,
        params: serde_json::Value,
    ) -> ExecuteResult {
        // 检查是否正在运行
        if self.is_running(session_id).await {
            // 入队等待
            let queue_id = format!("queue_{}", chrono::Utc::now().timestamp_millis());
            let cancel_flag = Arc::new(AtomicBool::new(false));

            let request = QueuedRequest {
                request_id: queue_id.clone(),
                session_id: session_id.to_string(),
                agent_id: agent_id.to_string(),
                task_id: task_id.to_string(),
                command: command.to_string(),
                enqueued_at: Instant::now(),
                cancel_flag: cancel_flag.clone(),
                params,
            };

            {
                let mut queues = self.queues.write().await;
                queues
                    .entry(session_id.to_string())
                    .or_insert_with(VecDeque::new)
                    .push_back(request);
            }

            tracing::info!(
                "ExternalAgentQueue: session {} busy, queued request {} for command {}",
                session_id, queue_id, command
            );

            ExecuteResult::Queued {
                queue_id,
                cancel_flag,
            }
        } else {
            // 立即执行，标记为 running
            let cancel_flag = Arc::new(AtomicBool::new(false));

            let session = RunningSession {
                session_id: session_id.to_string(),
                run_id: run_id.to_string(),
                agent_id: agent_id.to_string(),
                task_id: task_id.to_string(),
                command: command.to_string(),
                started_at: Instant::now(),
                cancel_flag: cancel_flag.clone(),
            };

            {
                let mut running = self.running.write().await;
                running.insert(session_id.to_string(), session);
            }

            tracing::info!(
                "ExternalAgentQueue: session {} idle, started run {} for command {}",
                session_id, run_id, command
            );

            ExecuteResult::Started {
                run_id: run_id.to_string(),
                cancel_flag,
            }
        }
    }

    /// 标记 Session 执行完成
    ///
    /// 从 running 中移除，并返回队列中的下一个请求（如果有）
    pub async fn mark_completed(&self, session_id: &str) -> Option<QueuedRequest> {
        // 从 running 中移除
        {
            let mut running = self.running.write().await;
            running.remove(session_id);
        }

        tracing::info!(
            "ExternalAgentQueue: session {} completed, checking queue",
            session_id
        );

        // 从队列中取出下一个请求
        let next_request = {
            let mut queues = self.queues.write().await;
            if let Some(queue) = queues.get_mut(session_id) {
                // 找到第一个未被取消的请求
                while let Some(req) = queue.pop_front() {
                    if !req.cancel_flag.load(Ordering::SeqCst) {
                        tracing::info!(
                            "ExternalAgentQueue: dequeued request {} for session {}",
                            req.request_id, session_id
                        );
                        return Some(req);
                    } else {
                        tracing::info!(
                            "ExternalAgentQueue: skipping cancelled request {} for session {}",
                            req.request_id, session_id
                        );
                    }
                }
            }
            None
        };

        // 如果队列已空，清理 entry
        {
            let mut queues = self.queues.write().await;
            if let Some(queue) = queues.get(session_id) {
                if queue.is_empty() {
                    queues.remove(session_id);
                }
            }
        }

        next_request
    }

    /// 取消队列中的请求
    ///
    /// 设置请求的 cancel_flag，在 mark_completed 时会被跳过
    pub async fn cancel_queued_request(&self, request_id: &str) -> bool {
        let queues = self.queues.read().await;

        for (_session_id, queue) in queues.iter() {
            for req in queue.iter() {
                if req.request_id == request_id {
                    req.cancel_flag.store(true, Ordering::SeqCst);
                    tracing::info!(
                        "ExternalAgentQueue: cancelled queued request {}",
                        request_id
                    );
                    return true;
                }
            }
        }

        tracing::warn!(
            "ExternalAgentQueue: request {} not found in queue",
            request_id
        );
        false
    }

    /// 取消正在运行的 Session
    ///
    /// 设置 running session 的 cancel_flag，并从 running 中移除
    /// 返回队列中的下一个请求
    pub async fn cancel_running(&self, session_id: &str) -> Option<QueuedRequest> {
        // 设置 cancel_flag
        {
            let running = self.running.read().await;
            if let Some(session) = running.get(session_id) {
                session.cancel_flag.store(true, Ordering::SeqCst);
                tracing::info!(
                    "ExternalAgentQueue: set cancel flag for running session {}",
                    session_id
                );
            }
        }

        // 从 running 中移除（不等待执行完成）
        {
            let mut running = self.running.write().await;
            running.remove(session_id);
        }

        // 返回队列中的下一个请求
        self.mark_completed(session_id).await
    }

    /// 获取所有正在运行的 Session 列表（用于监控）
    pub async fn list_running(&self) -> Vec<RunningSession> {
        let running = self.running.read().await;
        running.values().cloned().collect()
    }

    /// 通过 run_id 查找 session_id（用于 cancel_by_run_id）
    pub async fn find_session_by_run_id(&self, run_id: &str) -> Option<(String, Arc<AtomicBool>)> {
        let running = self.running.read().await;
        for (session_id, session) in running.iter() {
            if session.run_id == run_id {
                return Some((session_id.clone(), session.cancel_flag.clone()));
            }
        }
        None
    }

    /// 通过 run_id 取消运行中的 session
    /// 返回 true 如果找到并设置了 cancel_flag
    pub async fn cancel_by_run_id(&self, run_id: &str) -> bool {
        if let Some((session_id, cancel_flag)) = self.find_session_by_run_id(run_id).await {
            tracing::info!(
                "ExternalAgentQueue: cancelling run {} (session {})",
                run_id, session_id
            );
            cancel_flag.store(true, Ordering::SeqCst);

            // 从 running 中移除
            {
                let mut running = self.running.write().await;
                running.remove(&session_id);
            }

            // 触发下一个队列请求
            self.mark_completed(&session_id).await;
            return true;
        }
        tracing::warn!("ExternalAgentQueue: run {} not found in running sessions", run_id);
        false
    }

    /// 获取所有队列请求列表（用于监控）
    pub async fn list_queued(&self) -> Vec<QueuedRequest> {
        let queues = self.queues.read().await;
        queues.values().flat_map(|q| q.iter().cloned()).collect()
    }

    /// 获取指定 Session 的队列请求信息（用于 API 返回）
    pub async fn list_queued_for_session(&self, session_id: &str) -> Vec<QueuedRequestInfo> {
        let queues = self.queues.read().await;
        queues.get(session_id)
            .map(|q| q.iter().map(|r| {
                let prompt_summary = if r.command == "send" {
                    r.params.get("prompt")
                        .and_then(|p| p.as_str())
                        .map(|s| {
                            if s.len() > 30 {
                                format!("{}...", &s[..30])
                            } else {
                                s.to_string()
                            }
                        })
                } else {
                    None
                };
                QueuedRequestInfo {
                    request_id: r.request_id.clone(),
                    command: r.command.clone(),
                    enqueued_at_ms: r.enqueued_at.elapsed().as_millis() as i64,
                    prompt_summary,
                }
            }).collect())
            .unwrap_or_default()
    }

    /// 清空某个 Session 的队列
    pub async fn clear_queue(&self, session_id: &str) {
        let mut queues = self.queues.write().await;
        queues.remove(session_id);
        tracing::info!("ExternalAgentQueue: cleared queue for session {}", session_id);
    }

    /// 清空所有队列（用于测试或重置）
    pub async fn clear_all(&self) {
        let mut running = self.running.write().await;
        running.clear();

        let mut queues = self.queues.write().await;
        queues.clear();

        tracing::info!("ExternalAgentQueue: cleared all queues and running sessions");
    }
}

impl Default for ExternalAgentQueue {
    fn default() -> Self {
        Self::new()
    }
}

/// 用于触发队列中下一个请求的回调类型
pub type QueueNextCallback = Arc<dyn Fn(QueuedRequest) + Send + Sync>;