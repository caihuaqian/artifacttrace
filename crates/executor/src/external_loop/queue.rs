//! External Agent Queue - 外部智能体队列管理（基于 SESSION_ID）
//!
//! 排队 key：SESSION_ID（从 session.yaml 的 custom_env_vars 中获取）
//!
//! 与 RunRegistry 行为一致：
//! - enqueue_only(): 直接入队，不判断 busy/idle
//! - dequeue_if_idle(): scheduler worker 后台取出执行
//! - 使用 Notify 唤醒 scheduler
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
use tokio::sync::{RwLock, Notify};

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
    /// 唤醒 scheduler 的 Notify（使用 Arc 包装以便共享）
    wakeup: Arc<Notify>,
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
    /// 调用者 agent ID（用于 return run）
    pub parent_agent_id: Option<String>,
    /// 调用者 run ID（用于 return run）
    pub parent_run_id: Option<String>,
    /// 调度深度（用于 return run）
    pub depth: u32,
    /// 根 run ID（用于继承）
    pub root_run_id: Option<String>,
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
    /// 调用者 agent ID（用于 return run）
    pub parent_agent_id: Option<String>,
    /// 调用者 run ID（用于 return run 的 parent_run_id）
    pub parent_run_id: Option<String>,
    /// 调度深度（用于 return run 的 depth）
    pub depth: u32,
    /// 根 run ID（用于继承）
    pub root_run_id: Option<String>,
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

impl ExternalAgentQueue {
    /// 创建新的队列
    pub fn new() -> Self {
        Self {
            running: RwLock::new(HashMap::new()),
            queues: RwLock::new(HashMap::new()),
            wakeup: Arc::new(Notify::new()),
        }
    }

