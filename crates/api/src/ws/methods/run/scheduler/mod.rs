//! Run 调度器模块
//!
//! 负责监控队列并启动可执行的 Run。
//! 采用 Monitor 模式：WSHandler 只入队，调度器负责调度执行。

mod events;
mod history;
mod prompt_build;
mod retry;
mod worker;
mod injection_plan_builder;

pub use events::parse_executor_event;
pub use history::{load_history, parse_request_params, create_return_run};
pub use prompt_build::{
    // Unified prompt layer builders
    PromptBuildConfig, PromptBuildResult, PromptTokenStats,
    build_prompt_layers,
    build_full_prompt,
    build_export_prompt,
    build_messages_from_result,
    get_history_layer_stats,
    get_previous_summary_for_compact,
};
pub use retry::handle_retry_after_compact;
pub use injection_plan_builder::{
    generate_default_injection_plan,
    extract_excerpt,
};

use std::path::PathBuf;

use crate::run_registry::get_run_registry;

use super::utils;

/// 启动调度器
///
/// 调度器是一个独立的 tokio task，持续监控队列并启动可执行的 Run。
/// 使用 dequeue_and_pre_register 实现原子操作，防止 race condition。
pub fn start_scheduler(workspace_root: PathBuf) {
    let registry = get_run_registry();
    let notify = registry.get_wakeup();
    let workspace = workspace_root.clone();

    tokio::spawn(async move {
        tracing::info!("Run scheduler started");

        loop {
            // 等待唤醒
            notify.notified().await;

            // 尝试调度所有可执行的队列项
            // 使用原子操作：取出队列项并预注册
            while let Some((task_id, agent_id, request, run_id, event_tx, cancelled_flag, tracer)) =
                registry.dequeue_and_pre_register().await
            {
                let ws = workspace.clone();
                let notify_clone = notify.clone();

                tracing::info!(
                    "Scheduler: atomically started queued run {} for ({}, {}), queue_id={}",
                    run_id, task_id, agent_id, request.queue_id
                );

                tokio::spawn(worker::execute_run_worker(
                    ws, request, run_id, task_id, agent_id, event_tx, cancelled_flag, tracer, notify_clone
                ));
            }
        }
    });
}