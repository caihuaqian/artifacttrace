//! Prompt builder assembly for run execution.
//!
//! Provides unified prompt layer construction for multiple interfaces:
//! - runs.start / runs.estimate: Identity-UserQuestion (full)
//! - tasks.export_prompt: HistorySummary-UserQuestion (no Identity)
//! - history_stats_updated: History Summary + Recent History token stats
//! - history.compact: History Summary + Recent History messages
//!
//! Layer architecture:
//! ```text
//! Layer 1: Identity           → AGENTS.md + TOOLS.md      (我是谁)
//! Layer 2: Team Context       → 多智能体协作上下文          (团队里谁是谁)
//! Layer 3: History Summary    → 压缩的历史摘要            (过去发生了什么)
//! Layer 4: Recent Conversation → 最近几轮完整对话          (刚才做了什么)
//! Layer 5: Task Context       → SKILLS + TASK.md         (这次要做什么)
//! Layer 6: Environment        → UI 状态 + 工作目录        (在哪做)
//! Layer 7: Working Set        → 打开的文件内容 + 选中代码    (正在编辑什么)
//! Layer 8: User Request       → 用户输入                  (现在想要什么)
//! ```

use std::path::PathBuf;

use artifacttrace_executor::{
    PromptBuilder, UiContext, TextSelection,
    TabAttentionSummary, LastFocusedFile,
};
use artifacttrace_llm::ChatMessage;
use artifacttrace_core::InjectionPlan;

use crate::history::{
    get_history_manager, estimate_text_tokens, estimate_messages_tokens,
    load_history_messages, load_agent_history_messages,
};
use crate::ws::message::RunsStartParams;
use crate::agent_registry::get_all_agents;

use super::utils;
use super::prompt_injection::{inject_task_context, inject_working_set, inject_task_context_from_plan, inject_working_set_from_plan};
use super::prompt_utils::build_team_context_data;

// ============================================================================
// Prompt Build Configuration and Result Types
// ============================================================================

/// Prompt build configuration - which layers to include.
pub struct PromptBuildConfig {
    /// Include Identity layer (Layer 1: AGENTS.md + TOOLS.md)
    pub include_identity: bool,
    /// Include Team Context layer (Layer 2: multi-agent collaboration)
    pub include_team_context: bool,
    /// Include History Summary layer (Layer 3: compacted history)
    pub include_history_summary: bool,
    /// Include Recent History layer (Layer 4: recent messages)
    pub include_recent_history: bool,
    /// Include Task Context layer (Layer 5: TASK.md, Skills)
    pub include_task_context: bool,
    /// Include Environment layer (Layer 6: working dir, time)
    pub include_environment: bool,
    /// Include Working Set layer (Layer 7: related files, selection)
    pub include_working_set: bool,
    /// Include User Question layer (Layer 8: user input)
    pub include_user_question: bool,
}

impl Default for PromptBuildConfig {
    fn default() -> Self {
        Self {
            include_identity: true,
            include_team_context: true,
            include_history_summary: true,
            include_recent_history: true,
            include_task_context: true,
            include_environment: true,
            include_working_set: true,
            include_user_question: true,
        }
    }
}

impl PromptBuildConfig {
    /// Full prompt: all layers (runs.start, runs.estimate)
    pub fn full() -> Self {
        Self::default()
    }

    /// Export prompt: HistorySummary-UserQuestion (no Identity)
    pub fn export() -> Self {
        Self {
            include_identity: false,
            include_team_context: false,
            include_history_summary: true,
            include_recent_history: true,
            include_task_context: true,
            include_environment: true,
            include_working_set: true,
            include_user_question: true,
        }
    }

    /// History stats: only History Summary + Recent History
    pub fn history_stats() -> Self {
        Self {
            include_identity: false,
            include_team_context: false,
            include_history_summary: true,
            include_recent_history: true,
            include_task_context: false,
            include_environment: false,
            include_working_set: false,
            include_user_question: false,
        }
    }

    /// Compact messages: History Summary + Recent History
    pub fn compact() -> Self {
        Self::history_stats()
    }
}

