//! Retry logic after compact on context overflow error.
//!
//! When a run fails with context overflow, automatically compact history and retry once.
//! Uses unified build_full_prompt for prompt construction.

use std::path::PathBuf;
use std::sync::Arc;

use artifacttrace_core::{TraceEvent, DpmlHead, RunStatus};
use artifacttrace_executor::runner::{
    RunExecutor, ToolRegistry,
    register_builtin_tools,
};
use artifacttrace_executor::runner::mcp::manager::get_mcp_manager;
use artifacttrace_llm::ChatMessage;
use tokio::sync::mpsc;

use crate::run_registry::get_run_registry;
use crate::history::get_history_manager;
use crate::ws::methods::run::scheduler::{build_full_prompt, PromptBuildResult};

use super::super::utils;
use super::events::create_event_forwarding_callback;

/// Handle retry after compact for context overflow errors.
///
/// Returns updated (status, output, error, tool_steps, input_tokens, output_tokens) if retry happened.
/// Returns None if retry didn't happen or failed.
pub async fn handle_retry_after_compact(
    workspace_root: &PathBuf,
    working_dir: &PathBuf,
    task_id: &str,
    agent_id: &str,
    _run_id: &str,
    request: &crate::ws::message::RunsStartParams,
    _agent_dir: &PathBuf,
    user_message: &str,
    original_messages_count: usize,
    error_msg: &Option<String>,
    registry: Arc<crate::run_registry::RunRegistry>,
    agent: &artifacttrace_core::Agent,
) -> Option<(RunStatus, String, Option<String>, Vec<artifacttrace_executor::ToolStep>, u64, u64)> {
    // Check if error is context overflow
    if let Some(ref err) = error_msg {
        if !is_context_overflow_error(err) {
            return None;
        }

        tracing::info!(
            "Run failed with context overflow for task {}. Triggering auto-compact + retry.",
            task_id
        );

        // Step 1: Compact history
        let history_manager = get_history_manager();
        let compact_ok = match crate::history::compact_history(
            &history_manager, task_id, Some(agent_id), 1
        ).await {
            Ok(compact_result) => {
                tracing::info!(
                    "Auto-compact on error: {} runs compacted, saved {} tokens for task {}",
                    compact_result.compacted_runs, compact_result.saved_tokens, task_id
                );
                true
            }
            Err(compact_err) => {
                tracing::warn!("Auto-compact on error failed for task {}: {}", task_id, compact_err);
                false
            }
        };

        if !compact_ok {
            return None;
        }

        // Step 2: Retry with compacted history
        tracing::info!("Retrying run for task {} after compact...", task_id);

        // Use unified build_full_prompt to construct prompt layers
        let result = build_full_prompt(
            workspace_root,
            working_dir,
            task_id,
            agent_id,
            request,
            Some(user_message),
        ).await;

        // Build messages array from PromptBuildResult
        let retry_messages = build_messages_from_result(&result, user_message);

        tracing::info!(
            "Retry: built {} messages (was {} before compact)",
            retry_messages.len(), original_messages_count
        );

        // Re-create LLM, tools, executor for retry
        let retry_llm = utils::create_llm_provider(workspace_root).ok()?;
        let retry_tools = Arc::new(ToolRegistry::new());
        register_builtin_tools(&retry_tools);
        artifacttrace_executor::runner::register_callagent_tool(&retry_tools);
        let mcp_manager = get_mcp_manager();
        let _ = mcp_manager.register_tools(&retry_tools).await;

        // New run ID for retry
        let retry_run_id = utils::generate_run_id();
        let retry_run_dir = if utils::is_agent_mode(task_id) {
            utils::get_agent_run_dir(workspace_root, agent_id, &retry_run_id)
        } else {
            utils::get_run_dir(workspace_root, task_id, &retry_run_id)
        };
        let _ = std::fs::create_dir_all(&retry_run_dir);

        // Register retry run
        let (_retry_event_tx, retry_cancelled) = registry.register(task_id, agent_id, &retry_run_id).await;

        let retry_start_event = TraceEvent::run_started(&retry_run_id, agent_id)
            .with_task_id(task_id);
        registry.publish(task_id, agent_id, retry_start_event).await;

        // Event forwarding for retry
        let (retry_tx, mut retry_rx) = mpsc::channel::<TraceEvent>(256);

        let retry_callback = create_event_forwarding_callback(
            retry_tx.clone(),
            &retry_run_id,
            agent_id,
            task_id,
        );

        let registry_retry = registry.clone();
        let task_id_fwd = task_id.to_string();
        let agent_id_fwd = agent_id.to_string();
        let retry_fwd_handle = tokio::spawn(async move {
            while let Some(evt) = retry_rx.recv().await {
                registry_retry.publish(&task_id_fwd, &agent_id_fwd, evt).await;
            }
        });

        let retry_executor = RunExecutor::new(retry_llm, retry_tools)
            .with_event_callback(retry_callback);

        let retry_result = retry_executor.execute_with_messages(
            &retry_run_id, task_id, agent_id,
            retry_messages,
            Some(working_dir.clone()),
            agent.tool_permissions.clone(),
            Some(retry_cancelled.clone()),
            request.depth,
            request.root_run_id.clone(),
            request.parent_run_id.clone(),
            artifacttrace_core::settings().map(|s| s.max_agent_depth).unwrap_or(4),
            artifacttrace_core::settings().map(|s| s.max_callagent_per_run).unwrap_or(4),
            request.run_mode.clone(),
            request.parent_agent_id.clone(),
            request.history_mode.clone(),
            request.context.clone(),
            request.mode.clone(),
            Some(user_message.to_string()),
        ).await;

        drop(retry_executor);
        drop(retry_tx);
        let _ = retry_fwd_handle.await;

        // Use retry result
        let (status, output, error_msg, tool_steps, input_tokens, output_tokens) = match retry_result {
            Ok(r) => {
                tracing::info!("Retry run {} completed with status {:?}", retry_run_id, r.status);
                (r.status, r.output, r.error, r.tool_steps, r.total_input_tokens, r.total_output_tokens)
            }
            Err(e) => {
                tracing::error!("Retry run {} failed: {}", retry_run_id, e);
                (RunStatus::Failed, String::new(), Some(format!("Retry after compact also failed: {}", e)), vec![], 0, 0)
            }
        };

        // Emit retry run end event
        let retry_end_event = if status == RunStatus::Completed {
            TraceEvent::run_completed(&retry_run_id, agent_id)
                .with_task_id(task_id)
                .with_head(DpmlHead::success().with_token_usage(input_tokens as u32, output_tokens as u32))
        } else {
            TraceEvent::run_failed(&retry_run_id, agent_id, error_msg.clone().unwrap_or_default())
                .with_task_id(task_id)
                .with_head(DpmlHead::failed(error_msg.clone().unwrap_or_default())
                    .with_token_usage(input_tokens as u32, output_tokens as u32))
        };
        registry.publish(task_id, agent_id, retry_end_event).await;

        let retry_summary = utils::generate_summary(
            &retry_run_id,
            agent_id,
            user_message,
            &tool_steps,
            &output,
            &status,
            &error_msg,
            request.parent_agent_id.as_deref(),
        );
        let _ = std::fs::write(retry_run_dir.join("SUMMARY.txt"), &retry_summary);

        registry.unregister(task_id, agent_id).await;

        return Some((status, output, error_msg, tool_steps, input_tokens, output_tokens));
    }

    None
}

