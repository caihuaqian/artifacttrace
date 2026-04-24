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
//! Layer 2: History Summary    → 压缩的历史摘要            (过去发生了什么)
//! Layer 3: Recent Conversation → 最近几轮完整对话          (刚才做了什么)
//! Layer 4: Task Context       → SKILLS + TASK.md         (这次要做什么)
//! Layer 5: Environment        → UI 状态 + 工作目录        (在哪做)
//! Layer 6: Working Set        → 打开的文件内容 + 选中代码    (正在编辑什么)
//! Layer 7: User Request       → 用户输入                  (现在想要什么)
//! ```

use std::path::PathBuf;

use artifacttrace_executor::{
    PromptBuilder, UiContext, TextSelection,
    TabAttentionSummary, LastFocusedFile, extract_related_files_with_attention,
};
use artifacttrace_llm::ChatMessage;

use crate::history::{
    get_history_manager, estimate_text_tokens, estimate_messages_tokens,
    load_history_messages, load_agent_history_messages,
};
use crate::ws::message::RunsStartParams;

use super::super::utils;

// ============================================================================
// Prompt Build Configuration and Result Types
// ============================================================================

/// Prompt build configuration - which layers to include.
pub struct PromptBuildConfig {
    /// Include Identity layer (Layer 1: AGENTS.md + TOOLS.md)
    pub include_identity: bool,
    /// Include History Summary layer (Layer 2: compacted history)
    pub include_history_summary: bool,
    /// Include Recent History layer (Layer 3: recent messages)
    pub include_recent_history: bool,
    /// Include Task Context layer (Layer 4: TASK.md, Skills)
    pub include_task_context: bool,
    /// Include Environment layer (Layer 5: working dir, time)
    pub include_environment: bool,
    /// Include Working Set layer (Layer 6: related files, selection)
    pub include_working_set: bool,
    /// Include User Question layer (Layer 7: user input)
    pub include_user_question: bool,
}

