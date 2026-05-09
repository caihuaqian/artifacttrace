//! Build all layers - Combine all prompt layers into ChatMessage array.

use artifacttrace_llm::ChatMessage;

use super::layer_identity::build_identity_layer;
use super::layer_team_context::build_team_context_layer;
use super::layer_history_summary::build_history_summary_layer;
use super::layer_task_context::build_task_context_layer;
use super::layer_environment::build_environment_layer;
use super::layer_working_set::build_working_set_layer;
use super::types::PromptData;

/// Build all layers as ChatMessage array (8-layer architecture).
///
/// Layer order:
/// 1. Identity (AGENTS.md + TOOLS.md)
/// 2. Team Context (multi-agent collaboration)
/// 3. History Summary (compacted history)
/// 4. Recent Conversation (passed in by caller)
/// 5. Task Context (TASK.md + Skills)
/// 6. Environment (working dir + UI state)
/// 7. Working Set (related files + selection)
/// 8. User Request
///
/// # Arguments
/// * `data` - Prompt data container
/// * `user_message` - Layer 8: User's question
/// * `recent_history` - Layer 4: Recent history messages
///
/// # Returns
/// Complete messages array ready for LLM API call.
pub fn build_all_layers(
    data: &PromptData,
    user_message: &str,
    recent_history: &[ChatMessage],
) -> Vec<ChatMessage> {
    let mut messages = Vec::new();

    // Layer 1: Identity + Tooling
    messages.push(ChatMessage::system(build_identity_layer(&data.task_dir, &data.agent_dir)));

    // Layer 2: Team Context (multi-agent collaboration)
    if let Some(layer2) = build_team_context_layer(&data.team_context) {
        tracing::info!("[Layer2] Team Context built successfully, length={} chars", layer2.len());
        messages.push(ChatMessage::system(layer2));
    } else {
        tracing::info!("[Layer2] Team Context skipped (no data or no permission)");
    }

    // Layer 3: History Summary (optional)
    if let Some(layer3) = build_history_summary_layer(&data.history_summary) {
        messages.push(ChatMessage::system(layer3));
    }

    // Layer 4: Recent History (from caller)
    messages.extend(recent_history.iter().cloned());

    // Layer 5: Task Context (Skills + TASK.md)
    if let Some(layer5) = build_task_context_layer(&data.skills, &data.task_definition, &data.skills_summary, &data.subdir_task_mds) {
        messages.push(ChatMessage::system(layer5));
    }

    // Layer 6: Current Environment
    let layer6 = build_environment_layer(&data.working_dir, &data.ui_context, &data.extra_context, &data.task_dir);
    if !layer6.is_empty() {
        messages.push(ChatMessage::system(format!("# Current Environment\n\n{}", layer6)));
    }

    // Layer 7: Working Set (Related Files + Selected Code)
    tracing::info!(
        "[Layer7] build: related_files_count={}, ui_context_focused={}, ui_context_selection={}",
        data.related_files.len(),
        data.ui_context.as_ref().and_then(|ctx| ctx.infer_focused_file()).unwrap_or("none"),
        data.ui_context.as_ref().map(|ctx| ctx.selection.is_some()).unwrap_or(false)
    );
    if let Some(layer7) = build_working_set_layer(&data.related_files, data.ui_context.as_ref()) {
        tracing::info!("[Layer7] Layer 7 built successfully, length={} chars", layer7.len());
        messages.push(ChatMessage::system(layer7));
    } else {
        tracing::info!("[Layer7] Layer 7 is empty (no related files)");
    }

    // Layer 8: User's Question
    messages.push(ChatMessage::user(user_message));

    messages
}