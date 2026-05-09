//! 运行注册表 - 管理正在运行的 Run
//!
//! 使用 tokio::sync::broadcast 实现事件发布订阅
//! 使用 TraceEvent 作为统一事件类型

mod compact;
mod queue;
mod side_effects;
mod trace_repair;
mod types;

pub use compact::*;
pub use side_effects::*;
pub use trace_repair::*;
pub use types::*;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use artifacttrace_executor::get_external_agent_queue;

use artifacttrace_core::{DataType, DpmlHead, SideEffectType, TraceEvent, TraceEventType, DpmlTail, DpmlDataRef};
use artifacttrace_executor::get_tool_context_registry;
use artifacttrace_indexer::{ArtifactStore, trace_parser};
use artifacttrace_trace::{FileTracer, Tracer};
use tokio::sync::{broadcast, mpsc, Notify};
use tracing::{info, warn};

/// 全局运行注册表
pub struct RunRegistry {
    /// (task_id, agent_id) -> RunningRun
    pub(super) runs: tokio::sync::RwLock<HashMap<(String, String), RunningRun>>,
    /// task_id -> Vec<TaskSubscriber>
    pub(super) task_subscribers: tokio::sync::RwLock<HashMap<String, Vec<TaskSubscriber>>>,
    /// workspace root path
    pub(super) workspace_root: PathBuf,
    /// 队列：(task_id, agent_id) -> VecDeque<QueuedRunRequest>
    pub(super) agent_queues: tokio::sync::RwLock<HashMap<(String, String), std::collections::VecDeque<QueuedRunRequest>>>,
    /// wakeup 通知器
    pub(super) wakeup: Arc<Notify>,
}

impl RunRegistry {
    pub fn new() -> Self {
        Self {
            runs: tokio::sync::RwLock::new(HashMap::new()),
            task_subscribers: tokio::sync::RwLock::new(HashMap::new()),
            workspace_root: PathBuf::new(),
            agent_queues: tokio::sync::RwLock::new(HashMap::new()),
            wakeup: Arc::new(Notify::new()),
        }
    }

    pub fn with_workspace_root(workspace_root: PathBuf) -> Self {
        Self {
            runs: tokio::sync::RwLock::new(HashMap::new()),
            task_subscribers: tokio::sync::RwLock::new(HashMap::new()),
            workspace_root,
            agent_queues: tokio::sync::RwLock::new(HashMap::new()),
            wakeup: Arc::new(Notify::new()),
        }
    }

    pub fn get_wakeup(&self) -> Arc<Notify> {
        self.wakeup.clone()
    }

    pub fn wakeup_scheduler(&self) {
        self.wakeup.notify_one();
    }

    /// 获取 trace 文件路径
    fn get_trace_path(&self, task_id: &str, run_id: &str) -> PathBuf {
        if task_id.starts_with("agent:") {
            let agent_id = &task_id[6..];
            self.workspace_root.join("agents").join(agent_id).join("run").join(run_id).join("trace.jsonl")
        } else {
            self.workspace_root.join("tasks").join(task_id).join(".at").join("run").join(run_id).join("trace.jsonl")
        }
    }

    /// 创建 run 资源
    async fn create_run_resources(&self, task_id: &str, run_id: &str) -> (broadcast::Sender<TraceEvent>, Arc<AtomicBool>, Arc<FileTracer>) {
        let (tx, _) = broadcast::channel(256);
        let cancelled = Arc::new(AtomicBool::new(false));
        let trace_path = self.get_trace_path(task_id, run_id);
        (tx, cancelled, Arc::new(FileTracer::new(trace_path)))
    }

    /// 创建 run 资源（内部方法）
    pub(super) fn create_run_resources_internal(&self, task_id: &str, run_id: &str) -> (broadcast::Sender<TraceEvent>, Arc<AtomicBool>, Arc<FileTracer>) {
        let (tx, _) = broadcast::channel(256);
        let cancelled = Arc::new(AtomicBool::new(false));
        let trace_path = self.get_trace_path(task_id, run_id);
        (tx, cancelled, Arc::new(FileTracer::new(trace_path)))
    }

