//! Prompt Utils - 便捷函数和 Team Context Builder

use std::path::PathBuf;

use artifacttrace_executor::{
    PromptBuilder, TeamContextData, BuiltinAgentInfo, ExternalAgentInfo,
    ExternalAgentRegistry,
};
use artifacttrace_llm::ChatMessage;
use artifacttrace_core::InjectionPlan;

use crate::history::{
    get_history_manager, estimate_text_tokens, estimate_messages_tokens,
};
use crate::ws::message::RunsStartParams;
use crate::agent_registry::{get_all_agents, AgentCache};

use super::prompt_build::{PromptBuildConfig, PromptBuildResult, PromptTokenStats};

// ============================================================================
// Convenience Functions for Each Interface
// ============================================================================

/// Build full prompt for runs.start (all layers).
pub async fn build_full_prompt(
    workspace_root: &PathBuf,
    working_dir: &PathBuf,
    task_id: &str,
    agent_id: &str,
    request: &RunsStartParams,
    user_message: Option<&str>,
    injection_plan: Option<&InjectionPlan>,
) -> PromptBuildResult {
    super::prompt_build::build_prompt_layers(
        workspace_root,
        working_dir,
        task_id,
        agent_id,
        Some(request),
        user_message,
        super::prompt_build::PromptBuildConfig::full(),
        injection_plan,
    ).await
}

/// Build ChatMessage array from PromptBuildResult.
///
/// Follows the 8-layer message structure:
/// L1: Identity (system)
/// L2: Team Context (system)
/// L3: History Summary (system)
/// L4: Recent History (user/assistant messages)
/// L5: Task Context (system)
/// L6: Environment (system)
/// L7: Working Set (system)
/// L8: User Question (user)
pub fn build_messages_from_result(result: &PromptBuildResult, user_message: &str) -> Vec<ChatMessage> {
    let mut messages = Vec::new();

    // Layer 1: Identity
    if let Some(ref identity) = result.layer_identity {
        messages.push(ChatMessage::system(identity));
    }

    // Layer 2: Team Context
    if let Some(ref team_context) = result.layer_team_context {
        messages.push(ChatMessage::system(team_context));
    }

    // Layer 3: History Summary
    if let Some(ref summary) = result.layer_history_summary {
        messages.push(ChatMessage::system(summary));
    }

    // Layer 4: Recent History
    messages.extend(result.layer_recent_messages.iter().cloned());

    // Layer 5: Task Context
    if let Some(ref task_context) = result.layer_task_context {
        messages.push(ChatMessage::system(&format!("## Current Task Context\n\n{}", task_context)));
    }

    // Layer 6: Environment
    if let Some(ref environment) = result.layer_environment {
        if !environment.is_empty() {
            messages.push(ChatMessage::system(&format!("## Current Environment\n\n{}", environment)));
        }
    }

    // Layer 7: Working Set
    if let Some(ref working_set) = result.layer_working_set {
        messages.push(ChatMessage::system(working_set));
    }

    // Layer 8: User Question
    messages.push(ChatMessage::user(user_message));

    messages
}

/// Build export prompt for tasks.export_prompt (no Identity).
pub async fn build_export_prompt(
    workspace_root: &PathBuf,
    working_dir: &PathBuf,
    task_id: &str,
    agent_id: &str,
    request: Option<&RunsStartParams>,
    user_message: Option<&str>,
    injection_plan: Option<&InjectionPlan>,
) -> PromptBuildResult {
    super::prompt_build::build_prompt_layers(
        workspace_root,
        working_dir,
        task_id,
        agent_id,
        request,
        user_message,
        super::prompt_build::PromptBuildConfig::export(),
        injection_plan,
    ).await
}

/// Get history layer stats for history_stats_updated.
pub async fn get_history_layer_stats(
    task_id: &str,
) -> PromptTokenStats {
    let history_manager = get_history_manager();
    let stats = history_manager.get_history_stats(task_id).await;

    PromptTokenStats {
        identity_tokens: 0,
        team_context_tokens: 0,
        history_summary_tokens: stats.history_summary_tokens,
        recent_history_tokens: stats.history_messages_tokens,
        task_context_tokens: 0,
        environment_tokens: 0,
        working_set_tokens: 0,
        user_question_tokens: 0,
        total_tokens: stats.history_summary_tokens + stats.history_messages_tokens,
    }
}

/// Build compact messages for history.compact (Layer 2).
///
/// Note: Compact has its own message loading logic (load_messages_from_runs)
/// because it needs to load older runs to compact, not recent uncompact ones.
/// This function only provides Layer 2 (previous summary) for reference.
pub fn get_previous_summary_for_compact(
    previous_summary: Option<&crate::history::HistorySummary>,
) -> Option<String> {
    previous_summary.map(|s| s.summary.clone())
}

// ============================================================================
// Team Context Builder
// ============================================================================

/// Build Team Context data for Layer 2.
///
/// Sources:
/// - Built-in agents: from AgentRegistry (workspace/agents/)
/// - External agents: from ExternalAgentRegistry (tasks/{taskId}/.at/external_agents/)
/// - Permissions: from agent.json tool_permissions
pub fn build_team_context_data(
    workspace_root: &PathBuf,
    task_id: &str,
    agent_id: &str,
) -> Option<TeamContextData> {
    // Get current agent's configuration
    let agent_cache = get_agent_cache(agent_id);
    let current_agent = agent_cache.map(|c| c.agent);

    if current_agent.is_none() {
        tracing::warn!("[TeamContext] Agent {} not found in registry", agent_id);
        return None;
    }

    let current_agent = current_agent.unwrap();
    let tool_permissions = current_agent.tool_permissions.clone();

    // Check if call_agent is allowed
    let can_call_agent = tool_permissions.is_tool_allowed("call_agent", "builtin");
    if !can_call_agent {
        tracing::info!("[TeamContext] Agent {} cannot use call_agent tool, skipping",
            agent_id);
        return None;
    }

    // Get all built-in agents
    let all_agents = get_all_agents();
    let builtin_agents: Vec<BuiltinAgentInfo> = all_agents
        .iter()
        .filter(|(id, _)| *id != agent_id)
        .map(|(id, cache)| BuiltinAgentInfo {
            agent_id: id.clone(),
            name: cache.agent.name.clone(),
            description: cache.agent.description.clone(),
        })
        .collect();

    // Get external agents for current task
    let external_agents: Vec<ExternalAgentInfo> = ExternalAgentRegistry::load(task_id, workspace_root)
        .ok()
        .and_then(|reg| reg.list().ok())
        .map(|list| list.iter()
            .map(|status| ExternalAgentInfo {
                agent_id: status.agent_id.clone(),
                template_id: String::new(),
                status: format!("{:?}", status.status),
                last_run_summary: status.last_run_summary.clone(),
            })
            .collect())
        .unwrap_or_default();

    tracing::info!(
        "[TeamContext] Built for agent {}: {} builtin agents, {} external agents",
        agent_id,
        builtin_agents.len(),
        external_agents.len()
    );

    Some(TeamContextData {
        current_agent_id: agent_id.to_string(),
        current_agent_name: current_agent.name.clone(),
        tool_permissions,
        builtin_agents,
        external_agents,
    })
}

/// Get agent cache from registry (helper function)
fn get_agent_cache(agent_id: &str) -> Option<AgentCache> {
    crate::agent_registry::get_agent_cache(agent_id)
}