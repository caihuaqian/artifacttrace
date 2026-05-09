//! Run registry types

use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use artifacttrace_core::{SideEffect, TraceEvent};
use artifacttrace_trace::FileTracer;
use tokio::sync::{broadcast, mpsc};
use serde::Serialize;

use crate::ws::message::RunsStartParams;

/// Task 消息类型（用于发送给订阅者）
#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
pub enum TaskMessage {
    /// TraceEvent 事件
    TraceEvent(TraceEvent),
    /// History Stats 更新
    HistoryStats(TaskHistoryStatsMsg),
    /// Run Deleted 事件
    RunDeleted(RunDeletedMsg),
    /// Raw JSON event (for external agent events, not persisted)
    RawEvent(serde_json::Value),
}

/// Task History Stats 更新消息
#[derive(Debug, Clone, Serialize)]
pub struct TaskHistoryStatsMsg {
    /// Task ID
    pub task_id: String,
    /// History Summary token 数
    pub history_summary_tokens: usize,
    /// 历史消息 token 数
    pub history_messages_tokens: usize,
    /// 是否有 Compact Summary
    pub has_summary: bool,
    /// 最近消息数量
    pub recent_messages_count: usize,
}

/// Run Deleted 消息
#[derive(Debug, Clone, Serialize)]
pub struct RunDeletedMsg {
    /// Task ID
    pub task_id: String,
    /// Run ID
    pub run_id: String,
}

/// 队列项
#[derive(Debug, Clone)]
pub struct QueuedRunRequest {
    /// 队列项唯一 ID
    pub queue_id: String,
    /// 原始请求
    pub request: RunsStartParams,
    /// 入队时间（毫秒时间戳）
    pub enqueued_at: i64,
}

/// Compact 状态
#[derive(Debug, Clone, Serialize)]
pub struct CompactState {
    /// Compact ID
    pub compact_id: String,
    /// 状态
    pub status: CompactStatus,
    /// 进度 (0-100)
    pub progress: u8,
    /// 当前步骤描述
    pub message: Option<String>,
}

/// Compact 状态枚举
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CompactStatus {
    Pending,
    Running,
    Completed,
    Failed,
}

/// 正在运行的 Run 信息
pub struct RunningRun {
    pub run_id: String,
    pub task_id: String,
    pub agent_id: String,
    /// 事件广播通道
    pub event_tx: broadcast::Sender<TraceEvent>,
    /// 历史事件（用于回放，只保留可持久化的事件）
    pub history: Vec<TraceEvent>,
    /// 取消标志
    pub cancelled: Arc<AtomicBool>,
    /// Tracer 用于写入 trace.jsonl
    pub tracer: Arc<FileTracer>,
    /// 累积的副作用：tool_call_id -> SideEffects
    pub pending_side_effects: HashMap<String, Vec<SideEffect>>,
    /// 累积的流式输出内容（model_call_chunk 内容合并）
    /// 用于在 subscribe 时发送完整的历史流式输出
    pub streaming_content: String,
    /// Compact 状态缓存（仅 compact run 使用）
    /// 用于刷新页面后恢复 compact 进度显示
    pub compact_state: Option<CompactState>,
    /// 多智能体调度字段
    pub call_from: Option<String>,
    pub parent_run_id: Option<String>,
    pub root_run_id: Option<String>,
    pub depth: u32,
    pub run_mode: Option<String>,
    /// 父 agent ID（用于 return run 创建）
    pub parent_agent_id: Option<String>,
    /// call_agent 调用计数（用于限制水平扩展）
    pub callagent_count: u32,
}

/// Task 订阅者信息
pub struct TaskSubscriber {
    /// 事件转发通道（发送 TaskMessage）
    pub event_tx: mpsc::Sender<TaskMessage>,
}

/// 入队结果
#[derive(Debug)]
pub enum EnqueueResult {
    /// Agent 空闲，可以直接启动
    StartImmediately,
    /// Agent 忙碌，已入队等待
    Queued { queue_id: String },
}