    // ========================================================================
    // 注册
    // ========================================================================

    /// 直接发送事件到 task subscribers（不需要 run 在 runs 中存在）
    /// 用于 run_queued 等入队事件
    async fn publish_event_to_task(&self, task_id: &str, event: TraceEvent) {
        let subscribers = self.task_subscribers.read().await;
        if let Some(subs) = subscribers.get(task_id) {
            for sub in subs {
                let _ = sub.event_tx.try_send(TaskMessage::TraceEvent(event.clone()));
            }
        }
    }

    pub async fn try_start_or_enqueue(
        &self,
        task_id: &str,
        agent_id: &str,
        run_id: &str,
        request: crate::ws::message::RunsStartParams,
    ) -> EnqueueResult {
        // Check if task is compacting first
        let compact_key = (task_id.to_string(), "compact".to_string());
        let agent_key = (task_id.to_string(), agent_id.to_string());

        let mut runs = self.runs.write().await;

        // Check if compact is truly running (not completed/failed)
        let compact_running = runs.get(&compact_key)
            .map(|r| {
                r.compact_state.as_ref()
                    .map(|s| s.status != CompactStatus::Completed && s.status != CompactStatus::Failed)
                    .unwrap_or(true)
            })
            .unwrap_or(false);

        // 1. If compact is running, queue the request
        if compact_running {
            let prompt_summary = request.inputs.as_ref()
                .and_then(|v| v.get("prompt"))
                .and_then(|p| p.as_str())
                .unwrap_or("")
                .to_string();

            drop(runs);
            let queue_id = self.enqueue_internal(task_id, agent_id, request).await;
            let event = TraceEvent::run_queued(&queue_id, task_id, agent_id, &prompt_summary);
            self.publish_event_to_task(task_id, event).await;  // 直接发送到 task subscribers
            tracing::info!("Queued run for ({}, {}) because task is compacting", task_id, agent_id);
            return EnqueueResult::Queued { queue_id };
        }

        // 2. If same agent is running, queue the request
        if runs.contains_key(&agent_key) {
            let prompt_summary = request.inputs.as_ref()
                .and_then(|v| v.get("prompt"))
                .and_then(|p| p.as_str())
                .unwrap_or("")
                .to_string();

            drop(runs);
            let queue_id = self.enqueue_internal(task_id, agent_id, request).await;
            let event = TraceEvent::run_queued(&queue_id, task_id, agent_id, &prompt_summary);
            self.publish_event_to_task(task_id, event).await;  // 直接发送到 task subscribers
            EnqueueResult::Queued { queue_id }
        } else {
            let (tx, cancelled, tracer) = self.create_run_resources(task_id, run_id).await;

            runs.insert(agent_key, RunningRun {
                run_id: run_id.to_string(),
                task_id: task_id.to_string(),
                agent_id: agent_id.to_string(),
                event_tx: tx.clone(),
                history: Vec::new(),
                cancelled: cancelled.clone(),
                tracer,
                pending_side_effects: HashMap::new(),
                streaming_content: String::new(),
                compact_state: None,  // Normal run, no compact state
                call_from: None,
                parent_run_id: None,
                root_run_id: None,
                depth: 0,
                run_mode: None,
                parent_agent_id: None,
                callagent_count: 0,
            });

            info!("Atomically registered run {} for ({}, {})", run_id, task_id, agent_id);
            drop(runs);
            self.setup_forwarding_for_new_run(task_id, agent_id, run_id, &tx).await;
            EnqueueResult::StartImmediately
        }
    }

    pub async fn register(&self, task_id: &str, agent_id: &str, run_id: &str) -> (broadcast::Sender<TraceEvent>, Arc<AtomicBool>) {
        self.register_with_context(task_id, agent_id, run_id, None, None, None, 0, None).await
    }