    /// 获取 Notify（用于 scheduler 监听）
    /// 返回 Arc<Notify> 以便在多个 scheduler 间共享
    pub fn get_notify(&self) -> Arc<Notify> {
        self.wakeup.clone()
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

    /// 直接入队（与 RunRegistry.enqueue_only 行为一致）
    ///
    /// 不判断 busy/idle，直接入队，由 scheduler worker 后台处理
    pub async fn enqueue_only(
        &self,
        session_id: &str,
        agent_id: &str,
        task_id: &str,
        command: &str,
        params: serde_json::Value,
        parent_agent_id: Option<&str>,
        parent_run_id: Option<&str>,
        depth: u32,
        root_run_id: Option<&str>,
    ) -> String {
        let queue_id = format!("queue_{}", chrono::Utc::now().timestamp_millis());
        let cancel_flag = Arc::new(AtomicBool::new(false));

        let request = QueuedRequest {
            request_id: queue_id.clone(),
            session_id: session_id.to_string(),
            agent_id: agent_id.to_string(),
            task_id: task_id.to_string(),
            command: command.to_string(),
            enqueued_at: Instant::now(),
            cancel_flag,
            params,
            parent_agent_id: parent_agent_id.map(|s| s.to_string()),
            parent_run_id: parent_run_id.map(|s| s.to_string()),
            depth,
            root_run_id: root_run_id.map(|s| s.to_string()),
        };

        {
            let mut queues = self.queues.write().await;
            queues
                .entry(session_id.to_string())
                .or_insert_with(VecDeque::new)
                .push_back(request);
        }

        tracing::info!(
            "ExternalAgentQueue: enqueued request {} for session {}, command {}, depth={}",
            queue_id, session_id, command, depth
        );

        // 唤醒 scheduler
        self.wakeup.notify_one();

        queue_id
    }

    /// 尝试从队列取出请求（仅当 session 空闲时）
    ///
    /// 与 RunRegistry.try_dequeue_if_idle 行为一致
    pub async fn dequeue_if_idle(&self, session_id: &str) -> Option<QueuedRequest> {
        if self.is_running(session_id).await {
            return None;
        }
        self.dequeue(session_id).await
    }

    /// 从队列中取出下一个请求（不判断 idle）
    pub async fn dequeue(&self, session_id: &str) -> Option<QueuedRequest> {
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

        // 如果队列已空，清理 entry
        if let Some(queue) = queues.get(session_id) {
            if queue.is_empty() {
                queues.remove(session_id);
            }
        }

        None
    }

    /// 标记 Session 开始执行
    ///
    /// 由 scheduler worker 调用，在执行前标记
    pub async fn mark_started(&self, request: &QueuedRequest, run_id: &str) -> Arc<AtomicBool> {
        let cancel_flag = Arc::new(AtomicBool::new(false));

        let session = RunningSession {
            session_id: request.session_id.clone(),
            run_id: run_id.to_string(),
            agent_id: request.agent_id.clone(),
            task_id: request.task_id.clone(),
            command: request.command.clone(),
            started_at: Instant::now(),
            cancel_flag: cancel_flag.clone(),
            parent_agent_id: request.parent_agent_id.clone(),
            parent_run_id: request.parent_run_id.clone(),
            depth: request.depth,
            root_run_id: request.root_run_id.clone(),
        };

        {
            let mut running = self.running.write().await;
            running.insert(request.session_id.clone(), session);
        }

        tracing::info!(
            "ExternalAgentQueue: session {} started run {} for command {}",
            request.session_id, run_id, request.command
        );

        cancel_flag
    }

    /// 标记 Session 执行完成
    ///
    /// 从 running 中移除，并唤醒 scheduler 检查下一个请求
    pub async fn mark_completed(&self, session_id: &str) -> Option<QueuedRequest> {
        // 从 running 中移除
        {
            let mut running = self.running.write().await;
            running.remove(session_id);
        }

        tracing::info!(
            "ExternalAgentQueue: session {} completed, waking up scheduler",
            session_id
        );

        // 唤醒 scheduler 检查队列
        self.wakeup.notify_one();

        // 不再自动返回下一个请求，由 scheduler 处理
        None
    }

    /// 取消队列中的请求
    ///
    /// 设置请求的 cancel_flag，在 dequeue 时会被跳过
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
    pub async fn cancel_running(&self, session_id: &str) {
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

        // 唤醒 scheduler
        self.wakeup.notify_one();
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

            // 唤醒 scheduler
            self.wakeup.notify_one();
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
                            // 使用字符安全的截取方法
                            if s.chars().count() > 30 {
                                let truncated: String = s.chars().take(30).collect();
                                format!("{}...", truncated)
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

    /// 获取所有 session 的队列（用于 scheduler 遍历）
    pub async fn get_all_session_queues(&self) -> Vec<String> {
        let queues = self.queues.read().await;
        queues.keys().cloned().collect()
    }

    /// 取出任意一个可执行的队列项（原子操作）
    ///
    /// 与 RunRegistry.dequeue_and_pre_register 行为一致
    /// 返回: (QueuedRequest, run_id, cancel_flag)
    pub async fn dequeue_and_pre_register(&self) -> Option<(QueuedRequest, String, Arc<AtomicBool>)> {
        let mut queues = self.queues.write().await;
        let mut running = self.running.write().await;

        // 找到第一个 idle 且有队列的 session
        for (session_id, queue) in queues.iter_mut() {
            // 检查是否正在运行
            if running.contains_key(session_id) {
                continue;
            }

            // 找到第一个未被取消的请求
            while let Some(req) = queue.pop_front() {
                if !req.cancel_flag.load(Ordering::SeqCst) {
                    // 生成 run_id
                    let run_id = format!("run_{}_{}",
                        chrono::Utc::now().format("%Y%m%d_%H%M%S"),
                        format!("{:04x}", rand::random::<u16>())
                    );

                    // 标记为 running
                    let cancel_flag = Arc::new(AtomicBool::new(false));
                    let session = RunningSession {
                        session_id: req.session_id.clone(),
                        run_id: run_id.clone(),
                        agent_id: req.agent_id.clone(),
                        task_id: req.task_id.clone(),
                        command: req.command.clone(),
                        started_at: Instant::now(),
                        cancel_flag: cancel_flag.clone(),
                        parent_agent_id: req.parent_agent_id.clone(),
                        parent_run_id: req.parent_run_id.clone(),
                        depth: req.depth,
                        root_run_id: req.root_run_id.clone(),
                    };
                    running.insert(session_id.clone(), session);

                    tracing::info!(
                        "ExternalAgentQueue: atomically dequeued and started request {} for session {}, run_id={}",
                        req.request_id, session_id, run_id
                    );

                    return Some((req, run_id, cancel_flag));
                } else {
                    tracing::info!(
                        "ExternalAgentQueue: skipping cancelled request {}",
                        req.request_id
                    );
                }
            }
        }

        // 清理空队列
        queues.retain(|_, q| !q.is_empty());

        None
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