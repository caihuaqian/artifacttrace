//! Run 调度器模块
//!
//! 负责监控队列并启动可执行的 Run。
//! 采用 Monitor 模式：WSHandler 只入队，调度器负责调度执行。
//!
//! 内置智能体调度器：
//! - start_scheduler() - 监听 RunRegistry 队列
//! - execute_run_worker() - 执行内置智能体
//!
//! 外置智能体调度器：
//! - start_external_agent_scheduler() - 监听 ExternalAgentQueue 队列
//! - execute_external_agent_worker() - 执行外置智能体

mod events;
mod external_worker;
mod history;
mod injection_plan_builder;
mod prompt_build;
mod prompt_injection;
mod prompt_utils;
mod retry;
mod worker;

pub use external_worker::push_external_agent_queue_status;
pub use history::create_return_run;
pub use injection_plan_builder::generate_default_injection_plan;
pub use prompt_build::{
    build_prompt_layers, PromptBuildConfig, PromptBuildResult, PromptTokenStats,
};
pub use prompt_utils::{
    build_export_prompt, build_full_prompt, build_messages_from_result, get_history_layer_stats,
    get_previous_summary_for_compact,
};

use std::path::PathBuf;
use std::sync::Arc;

use artifacttrace_file_memory::FileMemoryService;

use crate::run_registry::get_run_registry;

use super::utils;

/// 启动调度器
pub fn start_scheduler(workspace_root: PathBuf, file_memory: Option<Arc<FileMemoryService>>) {
    let registry = get_run_registry();
    let notify = registry.get_wakeup();
    let workspace = workspace_root.clone();
    let memory = file_memory.clone();

    tokio::spawn(async move {
        tracing::info!("Run scheduler started");

        loop {
            // 等待唤醒
            notify.notified().await;

            // 尝试调度所有可执行的队列项
            while let Some((task_id, agent_id, request, run_id, event_tx, cancelled_flag, tracer)) =
                registry.dequeue_and_pre_register().await
            {
                let ws = workspace.clone();
                let file_memory = memory.clone();
                let notify_clone = notify.clone();

                tracing::info!(
                    "Scheduler: atomically started queued run {} for ({}, {}), queue_id={}",
                    run_id,
                    task_id,
                    agent_id,
                    request.queue_id
                );

                // 发送 run_dequeued 事件通知前端队列项已取出
                let dequeued_event = artifacttrace_core::TraceEvent::run_dequeued(
                    &request.queue_id,
                    &run_id,
                    &task_id,
                    &agent_id,
                );
                registry.publish(&task_id, &agent_id, dequeued_event).await;

                tokio::spawn(worker::execute_run_worker(
                    ws,
                    request,
                    run_id,
                    task_id,
                    agent_id,
                    event_tx,
                    cancelled_flag,
                    tracer,
                    notify_clone,
                    file_memory,
                ));
            }
        }
    });
}

/// 启动外置智能体调度器
///
/// 与内置智能体调度器保持一致的架构：
/// - 监听 ExternalAgentQueue 的 Notify
/// - 通过 dequeue_and_pre_register() 原子取出请求
/// - 执行 external_agent_loop
/// - 完成后创建 return_run（与内置智能体一致）
pub fn start_external_agent_scheduler(workspace_root: PathBuf) {
    let external_queue = artifacttrace_executor::get_external_agent_queue();
    let notify = external_queue.get_notify();
    let workspace = workspace_root.clone();

    tokio::spawn(async move {
        tracing::info!("External agent scheduler started");

        loop {
            // 等待唤醒
            notify.notified().await;

            // 尝试调度所有可执行的队列项
            while let Some((queued_request, run_id, cancel_flag)) =
                external_queue.dequeue_and_pre_register().await
            {
                let ws = workspace.clone();
                let notify_clone = notify.clone();

                tracing::info!(
                    "ExternalScheduler: atomically started queued run {} for session {}, request_id={}",
                    run_id, queued_request.session_id, queued_request.request_id
                );

                // 发送 run_dequeued 事件通知前端队列项已取出
                let dequeued_event = artifacttrace_core::TraceEvent::run_dequeued(
                    &queued_request.request_id,
                    &run_id,
                    &queued_request.task_id,
                    &queued_request.agent_id,
                );
                let registry = crate::run_registry::get_run_registry();
                registry
                    .publish(
                        &queued_request.task_id,
                        &queued_request.agent_id,
                        dequeued_event,
                    )
                    .await;

                tokio::spawn(external_worker::execute_external_agent_worker(
                    ws,
                    queued_request,
                    run_id,
                    cancel_flag,
                    notify_clone,
                ));
            }
        }
    });
}