    pub async fn register_with_context(
        &self,
        task_id: &str,
        agent_id: &str,
        run_id: &str,
        call_from: Option<String>,
        parent_run_id: Option<String>,
        root_run_id: Option<String>,
        depth: u32,
        run_mode: Option<String>,
    ) -> (broadcast::Sender<TraceEvent>, Arc<AtomicBool>) {
        let key = (task_id.to_string(), agent_id.to_string());
        let mut runs = self.runs.write().await;
        let (tx, cancelled, tracer) = self.create_run_resources_internal(task_id, run_id);

        runs.insert(key.clone(), RunningRun {
            run_id: run_id.to_string(),
            task_id: task_id.to_string(),
            agent_id: agent_id.to_string(),
            event_tx: tx.clone(),
            history: Vec::new(),
            cancelled: cancelled.clone(),
            tracer,
            pending_side_effects: HashMap::new(),
            streaming_content: String::new(),
            compact_state: None,  // Normal run, no compact state
            call_from,
            parent_run_id,
            root_run_id,
            depth,
            run_mode,
            parent_agent_id: None,
            callagent_count: 0,
        });

        tracing::info!("Registered run {} for ({}, {})", run_id, task_id, agent_id);
        drop(runs);
        self.setup_forwarding_for_new_run(task_id, agent_id, run_id, &tx).await;
        (tx, cancelled)
    }

    pub async fn unregister(&self, task_id: &str, agent_id: &str) {
        let mut runs = self.runs.write().await;
        runs.remove(&(task_id.to_string(), agent_id.to_string()));
        info!("Unregistered run for ({}, {})", task_id, agent_id);
    }

    pub async fn unregister_and_dequeue(&self, task_id: &str, agent_id: &str) -> Option<QueuedRunRequest> {
        {
            let mut runs = self.runs.write().await;
            runs.remove(&(task_id.to_string(), agent_id.to_string()));
            info!("Unregistered run for ({}, {})", task_id, agent_id);
        }
        self.dequeue(task_id, agent_id).await
    }

    // ========================================================================
    // 事件转发
    // ========================================================================

    pub(super) async fn setup_forwarding_for_new_run(&self, task_id: &str, agent_id: &str, run_id: &str, event_tx: &broadcast::Sender<TraceEvent>) {
        let subscribers = self.task_subscribers.read().await;

        if let Some(subs) = subscribers.get(task_id) {
            for sub in subs {
                let mut rx = event_tx.subscribe();
                let tx = sub.event_tx.clone();
                let aid = agent_id.to_string();
                let rid = run_id.to_string();

                tokio::spawn(async move {
                    tracing::info!("Started forwarding events for run agent={}, run={}", aid, rid);
                    while let Ok(event) = rx.recv().await {
                        if tx.send(TaskMessage::TraceEvent(event)).await.is_err() { break; }
                    }
                    tracing::info!("Stopped forwarding events for run agent={}, run={}", aid, rid);
                });
            }
        }
    }

    // ========================================================================
    // 取消
    // ========================================================================

    pub async fn cancel(&self, task_id: &str, agent_id: &str) -> bool {
        let runs = self.runs.read().await;
        if let Some(run) = runs.get(&(task_id.to_string(), agent_id.to_string())) {
            run.cancelled.store(true, Ordering::SeqCst);
            tracing::info!("Cancelled run for ({}, {})", task_id, agent_id);
            true
        } else { false }
    }