/// Build ChatMessage array from PromptBuildResult.
///
/// Follows the 7-layer message structure:
/// L1: Identity (system)
/// L2: History Summary (system)
/// L3: Recent History (user/assistant messages)
/// L4: Task Context (system)
/// L5: Environment (system)
/// L6: Working Set (system)
/// L7: User Question (user)
fn build_messages_from_result(result: &PromptBuildResult, user_message: &str) -> Vec<ChatMessage> {
    let mut messages = Vec::new();

    // Layer 1: Identity
    if let Some(ref identity) = result.layer_identity {
        messages.push(ChatMessage::system(identity));
    }

    // Layer 2: History Summary
    if let Some(ref summary) = result.layer_history_summary {
        messages.push(ChatMessage::system(summary));
    }

    // Layer 3: Recent History
    messages.extend(result.layer_recent_messages.iter().cloned());

    // Layer 4: Task Context
    if let Some(ref task_context) = result.layer_task_context {
        messages.push(ChatMessage::system(&format!("## Current Task Context\n\n{}", task_context)));
    }

    // Layer 5: Environment
    if let Some(ref environment) = result.layer_environment {
        if !environment.is_empty() {
            messages.push(ChatMessage::system(&format!("## Current Environment\n\n{}", environment)));
        }
    }

    // Layer 6: Working Set
    if let Some(ref working_set) = result.layer_working_set {
        messages.push(ChatMessage::system(working_set));
    }

    // Layer 7: User Question
    messages.push(ChatMessage::user(user_message));

    messages
}

/// Check if error is a context overflow error.
fn is_context_overflow_error(err: &str) -> bool {
    err.contains("context")
        || err.contains("too long")
        || err.contains("token limit")
        || err.contains("maximum context")
}