impl Default for PromptBuildConfig {
    fn default() -> Self {
        Self {
            include_identity: true,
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

/// Prompt build result - content of each layer.
pub struct PromptBuildResult {
    /// Identity layer content (Layer 1)
    pub layer_identity: Option<String>,
    /// History Summary layer content (Layer 2)
    pub layer_history_summary: Option<String>,
    /// Recent History messages (Layer 3)
    pub layer_recent_messages: Vec<ChatMessage>,
    /// Task Context layer content (Layer 4)
    pub layer_task_context: Option<String>,
    /// Environment layer content (Layer 5)
    pub layer_environment: Option<String>,
    /// Working Set layer content (Layer 6)
    pub layer_working_set: Option<String>,
    /// User Question (Layer 7)
    pub layer_user_question: Option<String>,
    /// Token statistics for each layer
    pub token_stats: PromptTokenStats,
}

/// Token statistics for each prompt layer.
pub struct PromptTokenStats {
    /// Identity layer tokens (Layer 1)
    pub identity_tokens: usize,
    /// History Summary layer tokens (Layer 2)
    pub history_summary_tokens: usize,
    /// Recent History layer tokens (Layer 3)
    pub recent_history_tokens: usize,
    /// Task Context layer tokens (Layer 4)
    pub task_context_tokens: usize,
    /// Environment layer tokens (Layer 5)
    pub environment_tokens: usize,
    /// Working Set layer tokens (Layer 6)
    pub working_set_tokens: usize,
    /// User Question layer tokens (Layer 7)
    pub user_question_tokens: usize,
    /// Total tokens
    pub total_tokens: usize,
}

impl Default for PromptTokenStats {
    fn default() -> Self {
        Self {
            identity_tokens: 0,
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

    // Layer 2: History Summary
    if config.include_history_summary && state.summary.is_some() {
        prompt_builder = prompt_builder.with_history_summary(state.summary.clone().unwrap());
    }

    // Layer 4 & Layer 6: Only for task mode with request
    if !utils::is_agent_mode(task_id) && request.is_some() {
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

        // Layer 4: Task Context
        if config.include_task_context {
            prompt_builder = inject_layer4_task_context(prompt_builder, req, working_dir, task_id);
        }

        // Layer 6: Working Set
        if config.include_working_set {
            prompt_builder = inject_layer6_working_set(prompt_builder, req, working_dir, user_message);
        }
    }

    // Build each layer content
    let layer_identity = if config.include_identity {
        Some(prompt_builder.build_identity_layer())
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
        history_summary_tokens: layer_history_summary.as_ref().map(|s| estimate_text_tokens(s)).unwrap_or(0),
        recent_history_tokens: estimate_messages_tokens(&layer_recent_messages),
        task_context_tokens: layer_task_context.as_ref().map(|s| estimate_text_tokens(s)).unwrap_or(0),
        environment_tokens: layer_environment.as_ref().map(|s| estimate_text_tokens(s)).unwrap_or(0),
        working_set_tokens: layer_working_set.as_ref().map(|s| estimate_text_tokens(s)).unwrap_or(0),
        user_question_tokens: layer_user_question.as_ref().map(|s| estimate_text_tokens(s)).unwrap_or(0),
        total_tokens: 0, // Calculated below
    };

    let total_tokens = token_stats.identity_tokens
        + token_stats.history_summary_tokens
        + token_stats.recent_history_tokens
        + token_stats.task_context_tokens
        + token_stats.environment_tokens
        + token_stats.working_set_tokens
        + token_stats.user_question_tokens;

    PromptBuildResult {
        layer_identity,
        layer_history_summary,
        layer_recent_messages,
        layer_task_context,
        layer_environment,
        layer_working_set,
        layer_user_question,
        token_stats: PromptTokenStats { total_tokens, ..token_stats },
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
) -> PromptBuildResult {
    build_prompt_layers(
        workspace_root,
        working_dir,
        task_id,
        agent_id,
        Some(request),
        user_message,
        PromptBuildConfig::full(),
    ).await
}

/// Build export prompt for tasks.export_prompt (no Identity).
pub async fn build_export_prompt(
    workspace_root: &PathBuf,
    working_dir: &PathBuf,
    task_id: &str,
    agent_id: &str,
    request: Option<&RunsStartParams>,
    user_message: Option<&str>,
) -> PromptBuildResult {
    build_prompt_layers(
        workspace_root,
        working_dir,
        task_id,
        agent_id,
        request,
        user_message,
        PromptBuildConfig::export(),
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

/// Build PromptBuilder for a run with all context layers.
///
/// Returns the PromptBuilder with:
/// - Layer 1: Identity (set by PromptBuilder::new)
/// - Layer 4: Task Context (TASK.md from expanded_dirs)
/// - Layer 5: Environment (working_dir + UI context)
/// - Layer 6: Working Set (files from tab_attention + user mentioned)
pub fn build_prompt_for_run(
    workspace_root: &PathBuf,
    working_dir: &PathBuf,
    task_id: &str,
    agent_id: &str,
    request: &RunsStartParams,
    agent_dir: PathBuf,
    user_message: Option<&str>,
) -> PromptBuilder {
    let mut prompt_builder = PromptBuilder::new(
        if utils::is_agent_mode(task_id) { None } else { Some(working_dir.clone()) },
        Some(agent_dir.clone()),
    ).with_working_dir(working_dir.clone());

    // Inject UI context
    if let Some(ref ctx) = request.context {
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

    // Layer 4 & Layer 6: Only for task mode (not agent mode)
    if !utils::is_agent_mode(task_id) {
        // Layer 4: Task Context (TASK.md from expanded_dirs)
        prompt_builder = inject_layer4_task_context(prompt_builder, request, working_dir, task_id);

        // Layer 6: Working Set (from tab_attention + user mentioned)
        prompt_builder = inject_layer6_working_set(prompt_builder, request, working_dir, user_message);
    }

    prompt_builder
}

/// Inject Layer 4: Task Context from root TASK.md, skills summary, and expanded_dirs.
///
/// Loads:
/// 1. Root TASK.md as primary task definition
/// 2. skills/skill_summary.md if exists (skills available for this task)
/// 3. Expanded directory TASK.md files as supplementary definitions
pub(super) fn inject_layer4_task_context(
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

/// Inject Layer 6: Working Set from tab_attention with scoring.
///
/// Scoring algorithm:
/// | Condition | Score |
/// |-----------|-------|
/// | Currently focused | +5 |
/// | User mentioned in message | +2 |
/// | Focus time > 5s | +2 |
/// | Recently activated (< 60s) | +1 |
/// | Was edited (user_edited) | +3 |
pub(super) fn inject_layer6_working_set(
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