    pub async fn cancel_by_run_id(&self, run_id: &str) -> bool {
        tracing::info!("[CANCEL] cancel_by_run_id called for run_id={}", run_id);

        // 首先尝试通过 ExternalAgentQueue 取消（设置 TraceWatcher 的 cancel_flag）
        let external_queue = get_external_agent_queue();
        let external_cancelled = external_queue.cancel_by_run_id(run_id).await;
        if external_cancelled {
            tracing::info!("[CANCEL] ExternalAgentQueue.cancel_by_run_id succeeded for {}", run_id);
        }

        let runs = self.runs.read().await;
        tracing::info!("[CANCEL] Found {} runs in registry", runs.len());
        for ((task_id, agent_id), run) in runs.iter() {
            tracing::info!("[CANCEL] Checking run: registry_key=({}, {}), run_id={}, cancelled={}",
                task_id, agent_id, run.run_id, run.cancelled.load(Ordering::SeqCst));
            if run.run_id == run_id {
                tracing::info!("[CANCEL] Found matching run! Setting cancelled flag for run_id={}", run_id);
                run.cancelled.store(true, Ordering::SeqCst);
                tracing::info!("[CANCEL] Cancelled flag set to true for run {} for ({}, {})", run_id, task_id, agent_id);

                // 立即写入 run_cancelled 事件到 trace.jsonl
                // 这样即使 loop 卡住，trace 也能闭环
                let cancel_event = TraceEvent::new(TraceEventType::RunCancelled, run_id, agent_id)
                    .with_task_id(task_id)
                    .with_head(DpmlHead::failed("Cancelled by user".to_string()));
                if let Err(e) = run.tracer.append(&cancel_event).await {
                    tracing::warn!("[CANCEL] Failed to write run_cancelled event: {:?}", e);
                } else {
                    tracing::info!("[CANCEL] Written run_cancelled event to trace.jsonl for run {}", run_id);
                }

                // 推送 run_cancelled 事件到 WebSocket（让前端实时更新）
                self.publish_to_task(task_id, &cancel_event).await;

                return true;
            }
        }

        // RUN 不在内存中，检查并修复 trace（写入 run_cancelled）
        tracing::warn!("[CANCEL] Run {} not found in memory, checking trace...", run_id);
        drop(runs);  // 释放读锁

        // 使用 trace_repair 模块查找并修复（写入 run_cancelled）
        find_and_repair_trace_as_cancelled(&self.workspace_root, run_id)
    }

    // Cancel 和 background switch 都通过 ToolContextRegistry 处理

    pub async fn get_cancelled_flag(&self, task_id: &str, agent_id: &str) -> Option<Arc<AtomicBool>> {
        self.runs.read().await.get(&(task_id.to_string(), agent_id.to_string())).map(|r| r.cancelled.clone())
    }

    // ========================================================================
    // 查询
    // ========================================================================

    pub async fn get(&self, task_id: &str, agent_id: &str) -> Option<(String, Vec<TraceEvent>)> {
        self.runs.read().await.get(&(task_id.to_string(), agent_id.to_string())).map(|r| (r.run_id.clone(), r.history.clone()))
    }

    pub async fn get_run_id(&self, task_id: &str, agent_id: &str) -> Option<String> {
        self.runs.read().await.get(&(task_id.to_string(), agent_id.to_string())).map(|r| r.run_id.clone())
    }

    pub async fn is_running(&self, task_id: &str, agent_id: &str) -> bool {
        let runs = self.runs.read().await;
        if let Some(run) = runs.get(&(task_id.to_string(), agent_id.to_string())) {
            let completed = run.history.last().map(|e| {
                e.event_type == TraceEventType::RunCompleted || e.event_type == TraceEventType::RunFailed
            }).unwrap_or(false);
            !completed
        } else { false }
    }

    // ========================================================================
    // 订阅
    // ========================================================================

    pub async fn subscribe(&self, task_id: &str, agent_id: &str) -> Option<broadcast::Receiver<TraceEvent>> {
        self.runs.read().await.get(&(task_id.to_string(), agent_id.to_string())).map(|r| r.event_tx.subscribe())
    }