/// Prompt build result - content of each layer (8-layer architecture).
pub struct PromptBuildResult {
    /// Identity layer content (Layer 1)
    pub layer_identity: Option<String>,
    /// Team Context layer content (Layer 2)
    pub layer_team_context: Option<String>,
    /// History Summary layer content (Layer 3)
    pub layer_history_summary: Option<String>,
    /// Recent History messages (Layer 4)
    pub layer_recent_messages: Vec<ChatMessage>,
    /// Task Context layer content (Layer 5)
    pub layer_task_context: Option<String>,
    /// Environment layer content (Layer 6)
    pub layer_environment: Option<String>,
    /// Working Set layer content (Layer 7)
    pub layer_working_set: Option<String>,
    /// User Question (Layer 8)
    pub layer_user_question: Option<String>,
    /// Token statistics for each layer
    pub token_stats: PromptTokenStats,
    /// Whether subdir TASK.md files were included
    pub has_subdir_task_mds: bool,
    /// Whether related files were included in Working Set
    pub has_related_files: bool,
}

/// Token statistics for each prompt layer (8-layer architecture).
pub struct PromptTokenStats {
    /// Identity layer tokens (Layer 1)
    pub identity_tokens: usize,
    /// Team Context layer tokens (Layer 2)
    pub team_context_tokens: usize,
    /// History Summary layer tokens (Layer 3)
    pub history_summary_tokens: usize,
    /// Recent History layer tokens (Layer 4)
    pub recent_history_tokens: usize,
    /// Task Context layer tokens (Layer 5)
    pub task_context_tokens: usize,
    /// Environment layer tokens (Layer 6)
    pub environment_tokens: usize,
    /// Working Set layer tokens (Layer 7)
    pub working_set_tokens: usize,
    /// User Question layer tokens (Layer 8)
    pub user_question_tokens: usize,
    /// Total tokens
    pub total_tokens: usize,
}

impl Default for PromptTokenStats {
    fn default() -> Self {
        Self {
            identity_tokens: 0,
            team_context_tokens: 0,
            history_summary_tokens: 0,
            recent_history_tokens: 0,
            task_context_tokens: 0,
            environment_tokens: 0,
            working_set_tokens: 0,
            user_question_tokens: 0,
            total_tokens: 0,
        }
    }
}

// ============================================================================
// Unified Prompt Layer Builder
// ============================================================================

