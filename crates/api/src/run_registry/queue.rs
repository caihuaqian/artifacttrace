//! Queue operations for run registry

use std::collections::{HashMap, VecDeque};

use super::{EnqueueResult, QueuedRunRequest, RunRegistry, RunningRun};
use crate::ws::methods::run::utils;
use artifacttrace_core::TraceEvent;

impl RunRegistry {
    // ========================================================================
    // 队列相关方法
    // ========================================================================

    /// 内部入队方法
    pub(super) async fn enqueue_internal(&self, task_id: &str, agent_id: &str, request: crate::ws::message::RunsStartParams) -> String {
        let key = (task_id.to_string(), agent_id.to_string());
        let queue_id = format!("queue-{}", chrono::Utc::now().timestamp_millis());

        let queued_request = QueuedRunRequest {
            queue_id: queue_id.clone(),
            request,
            enqueued_at: chrono::Utc::now().timestamp_millis(),
        };

        let mut queues = self.agent_queues.write().await;
        let queue = queues.entry(key).or_insert_with(VecDeque::new);
        queue.push_back(queued_request);

        tracing::info!("Enqueued request for ({}, {}), queue_id={}", task_id, agent_id, queue_id);
        queue_id
    }

    /// 将请求加入队列
    pub async fn enqueue(&self, task_id: &str, agent_id: &str, request: crate::ws::message::RunsStartParams) -> String {
        let queue_id = self.enqueue_internal(task_id, agent_id, request).await;
        self.wakeup.notify_one();
        queue_id
    }

    /// 将请求加入队列（不检查 agent 是否忙碌）
    pub async fn enqueue_only(&self, task_id: &str, agent_id: &str, request: crate::ws::message::RunsStartParams) -> String {
        let key = (task_id.to_string(), agent_id.to_string());
        let queue_id = format!("queue-{}", chrono::Utc::now().timestamp_millis());

        // 先提取 prompt_summary（在移动 request 之前）
        let prompt_summary = utils::extract_prompt_summary(&request.inputs);

        let queued_request = QueuedRunRequest {
            queue_id: queue_id.clone(),
            request,
            enqueued_at: chrono::Utc::now().timestamp_millis(),
        };

        let mut queues = self.agent_queues.write().await;
        let queue = queues.entry(key.clone()).or_insert_with(VecDeque::new);
        queue.push_back(queued_request);

        tracing::info!("Enqueued request (enqueue_only) for ({}, {}), queue_id={}", task_id, agent_id, queue_id);
        drop(queues);

        // 发送 run_queued 事件通知前端
        let queued_event = TraceEvent::run_queued(&queue_id, task_id, agent_id, &prompt_summary);
        self.publish(task_id, agent_id, queued_event).await;

        self.wakeup.notify_one();
        queue_id
    }

    /// 原子操作：检查是否忙碌并入队
    pub async fn check_and_enqueue(&self, task_id: &str, agent_id: &str, request: crate::ws::message::RunsStartParams) -> EnqueueResult {
        let key = (task_id.to_string(), agent_id.to_string());

        let runs = self.runs.read().await;
        if runs.contains_key(&key) {
            drop(runs);
            let queue_id = self.enqueue_internal(task_id, agent_id, request).await;
            EnqueueResult::Queued { queue_id }
        } else {
            drop(runs);
            EnqueueResult::StartImmediately
        }
    }

    /// 原子操作：先入队，再尝试出队启动
    pub async fn enqueue_and_try_start(&self, task_id: &str, agent_id: &str, request: crate::ws::message::RunsStartParams) -> EnqueueResult {
        let queue_id = self.enqueue_internal(task_id, agent_id, request).await;

        let key = (task_id.to_string(), agent_id.to_string());
        let runs = self.runs.write().await;

        if runs.contains_key(&key) {
            drop(runs);
            EnqueueResult::Queued { queue_id }
        } else {
            drop(runs);

            let mut queues = self.agent_queues.write().await;
            if let Some(queue) = queues.get_mut(&key) {
                if let Some(front) = queue.front() {
                    if front.queue_id == queue_id {
                        queue.pop_front();
                        if queue.is_empty() {
                            queues.remove(&key);
                        }
                        tracing::info!("Dequeued for immediate start: ({}, {}), queue_id={}", task_id, agent_id, queue_id);
                        return EnqueueResult::StartImmediately;
                    }
                }
            }

            EnqueueResult::Queued { queue_id }
        }
    }

    /// 尝试从队列取出请求（仅当 agent 空闲时）
    pub async fn try_dequeue_if_idle(&self, task_id: &str, agent_id: &str) -> Option<QueuedRunRequest> {
        if self.is_running(task_id, agent_id).await {
            return None;
        }
        self.dequeue(task_id, agent_id).await
    }

    /// 从队列中取出下一个请求
    pub async fn dequeue(&self, task_id: &str, agent_id: &str) -> Option<QueuedRunRequest> {
        let key = (task_id.to_string(), agent_id.to_string());
        let mut queues = self.agent_queues.write().await;

        if let Some(queue) = queues.get_mut(&key) {
            let item = queue.pop_front();
            if let Some(ref req) = item {
                tracing::info!("Dequeued request for ({}, {}), queue_id={}", task_id, agent_id, req.queue_id);
            }
            if queue.is_empty() {
                queues.remove(&key);
            }
            item
        } else {
            None
        }
    }

    /// 获取队列长度
    pub async fn get_queue_length(&self, task_id: &str, agent_id: &str) -> usize {
        let key = (task_id.to_string(), agent_id.to_string());
        let queues = self.agent_queues.read().await;
        queues.get(&key).map(|q| q.len()).unwrap_or(0)
    }