    pub async fn add_task_subscriber(&self, task_id: &str, event_tx: mpsc::Sender<TaskMessage>) -> Vec<(String, String)> {
        {
            let mut subscribers = self.task_subscribers.write().await;
            subscribers.entry(task_id.to_string()).or_default().push(TaskSubscriber { event_tx: event_tx.clone() });
        }

        let mut runs = self.runs.write().await;
        let mut running = Vec::new();
        let mut to_remove = Vec::new();

        for ((tid, agent_id), run) in runs.iter() {
            if tid == task_id {
                let completed = run.history.last().map(|e| {
                    e.event_type == TraceEventType::RunCompleted || e.event_type == TraceEventType::RunFailed
                }).unwrap_or(false);

                // Check if this is a compact run
                if agent_id == "compact" {
                    // Compact runs don't have RunCompleted/RunFailed, check compact_state
                    let is_compact_done = run.compact_state.as_ref()
                        .map(|s| s.status == CompactStatus::Completed || s.status == CompactStatus::Failed)
                        .unwrap_or(false);

                    if !is_compact_done {
                        running.push((agent_id.clone(), run.run_id.clone()));

                        // Send cached compact progress event to new subscriber
                        if let Some(ref state) = run.compact_state {
                            let progress_event = TraceEvent::compact_progress(
                                &run.run_id,
                                task_id,
                                state.progress,
                                state.message.as_deref(),
                            );
                            // Send directly to the new subscriber
                            let _ = event_tx.try_send(TaskMessage::TraceEvent(progress_event));
                        }
                    }
                } else if completed {
                    to_remove.push((tid.clone(), agent_id.clone()));
                } else {
                    running.push((agent_id.clone(), run.run_id.clone()));

                    // Send cached streaming_content for normal runs
                    if !run.streaming_content.is_empty() {
                        let chunk_event = TraceEvent::model_call_chunk(&run.run_id, &run.streaming_content);
                        let _ = event_tx.try_send(TaskMessage::TraceEvent(chunk_event));
                    }
                }
            }
        }

        for (tid, aid) in to_remove { runs.remove(&(tid, aid)); }

        // Send cached tool context output for this task
        if let Some(tool_context_registry) = get_tool_context_registry() {
            let tool_contexts = tool_context_registry.list_running_status();
            for tool_context in tool_contexts {
                // Only send for tools in this task
                if tool_context.task_id == Some(task_id.to_string()) && !tool_context.output_tail.is_empty() {
                    // Send tool_context_started event first
                    let started_event = TraceEvent::new(
                        TraceEventType::ToolContextStarted,
                        &tool_context.run_id,
                        "", // agent_id not available here
                    )
                    .with_task_id(task_id)
                    .with_tool_context_id(&tool_context.tool_context_id)
                    .with_tool_call_id(&tool_context.tool_call_id)
                    .with_tail(DpmlTail::tool(&tool_context.tool_name)
                        .add_config("arguments", serde_json::json!({
                            "command": tool_context.command.clone().unwrap_or_default(),
                        })));

                    let _ = event_tx.try_send(TaskMessage::TraceEvent(started_event));

                    // tool_output_chunk 已删除 - output_tail 通过 tools.list_running API 获取
                }
            }
        }

        running
    }

    pub async fn get_running_for_task(&self, task_id: &str) -> Vec<(String, String, Vec<TraceEvent>)> {
        let runs = self.runs.read().await;
        runs.iter()
            .filter(|((tid, _), _)| tid == task_id)
            .map(|(_, run)| {
                let mut events = run.history.clone();

                // Add streaming content for normal runs
                if !run.streaming_content.is_empty() && run.agent_id != "compact" {
                    events.push(TraceEvent::model_call_chunk(&run.run_id, &run.streaming_content));
                }

                // Add compact progress for compact runs
                if run.agent_id == "compact" {
                    if let Some(ref state) = run.compact_state {
                        events.push(TraceEvent::compact_progress(
                            &run.run_id,
                            task_id,
                            state.progress,
                            state.message.as_deref(),
                        ));
                    }
                }

                (run.agent_id.clone(), run.run_id.clone(), events)
            })
            .collect()
    }

    // ========================================================================
    // 发布
    // ========================================================================

