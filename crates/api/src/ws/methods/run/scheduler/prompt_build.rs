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
    TabAttentionSummary, LastFocusedFile, extract_related_files_with_attention,
    RelatedFile, TeamContextData, BuiltinAgentInfo, ExternalAgentInfo,
    ExternalAgentRegistry,
};
use artifacttrace_llm::ChatMessage;
use artifacttrace_core::{InjectionPlan, InjectMode, ExcerptStrategy};

use crate::history::{
    get_history_manager, estimate_text_tokens, estimate_messages_tokens,
    load_history_messages, load_agent_history_messages,
};
use crate::ws::message::RunsStartParams;
use crate::agent_registry::{get_all_agents, AgentCache};

use super::super::utils;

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
///
/// This is the core function that all interfaces should use.
/// Changes to any layer will automatically affect all dependent interfaces.
///
/// # Arguments
/// * `workspace_root` - Workspace root path
/// * `working_dir` - Working directory for the run
/// * `task_id` - Task ID
/// * `agent_id` - Agent ID
/// * `request` - Optional request parameters (for UI context)
/// * `user_message` - Optional user message (Layer 7)
/// * `config` - Configuration for which layers to include
/// * `injection_plan` - Optional injection plan for Layer 4 and Layer 6
///
/// # Returns
/// PromptBuildResult with content and token stats for each enabled layer.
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
    // filter_by_agent: true = one_on_one 模式，只加载当前 agent 的消息
    // false = workgroup 模式，加载所有消息
    // 特殊处理：agent_id 为空时，不按 agent 过滤（加载所有消息）
    let filter_by_agent = history_mode != "workgroup" && !agent_id.is_empty();

    // Load Layer 3: Recent History (only if enabled)
    let layer_recent_messages = if config.include_recent_history {
        let after_run_id = state.last_compacted_run_id.clone();
        tracing::debug!(
            "build_prompt_layers: loading recent history for task_id={}, agent_id={}, is_agent_mode={}, after_run_id={:?}",
            task_id, agent_id, utils::is_agent_mode(task_id), after_run_id
        );
        if utils::is_agent_mode(task_id) {
            let agent_run_dir = utils::get_agent_at_run_dir(workspace_root, agent_id);
            tracing::debug!("build_prompt_layers: using agent mode, agent_run_dir={:?}", agent_run_dir);
            load_agent_history_messages(&agent_run_dir, agent_id, 10)
        } else {
            let at_run_dir = utils::get_task_at_run_dir(workspace_root, task_id);
            tracing::debug!("build_prompt_layers: using task mode, at_run_dir={:?}, filter_by_agent={}", at_run_dir, filter_by_agent);
            load_history_messages(&at_run_dir, task_id, agent_id, 10, filter_by_agent, after_run_id.as_deref())
        }
    } else {
        vec![]
    };

    // Build PromptBuilder for other layers
    let agent_dir = workspace_root.join("agents").join(agent_id);
    let mut prompt_builder = PromptBuilder::new(
        if utils::is_agent_mode(task_id) { None } else { Some(working_dir.clone()) },
        Some(agent_dir.clone()),
    ).with_working_dir(working_dir.clone());

    // Layer 2: Team Context (multi-agent collaboration)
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
        // If injection_plan is provided, use it to load files
        if let Some(plan) = injection_plan {
            // Use injection_plan for Layer 4 and Layer 6
            if config.include_task_context {
                prompt_builder = inject_task_context_from_plan(prompt_builder, plan, working_dir);
            }
            if config.include_working_set {
                prompt_builder = inject_working_set_from_plan(prompt_builder, plan, working_dir, request);
            }
        } else if request.is_some() {
            // Fallback to auto-calculated context
            let req = request.unwrap();

            // UI Context (for Layer 6)
            if let Some(ref ctx) = req.context {
                // Infer focused_file from tab_attention (last_activated_at=0)
                let focused_file = ctx.infer_focused_file();
                tracing::info!(
                    "[Layer6] context received: inferred_focused_file={}, has_tab_attention={}, tab_count={}",
                    focused_file.unwrap_or("none"),
                    ctx.tab_attention.is_some(),
                    ctx.tab_attention.as_ref().map(|ta| ta.tabs.len()).unwrap_or(0)
                );

                // Debug: log each tab
                if let Some(ref ta) = ctx.tab_attention {
                    for (i, tab) in ta.tabs.iter().enumerate() {
                        tracing::info!(
                            "[Layer6] tab[{}]: path={}, last_activated_at={}",
                            i, tab.path, tab.last_activated_at
                        );
                    }
                }

                // Build TabAttentionSummary from frontend data
                let tab_attention_summary: Option<TabAttentionSummary> = ctx.tab_attention.as_ref().map(|ta| {
                    // Sort tabs by last_activated_at (descending) and take top 5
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

            // Task Context
            if config.include_task_context {
                prompt_builder = inject_task_context(prompt_builder, req, working_dir, task_id);
            }

            // Working Set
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
        total_tokens: 0, // Calculated below
    };

    let total_tokens = token_stats.identity_tokens
        + token_stats.team_context_tokens
        + token_stats.history_summary_tokens
        + token_stats.recent_history_tokens
        + token_stats.task_context_tokens
        + token_stats.environment_tokens
        + token_stats.working_set_tokens
        + token_stats.user_question_tokens;

    // Calculate has_subdir_task_mds and has_related_files from prompt_builder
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
    build_prompt_layers(
        workspace_root,
        working_dir,
        task_id,
        agent_id,
        Some(request),
        user_message,
        PromptBuildConfig::full(),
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
    build_prompt_layers(
        workspace_root,
        working_dir,
        task_id,
        agent_id,
        request,
        user_message,
        PromptBuildConfig::export(),
        injection_plan,
    ).await
}

/// Get history layer stats for history_stats_updated.
///
/// Uses HistoryManager.get_history_stats internally for consistency.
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
///
/// The caller should use compact.rs's load_messages_from_runs for Layer 3.
pub fn get_previous_summary_for_compact(
    previous_summary: Option<&crate::history::HistorySummary>,
) -> Option<String> {
    previous_summary.map(|s| s.summary.clone())
}

/// Inject Task Context from root TASK.md, skills summary, and expanded_dirs.
///
/// Loads:
/// 1. Root TASK.md as primary task definition
/// 2. skills/skill_summary.md if exists (skills available for this task)
/// 3. Expanded directory TASK.md files as supplementary definitions
pub(super) fn inject_task_context(
    mut prompt_builder: PromptBuilder,
    request: &RunsStartParams,
    working_dir: &PathBuf,
    task_id: &str,
) -> PromptBuilder {
    // 1. Load root TASK.md as primary task definition
    let root_task_md_path = working_dir.join("TASK.md");
    if root_task_md_path.exists() && root_task_md_path.is_file() {
        if let Ok(content) = std::fs::read_to_string(&root_task_md_path) {
            prompt_builder = prompt_builder.with_task_definition(content.clone());
            tracing::info!(
                "Loaded root TASK.md as primary task definition for task {}: {} chars",
                task_id, content.len()
            );
        }
    }

    // 2. Load skills/skill_summary.md if exists
    let skills_summary_path = working_dir.join("skills").join("skill_summary.md");
    if skills_summary_path.exists() && skills_summary_path.is_file() {
        if let Ok(content) = std::fs::read_to_string(&skills_summary_path) {
            prompt_builder = prompt_builder.with_skills_summary(content.clone());
            tracing::info!(
                "Loaded skills/skill_summary.md for task {}: {} chars",
                task_id, content.len()
            );
        }
    }

    // 3. Load expanded directory TASK.md files as supplementary definitions
    let expanded_dirs = request.context.as_ref()
        .map(|ctx| ctx.expanded_dirs())
        .unwrap_or(&[]);

    let mut subdir_task_mds: Vec<(String, String)> = Vec::new();

    for dir in expanded_dirs {
        // Skip empty dir (already loaded as root TASK.md)
        if dir.is_empty() {
            continue;
        }
        let task_md_path = working_dir.join(dir).join("TASK.md");
        if task_md_path.exists() && task_md_path.is_file() {
            if let Ok(content) = std::fs::read_to_string(&task_md_path) {
                let relative_path = format!("{}/TASK.md", dir);
                subdir_task_mds.push((relative_path.clone(), content));
                tracing::debug!("Loaded subdir TASK.md: {}", relative_path);
            }
        }
    }

    if !subdir_task_mds.is_empty() {
        prompt_builder = prompt_builder.with_subdir_task_mds(subdir_task_mds.clone());
        tracing::info!(
            "Injected {} subdir TASK.md for task {}: {:?}",
            subdir_task_mds.len(), task_id,
            subdir_task_mds.iter().map(|(p, _)| p).collect::<Vec<_>>()
        );
    }

    prompt_builder
}

/// Inject Working Set from tab_attention with scoring.
///
/// Scoring algorithm:
/// | Condition | Score |
/// |-----------|-------|
/// | Currently focused | +5 |
/// | User mentioned in message | +2 |
/// | Focus time > 5s | +2 |
/// | Recently activated (< 60s) | +1 |
/// | Was edited (user_edited) | +3 |
pub(super) fn inject_working_set(
    mut prompt_builder: PromptBuilder,
    request: &RunsStartParams,
    working_dir: &PathBuf,
    user_message: Option<&str>,
) -> PromptBuilder {
    if let Some(ref ctx) = request.context {
        // Infer focused_file from tab_attention (last_activated_at=0)
        let focused_file = ctx.infer_focused_file();
        tracing::info!(
            "[Layer6] inject_layer6_working_set: inferred_focused_file={}, has_selection={}, selection_text_len={}",
            focused_file.unwrap_or("none"),
            ctx.selection.is_some(),
            ctx.selection.as_ref().map(|s| s.text.len()).unwrap_or(0)
        );

        // Debug: log each tab in tab_attention
        if let Some(ref ta) = ctx.tab_attention {
            for (i, tab) in ta.tabs.iter().enumerate() {
                tracing::info!(
                    "[Layer6] ctx.tab_attention.tabs[{}]: path={}, focus_time_ms={}, last_activated_at={}, was_edited={}",
                    i, tab.path, tab.focus_time_ms, tab.last_activated_at, tab.was_edited
                );
            }
        }

        // Build TabAttentionSummary from frontend data
        let tab_attention_summary: Option<TabAttentionSummary> = ctx.tab_attention.as_ref().map(|ta| {
            // Sort tabs by last_activated_at (descending) and take top 5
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

        // Debug: log the summary
        if let Some(ref summary) = tab_attention_summary {
            for (i, f) in summary.last_focused.iter().enumerate() {
                tracing::info!(
                    "[Layer6] TabAttentionSummary.last_focused[{}]: path={}, focus_time_sec={}, last_activated_sec_ago={}, was_edited={}",
                    i, f.path, f.focus_time_sec, f.last_activated_sec_ago, f.was_edited
                );
            }
        }

        // Build UiContext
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

        tracing::info!(
            "[Layer6] ui_context: inferred_focused={}, has_selection={}, has_tab_attention={}",
            ui_context.infer_focused_file().unwrap_or("none"),
            ui_context.selection.is_some(),
            ui_context.tab_attention.is_some()
        );

        // Extract related files using scoring algorithm
        let related_files = extract_related_files_with_attention(
            &ui_context,
            working_dir,
            user_message,
        );

        tracing::info!(
            "[Layer6] extract_related_files returned {} files",
            related_files.len()
        );

        if !related_files.is_empty() {
            // Log scoring details
            for rf in &related_files {
                tracing::info!(
                    "Related file '{}' score={} relevance='{}'",
                    rf.path, rf.score, rf.relevance
                );
            }
            prompt_builder = prompt_builder.with_related_files(related_files.clone());
        }

        // Set ui_context on prompt_builder (for selection injection in Layer 6)
        prompt_builder = prompt_builder.with_ui_context(ui_context);

        tracing::info!(
            "[Layer6] prompt_builder.with_ui_context called: has_ui_context={}",
            prompt_builder.has_ui_context()
        );
    }

    prompt_builder
}

/// Inject Task Context from InjectionPlan.
///
/// Loads files from injection_plan.task_items:
/// - TASK.md as task definition
/// - Skills files as skills summary
fn inject_task_context_from_plan(
    mut prompt_builder: PromptBuilder,
    plan: &InjectionPlan,
    working_dir: &PathBuf,
) -> PromptBuilder {
    for item in &plan.task_items {
        if item.inject_mode == InjectMode::None {
            continue;
        }

        let file_path = working_dir.join(&item.path);
        if !file_path.exists() {
            tracing::warn!("Injection plan item {} does not exist", item.path);
            continue;
        }

        let content = match item.inject_mode {
            InjectMode::Full => {
                std::fs::read_to_string(&file_path).ok()
            }
            InjectMode::Excerpt => {
                item.excerpt_strategy.as_ref().and_then(|strategy| {
                    extract_excerpt(&file_path, *strategy)
                })
            }
            InjectMode::None => None,
        };

        if let Some(content) = content {
            // Classify by path
            if item.path == "TASK.md" {
                prompt_builder = prompt_builder.with_task_definition(content.clone());
                tracing::info!(
                    "Loaded TASK.md from injection_plan: {} chars",
                    content.len()
                );
            } else if item.path.starts_with("skills/") || item.path == "README.md" {
                prompt_builder = prompt_builder.with_skills_summary(content.clone());
                tracing::info!(
                    "Loaded {} from injection_plan: {} chars",
                    item.path, content.len()
                );
            } else {
                // Other task files as subdir task mds
                prompt_builder = prompt_builder.with_subdir_task_mds(vec![(item.path.clone(), content)]);
            }
        }
    }

    prompt_builder
}

/// Inject Working Set from InjectionPlan.
///
/// Loads files from injection_plan.working_items and injection_plan.manual_items.
fn inject_working_set_from_plan(
    mut prompt_builder: PromptBuilder,
    plan: &InjectionPlan,
    working_dir: &PathBuf,
    request: Option<&RunsStartParams>,
) -> PromptBuilder {
    // Collect all working and manual items
    let all_items: Vec<_> = plan.working_items.iter()
        .chain(plan.manual_items.iter())
        .filter(|item| item.inject_mode != InjectMode::None)
        .collect();

    if all_items.is_empty() {
        return prompt_builder;
    }

    // Build RelatedFiles from injection_plan
    // Score 5 = currently focused (SCORE_FOCUSED_FILE)
    let focused_threshold = 5u32;

    let related_files: Vec<RelatedFile> = all_items
        .into_iter()
        .filter_map(|item| {
            let file_path = working_dir.join(&item.path);
            if !file_path.exists() {
                tracing::warn!("Injection plan working item {} does not exist", item.path);
                return None;
            }

            let content = match item.inject_mode {
                InjectMode::Full => {
                    std::fs::read_to_string(&file_path).ok()
                }
                InjectMode::Excerpt => {
                    item.excerpt_strategy.as_ref().and_then(|strategy| {
                        extract_excerpt(&file_path, *strategy)
                    })
                }
                InjectMode::None => None,
            };

            // Infer source and relevance from score and reason
            let is_focused = item.score >= focused_threshold;
            let source = if is_focused {
                "editor_buffer"
            } else {
                "workspace"
            };
            let relevance = if is_focused {
                "user_focused"
            } else {
                "recently_viewed"
            };

            content.map(|c| RelatedFile {
                path: item.path.clone(),
                source: source.to_string(),
                relevance: format!("{} ({})", relevance, item.reason),
                content: Some(c),
                score: item.score,
            })
        })
        .collect();

    if !related_files.is_empty() {
        tracing::info!(
            "Loaded {} working set files from injection_plan",
            related_files.len()
        );
        for rf in &related_files {
            tracing::info!(
                "Working set file '{}' score={} {} chars",
                rf.path, rf.score, rf.content.as_ref().map(|c| c.len()).unwrap_or(0)
            );
        }
        prompt_builder = prompt_builder.with_related_files(related_files);
    }

    // Also set UI context if available (for selection)
    // Need to set tab_attention with focused file so that infer_focused_file() works
    if let Some(req) = request {
        if let Some(ref ctx) = req.context {
            // Find focused file from plan (score >= 5 means currently focused)
            let focused_file_path = plan.working_items.iter()
                .find(|item| item.score >= 5)
                .map(|item| item.path.clone());

            // Build tab_attention with focused file (last_activated_sec_ago = 0)
            let tab_attention = focused_file_path.map(|path| {
                TabAttentionSummary {
                    last_focused: vec![LastFocusedFile {
                        path,
                        focus_time_sec: 0,
                        last_activated_sec_ago: 0, // 0 means currently focused
                        was_edited: false,
                    }],
                }
            });

            let ui_context = UiContext {
                selection: ctx.selection.as_ref().map(|s| TextSelection {
                    text: s.text.clone(),
                    start_line: s.start_line,
                    end_line: s.end_line,
                    byte_offset: s.byte_offset,
                    byte_count: s.byte_count,
                }),
                tab_attention,
            };
            prompt_builder = prompt_builder.with_ui_context(ui_context);
        }
    }

    prompt_builder
}

/// Extract excerpt from file based on strategy.
fn extract_excerpt(path: &PathBuf, strategy: ExcerptStrategy) -> Option<String> {
    use super::injection_plan_builder::extract_excerpt as builder_extract_excerpt;
    builder_extract_excerpt(path, strategy)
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
fn build_team_context_data(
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

    // Check if call_agent is allowed - use is_tool_allowed() for proper check
    // This respects both whitelist mode (call_agent in allowed list) and can_call_agent field
    let can_call_agent = tool_permissions.is_tool_allowed("call_agent", "builtin");
    if !can_call_agent {
        tracing::info!("[TeamContext] Agent {} cannot use call_agent tool (mode={:?}, can_call_agent={}, allowed={:?}), skipping",
            agent_id, tool_permissions.mode, tool_permissions.can_call_agent, tool_permissions.allowed);
        return None;
    }

    // Get all built-in agents
    let all_agents = get_all_agents();
    let builtin_agents: Vec<BuiltinAgentInfo> = all_agents
        .iter()
        .filter(|(id, _)| *id != agent_id) // Exclude current agent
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
                template_id: String::new(), // TODO: get from session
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