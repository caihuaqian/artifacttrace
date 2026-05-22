//! Prompt Injection - Prompt Layer 注入函数

use std::path::PathBuf;

use artifacttrace_executor::{
    PromptBuilder, UiContext, TextSelection,
    TabAttentionSummary, LastFocusedFile, extract_related_files_with_attention,
    RelatedFile,
};
use artifacttrace_core::{InjectionPlan, InjectMode, ExcerptStrategy};

use crate::ws::message::RunsStartParams;

/// Inject Task Context from root TASK.md, skills summary, and expanded_dirs.
///
/// Loads:
/// 1. Root TASK.md as primary task definition
/// 2. skills/skill_summary.md if exists (skills available for this task)
/// 3. Expanded directory TASK.md files as supplementary definitions
pub fn inject_task_context(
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
pub fn inject_working_set(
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
pub fn inject_task_context_from_plan(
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
pub fn inject_working_set_from_plan(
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
                        last_activated_sec_ago: 0,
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
pub fn extract_excerpt(path: &PathBuf, strategy: ExcerptStrategy) -> Option<String> {
    use super::injection_plan_builder::extract_excerpt as builder_extract_excerpt;
    builder_extract_excerpt(path, strategy)
}