    /// 获取队列内容
    pub async fn get_queue(&self, task_id: &str, agent_id: Option<&str>) -> Vec<QueuedRunRequest> {
        let queues = self.agent_queues.read().await;
        let mut result = Vec::new();

        if let Some(aid) = agent_id {
            let key = (task_id.to_string(), aid.to_string());
            if let Some(queue) = queues.get(&key) {
                result.extend(queue.iter().cloned());
            }
        } else {
            for ((tid, _), queue) in queues.iter() {
                if tid == task_id {
                    result.extend(queue.iter().cloned());
                }
            }
        }

        result
    }

    /// 取消队列中的请求
    pub async fn cancel_queued(&self, queue_id: &str) -> bool {
        let mut queues = self.agent_queues.write().await;

        for (_, queue) in queues.iter_mut() {
            if let Some(pos) = queue.iter().position(|item| item.queue_id == queue_id) {
                queue.remove(pos);
                tracing::info!("Cancelled queued request: {}", queue_id);
                return true;
            }
        }

        false
    }

    /// 清空队列
    pub async fn clear_queue(&self, task_id: &str, agent_id: Option<&str>) -> usize {
        let mut queues = self.agent_queues.write().await;

        if let Some(aid) = agent_id {
            let key = (task_id.to_string(), aid.to_string());
            if let Some(queue) = queues.remove(&key) {
                let count = queue.len();
                tracing::info!("Cleared queue for ({}, {}): {} items", task_id, aid, count);
                return count;
            }
        } else {
            let keys_to_remove: Vec<_> = queues.keys()
                .filter(|(tid, _)| tid == task_id)
                .cloned()
                .collect();

            let mut total = 0;
            for key in keys_to_remove {
                if let Some(queue) = queues.remove(&key) {
                    total += queue.len();
                }
            }
            tracing::info!("Cleared all queues for task {}: {} items", task_id, total);
            return total;
        }

        0
    }

    /// 获取 task 下所有 agent 的队列状态
    pub async fn get_all_queues_for_task(&self, task_id: &str) -> HashMap<String, Vec<serde_json::Value>> {
        let queues = self.agent_queues.read().await;
        let mut result: HashMap<String, Vec<serde_json::Value>> = HashMap::new();

        for ((tid, aid), queue) in queues.iter() {
            if tid == task_id {
                let items: Vec<serde_json::Value> = queue.iter().map(|item| {
                    let prompt_summary = item.request.inputs
                        .as_ref()
                        .and_then(|v| v.get("prompt"))
                        .and_then(|p| p.as_str())
                        .unwrap_or("(no prompt)")
                        .to_string();

                    serde_json::json!({
                        "queue_id": item.queue_id,
                        "task_id": tid,
                        "agent_id": aid,
                        "enqueued_at": item.enqueued_at,
                        "prompt_summary": prompt_summary,
                        "depth": item.request.depth,
                    })
                }).collect();

                if !items.is_empty() {
                    result.insert(aid.clone(), items);
                }
            }
        }

        result
    }

    /// 取出任意一个可执行的队列项，并预注册（原子操作）
    pub async fn dequeue_and_pre_register(&self) -> Option<(String, String, QueuedRunRequest, String, tokio::sync::broadcast::Sender<TraceEvent>, std::sync::Arc<std::sync::atomic::AtomicBool>, std::sync::Arc<artifacttrace_trace::FileTracer>)> {
        let mut queues = self.agent_queues.write().await;
        let mut runs = self.runs.write().await;

        // Filter keys that are ready: not running AND not compacting
        let ready_keys: Vec<(String, String)> = queues.iter()
            .filter(|((task_id, agent_id), _)| {
                // Check if this agent is running
                let agent_running = runs.contains_key(&(task_id.clone(), agent_id.clone()));
                // Check if task is compacting
                let compact_running = runs.contains_key(&(task_id.clone(), "compact".to_string()));
                !agent_running && !compact_running
            })
            .filter(|(_, queue)| !queue.is_empty())
            .map(|((task_id, agent_id), _)| (task_id.clone(), agent_id.clone()))
            .collect();

        if ready_keys.is_empty() {
            return None;
        }

        let (task_id, agent_id) = &ready_keys[0];
        let key = (task_id.clone(), agent_id.clone());

        let queue = queues.get_mut(&key).unwrap();
        let req = queue.pop_front().unwrap();

        if queue.is_empty() {
            queues.remove(&key);
        }

        let run_id = utils::generate_run_id();
        let (tx, cancelled, tracer) = self.create_run_resources_internal(&task_id, &run_id);

        runs.insert(key.clone(), RunningRun {
            run_id: run_id.clone(),
            task_id: task_id.clone(),
            agent_id: agent_id.clone(),
            event_tx: tx.clone(),
            history: Vec::new(),
            cancelled: cancelled.clone(),
            tracer: tracer.clone(),
            current_tool_call_id: None,
            pending_side_effects: HashMap::new(),
            streaming_content: String::new(),
            compact_state: None,  // Normal run
            call_from: None,
            parent_run_id: None,
            root_run_id: None,
            depth: 0,
            run_mode: None,
            parent_agent_id: None,
            callagent_count: 0,
        });

        tracing::info!("Atomically dequeued and pre-registered run {} for ({}, {}), queue_id={}", run_id, task_id, agent_id, req.queue_id);

        drop(runs);
        drop(queues);

        self.setup_forwarding_for_new_run(&task_id, &agent_id, &run_id, &tx).await;

        Some((task_id.clone(), agent_id.clone(), req, run_id, tx, cancelled, tracer))
    }
}