    pub async fn notify_file_changed(&self, task_id: &str, path: &str, change_type_str: &str) {
        // 从 ToolContextRegistry 获取当前运行的工具，记录 side_effects
        if let Some(registry) = artifacttrace_executor::get_tool_context_registry() {
            let running_tools = registry.list_running();
            for tool in running_tools {
                if tool.task_id.as_deref() == Some(task_id) {
                    // 找到属于这个 task 的运行工具
                    {
                        let mut runs = self.runs.write().await;
                        let key = (task_id.to_string(), tool.agent_id.clone());
                        if let Some(run) = runs.get_mut(&key) {
                            let effects = run.pending_side_effects.entry(tool.tool_call_id.clone()).or_default();
                            merge_or_add_side_effect(effects, path, change_type_str);
                            info!("Accumulated side_effect for tool_call {}: {}", tool.tool_call_id, path);
                        }
                    }
                }
            }
        }

        let subscribers = self.task_subscribers.read().await;
        if let Some(subs) = subscribers.get(task_id) {
            let event = TraceEvent::file_changed(task_id, path, change_type_str);
            for sub in subs {
                let _ = sub.event_tx.try_send(TaskMessage::TraceEvent(event.clone()));
            }
        }
    }

    /// 发布 History Stats 更新
    pub async fn publish_history_stats(
        &self,
        task_id: &str,
        history_summary_tokens: usize,
        history_messages_tokens: usize,
        has_summary: bool,
        recent_messages_count: usize,
    ) {
        let subscribers = self.task_subscribers.read().await;
        if let Some(subs) = subscribers.get(task_id) {
            let msg = TaskHistoryStatsMsg {
                task_id: task_id.to_string(),
                history_summary_tokens,
                history_messages_tokens,
                has_summary,
                recent_messages_count,
            };
            for sub in subs {
                let _ = sub.event_tx.try_send(TaskMessage::HistoryStats(msg.clone()));
            }
        }
    }

    /// 发布 Run Deleted 事件
    pub async fn publish_run_deleted(&self, task_id: &str, run_id: &str) {
        let subscribers = self.task_subscribers.read().await;
        if let Some(subs) = subscribers.get(task_id) {
            let msg = RunDeletedMsg {
                task_id: task_id.to_string(),
                run_id: run_id.to_string(),
            };
            for sub in subs {
                let _ = sub.event_tx.try_send(TaskMessage::RunDeleted(msg.clone()));
            }
        }
    }