/// Build prompt layers with unified logic.
pub async fn build_prompt_layers(
    workspace_root: &PathBuf,
    working_dir: &PathBuf,
    task_id: &str,
    agent_id: &str,
    request: Option<&RunsStartParams>,
    user_message: Option<&str>,
    config: PromptBuildConfig,
    injection_plan: Option<&InjectionPlan>,
) -> PromptBuildResult {
    let history_manager = get_history_manager();
    let state = history_manager.get_state(task_id).await;

    // Get history_mode from request
    let history_mode = request
        .map(|r| r.history_mode.as_deref().unwrap_or("one_on_one"))
        .unwrap_or("one_on_one");
    let filter_by_agent = history_mode != "workgroup" && !agent_id.is_empty();

    // Load Layer 4: Recent History
    let layer_recent_messages = if config.include_recent_history {
        let after_run_id = state.last_compacted_run_id.clone();
        if utils::is_agent_mode(task_id) {
            let agent_run_dir = utils::get_agent_at_run_dir(workspace_root, agent_id);
            load_agent_history_messages(&agent_run_dir, agent_id, 10)
        } else {
            let at_run_dir = utils::get_task_at_run_dir(workspace_root, task_id);
            load_history_messages(&at_run_dir, task_id, agent_id, 10, filter_by_agent, after_run_id.as_deref())
        }
    } else {
        vec![]
    };

    // Build PromptBuilder
    let agent_dir = workspace_root.join("agents").join(agent_id);
    let mut prompt_builder = PromptBuilder::new(
        if utils::is_agent_mode(task_id) { None } else { Some(working_dir.clone()) },
        Some(agent_dir.clone()),
    ).with_working_dir(working_dir.clone());

    // Layer 2: Team Context
    if config.include_team_context {
        let team_context = build_team_context_data(workspace_root, task_id, agent_id);
        if let Some(tc) = team_context {
            prompt_builder = prompt_builder.with_team_context(tc);
        }
    }

    // Layer 3: History Summary
    if config.include_history_summary && state.summary.is_some() {
        prompt_builder = prompt_builder.with_history_summary(state.summary.clone().unwrap());
    }

    // Layer 5 & Layer 7: Only for task mode with request
    if !utils::is_agent_mode(task_id) {
        if let Some(plan) = injection_plan {
            if config.include_task_context {
                prompt_builder = inject_task_context_from_plan(prompt_builder, plan, working_dir);
            }
            if config.include_working_set {
                prompt_builder = inject_working_set_from_plan(prompt_builder, plan, working_dir, request);
            }
        } else if request.is_some() {
            let req = request.unwrap();

            if let Some(ref ctx) = req.context {
                let focused_file = ctx.infer_focused_file();
                let tab_attention_summary: Option<TabAttentionSummary> = ctx.tab_attention.as_ref().map(|ta| {
                    let mut tabs_sorted: Vec<_> = ta.tabs.iter().collect();
                    tabs_sorted.sort_by(|a, b| b.last_activated_at.cmp(&a.last_activated_at));
                    let last_focused: Vec<LastFocusedFile> = tabs_sorted
                        .into_iter()
                        .take(5)
                        .map(|t| LastFocusedFile {
                            path: t.path.clone(),
                            focus_time_sec: (t.focus_time_ms / 1000) as u32,
                            last_activated_sec_ago: t.last_activated_at as u32,
                            was_edited: t.was_edited,
                        })
                        .collect();
                    TabAttentionSummary { last_focused }
                });

                let ui_context = UiContext {
                    selection: ctx.selection.as_ref().map(|s| TextSelection {
                        text: s.text.clone(),
                        start_line: s.start_line,
                        end_line: s.end_line,
                        byte_offset: s.byte_offset,
                        byte_count: s.byte_count,
                    }),
                    tab_attention: tab_attention_summary,
                };
                prompt_builder = prompt_builder.with_ui_context(ui_context);
            }

            if config.include_task_context {
                prompt_builder = inject_task_context(prompt_builder, req, working_dir, task_id);
            }

            if config.include_working_set {
                prompt_builder = inject_working_set(prompt_builder, req, working_dir, user_message);
            }
        }
    }

    // Build each layer content
    let layer_identity = if config.include_identity {
        Some(prompt_builder.build_identity_layer())
    } else {
        None
    };

    let layer_team_context = if config.include_team_context {
        prompt_builder.build_team_context_layer()
    } else {
        None
    };

    let layer_history_summary = if config.include_history_summary {
        prompt_builder.build_history_summary_layer()
    } else {
        None
    };

    let layer_task_context = if config.include_task_context {
        prompt_builder.build_task_context_layer()
    } else {
        None
    };

    let layer_environment = if config.include_environment {
        Some(prompt_builder.build_environment_layer())
    } else {
        None
    };

    let layer_working_set = if config.include_working_set {
        prompt_builder.build_working_set_layer()
    } else {
        None
    };

    let layer_user_question = if config.include_user_question {
        user_message.map(|s| s.to_string())
    } else {
        None
    };

    // Calculate token stats
    let token_stats = PromptTokenStats {
        identity_tokens: layer_identity.as_ref().map(|s| estimate_text_tokens(s)).unwrap_or(0),
        team_context_tokens: layer_team_context.as_ref().map(|s| estimate_text_tokens(s)).unwrap_or(0),
        history_summary_tokens: layer_history_summary.as_ref().map(|s| estimate_text_tokens(s)).unwrap_or(0),
        recent_history_tokens: estimate_messages_tokens(&layer_recent_messages),
        task_context_tokens: layer_task_context.as_ref().map(|s| estimate_text_tokens(s)).unwrap_or(0),
        environment_tokens: layer_environment.as_ref().map(|s| estimate_text_tokens(s)).unwrap_or(0),
        working_set_tokens: layer_working_set.as_ref().map(|s| estimate_text_tokens(s)).unwrap_or(0),
        user_question_tokens: layer_user_question.as_ref().map(|s| estimate_text_tokens(s)).unwrap_or(0),
        total_tokens: 0,
    };

    let total_tokens = token_stats.identity_tokens
        + token_stats.team_context_tokens
        + token_stats.history_summary_tokens
        + token_stats.recent_history_tokens
        + token_stats.task_context_tokens
        + token_stats.environment_tokens
        + token_stats.working_set_tokens
        + token_stats.user_question_tokens;

    let has_subdir_task_mds = prompt_builder.has_subdir_task_mds();
    let has_related_files = prompt_builder.has_related_files();

    PromptBuildResult {
        layer_identity,
        layer_team_context,
        layer_history_summary,
        layer_recent_messages,
        layer_task_context,
        layer_environment,
        layer_working_set,
        layer_user_question,
        token_stats: PromptTokenStats { total_tokens, ..token_stats },
        has_subdir_task_mds,
        has_related_files,
    }
}