    pub async fn publish(&self, task_id: &str, agent_id: &str, mut event: TraceEvent) {
        let key = (task_id.to_string(), agent_id.to_string());
        let mut runs = self.runs.write().await;

        if let Some(run) = runs.get_mut(&key) {
            match event.event_type {
                TraceEventType::ToolCallStarted => {
                    // Clear pending side effects for this tool call
                    if let Some(id) = &event.tool_call_id {
                        run.pending_side_effects.remove(id);
                    }
                }
                TraceEventType::ToolCallCompleted => {
                    if let Some(id) = &event.tool_call_id {
                        if let Some(pending) = run.pending_side_effects.remove(id) {
                            if !pending.is_empty() {
                                if event.head.is_none() { event.head = Some(DpmlHead::success()); }
                                if let Some(head) = &mut event.head {
                                    for se in &pending {
                                        head.side_effects.push(se.clone());
                                        if se.effect_type == SideEffectType::FileCreated || se.effect_type == SideEffectType::FileModified {
                                            head.outputs.push(artifacttrace_core::DpmlDataRef::file(&se.affected_data.data_id, artifacttrace_core::RefType::Write));
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                TraceEventType::ToolCallFailed => {
                    // Just clear pending side effects if any
                    if let Some(id) = &event.tool_call_id {
                        run.pending_side_effects.remove(id);
                    }
                }
                TraceEventType::ModelCallChunk => {
                    if let Some(c) = &event.content { run.streaming_content.push_str(c); }
                }
                TraceEventType::ModelCallCompleted => {
                    run.streaming_content.clear();
                    if let Some(head) = &mut event.head {
                        for out in &mut head.outputs {
                            if out.data_type == DataType::Text {
                                if let Some(c) = &mut out.content { *c = strip_agent_prefix(c); }
                            }
                        }
                    }
                }
                _ => {}
            }

            if event.event_type.should_persist() {
                run.history.push(event.clone());
                if let Err(e) = run.tracer.as_ref().append(&event).await { warn!("Failed to write event: {:?}", e); }
            }

            let _ = run.event_tx.send(event.clone());

            if event.event_type == TraceEventType::RunCompleted || event.event_type == TraceEventType::RunFailed {
                let ws = self.workspace_root.clone();
                let tp = self.get_trace_path(task_id, &run.run_id);
                let tid = task_id.to_string();
                let rid = run.run_id.clone();

                tokio::spawn(async move {
                    if let Err(e) = Self::update_run_index(&ws, &tp, &tid).await {
                        warn!("Failed to update index for run {}: {:?}", rid, e);
                    }
                });
            }
        }
    }

    /// Publish event to task subscribers (for BackgroundTool events).
    /// This doesn't update run state, just forwards to WebSocket.
    /// BackgroundTool events are persisted to {run_id}/trace.background.jsonl.
    pub async fn publish_to_task(&self, task_id: &str, event: &TraceEvent) {
        // Persist BackgroundTool events to trace.background.jsonl
        if event.event_type.should_persist_to_background() {
            let trace_path = self.get_background_trace_path(task_id, &event.run_id);
            let tracer = FileTracer::new(trace_path);
            if let Err(e) = tracer.append(event).await {
                warn!("Failed to write BackgroundTool event to trace.background.jsonl: {:?}", e);
            }
        }

        // Forward to WebSocket
        let subscribers = self.task_subscribers.read().await;
        if let Some(subs) = subscribers.get(task_id) {
            for sub in subs {
                let _ = sub.event_tx.try_send(TaskMessage::TraceEvent(event.clone()));
            }
        }
    }

    /// Publish raw JSON event to task subscribers (for external agent events).
    /// This doesn't persist to trace, just forwards to WebSocket.
    pub async fn publish_raw_to_task(&self, task_id: &str, event: serde_json::Value) {
        let subscribers = self.task_subscribers.read().await;
        if let Some(subs) = subscribers.get(task_id) {
            for sub in subs {
                let _ = sub.event_tx.try_send(TaskMessage::RawEvent(event.clone()));
            }
        }
    }

    /// Get background trace path (trace.background.jsonl in run directory)
    fn get_background_trace_path(&self, task_id: &str, run_id: &str) -> PathBuf {
        if task_id.starts_with("agent:") {
            let agent_id = &task_id[6..];
            self.workspace_root.join("agents").join(agent_id).join("run").join(run_id).join("trace.background.jsonl")
        } else {
            self.workspace_root.join("tasks").join(task_id).join(".at").join("run").join(run_id).join("trace.background.jsonl")
        }
    }

    async fn update_run_index(ws: &PathBuf, tp: &PathBuf, tid: &str) -> Result<(), String> {
        let parsed = trace_parser::parse_trace_from_path(tp, tid).map_err(|e| format!("{:?}", e))?;
        let store = ArtifactStore::get_or_create(ws).map_err(|e| format!("{:?}", e))?;
        let g = store.lock().unwrap();
        if let Some(r) = &parsed.run { g.insert_run(r).map_err(|e| format!("{:?}", e))?; }
        for rel in &parsed.relations { g.insert_relation(rel).map_err(|e| format!("{:?}", e))?; }
        info!("Incremental index completed for task={}", tid);
        Ok(())
    }
}

/// 全局单例
static RUN_REGISTRY: std::sync::OnceLock<Arc<RunRegistry>> = std::sync::OnceLock::new();

pub fn init_run_registry(workspace_root: PathBuf) {
    let _ = RUN_REGISTRY.get_or_init(|| Arc::new(RunRegistry::with_workspace_root(workspace_root)));
}

pub fn get_run_registry() -> Arc<RunRegistry> {
    RUN_REGISTRY.get_or_init(|| Arc::new(RunRegistry::new())).clone()
}