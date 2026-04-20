//! Prompt utilities - Helper functions for prompt building.

use std::path::PathBuf;
use std::collections::HashMap;

use super::types::{RelatedFile, UiContext};

/// Infer file type from extension.
pub fn infer_file_type(path: &str) -> &'static str {
    let path_lower = path.to_lowercase();
    if path_lower.ends_with(".md") { "markdown" }
    else if path_lower.ends_with(".py") { "python" }
    else if path_lower.ends_with(".rs") { "rust" }
    else if path_lower.ends_with(".js") { "javascript" }
    else if path_lower.ends_with(".ts") { "typescript" }
    else if path_lower.ends_with(".tsx") { "typescript" }
    else if path_lower.ends_with(".jsx") { "javascript" }
    else if path_lower.ends_with(".json") { "json" }
    else if path_lower.ends_with(".yaml") || path_lower.ends_with(".yml") { "yaml" }
    else if path_lower.ends_with(".toml") { "toml" }
    else if path_lower.ends_with(".html") { "html" }
    else if path_lower.ends_with(".css") { "css" }
    else if path_lower.ends_with(".go") { "go" }
    else if path_lower.ends_with(".java") { "java" }
    else if path_lower.ends_with(".c") { "c" }
    else if path_lower.ends_with(".cpp") || path_lower.ends_with(".cc") { "cpp" }
    else if path_lower.ends_with(".sh") { "shell" }
    else if path_lower.ends_with(".sql") { "sql" }
    else { "unknown" }
}

/// Remove YAML frontmatter from content.
pub fn remove_frontmatter(content: &str) -> String {
    if !content.starts_with("---\n") {
        return content.to_string();
    }

    // Find the closing ---
    let end_marker = content[4..].find("\n---\n");
    if end_marker.is_none() {
        return content.to_string();
    }

    let end_idx = end_marker.unwrap() + 4;
    let body = &content[end_idx + 5..];
    body.trim().to_string()
}

/// Load file content from working directory.
///
/// Returns None if file doesn't exist or can't be read.
pub fn load_file_content(working_dir: &PathBuf, relative_path: &str) -> Option<String> {
    let file_path = working_dir.join(relative_path);
    if file_path.exists() && file_path.is_file() {
        std::fs::read_to_string(&file_path).ok()
    } else {
        None
    }
}

/// Extract file names mentioned in user message.
///
/// Looks for patterns like:
/// - "TODO.md" (bare filename)
/// - "src/main.rs" (relative path)
/// - "你看一下 AGENTS.md" (Chinese context)
fn extract_mentioned_files(user_message: &str) -> Vec<String> {
    let mut mentioned = Vec::new();

    // Common file extensions to look for
    let extensions = ["md", "rs", "py", "js", "ts", "tsx", "jsx", "json", "yaml", "yml",
                      "toml", "html", "css", "go", "java", "c", "cpp", "sh", "sql", "txt"];

    // Split message into words and check each
    for word in user_message.split_whitespace() {
        // Check for file paths with extensions
        for ext in &extensions {
            let ext_with_dot = format!(".{}", ext);
            if word.ends_with(&ext_with_dot) {
                // Clean up the word (remove punctuation, quotes, etc.)
                let clean_path = word
                    .replace("\"", "")
                    .replace("'", "")
                    .replace("`", "")
                    .replace(",", "")
                    .replace(".", "")  // Trailing punctuation
                    .trim()
                    .to_string();

                // Skip if it's just the extension
                if clean_path.len() > ext.len() + 1 {
                    mentioned.push(clean_path);
                }
            }
        }

        // Also check for quoted paths
        if word.starts_with("`") || word.starts_with("\"") || word.starts_with("'") {
            let clean = word
                .replace("`", "")
                .replace("\"", "")
                .replace("'", "")
                .trim()
                .to_string();

            for ext in &extensions {
                if clean.ends_with(&format!(".{}", ext)) {
                    mentioned.push(clean);
                    break;
                }
            }
        }
    }

    mentioned
}

/// Score configuration for related files.
const SCORE_WRITE_FILE: u32 = 3;      // Recently written (highest priority)
const SCORE_USER_MENTIONED: u32 = 2;   // User mentioned in message
const SCORE_FOCUS_TIME_5S: u32 = 2;    // Focus time > 5s
const SCORE_RECENTLY_ACTIVATED: u32 = 1; // Last activated < 60s
const SCORE_FOCUSED_FILE: u32 = 5;     // Currently focused (highest)

/// Internal struct for scoring files.
#[derive(Debug)]
struct ScoredFile {
    path: String,
    source: String,
    relevance_reasons: Vec<String>,
    content: Option<String>,
    score: u32,
}

/// Extract related files from UI context and tab attention with scoring.
///
/// Scoring algorithm (from TODO.trace优化.md):
/// | Condition | Score |
/// |-----------|-------|
/// | Just written (write_file) | +3 |
/// | User mentioned | +2 |
/// | Focus time > 5s | +2 |
/// | Recently activated (< 60s) | +1 |
/// | Currently focused | +5 (implicit highest) |
///
/// # Arguments
/// * `ui_context` - UI context with selection and tab_attention
/// * `working_dir` - Working directory path
/// * `user_message` - Optional user message to extract mentioned files
///
/// # Returns
/// Vec of RelatedFile sorted by score (descending), max 3 files
pub fn extract_related_files_with_attention(
    ui_context: &UiContext,
    working_dir: &PathBuf,
    user_message: Option<&str>,
) -> Vec<RelatedFile> {
    // Infer focused_file from tab_attention (last_activated_sec_ago=0)
    let focused_file = ui_context.infer_focused_file();
    let tab_attention = ui_context.tab_attention.as_ref();

    tracing::info!(
        "[Layer6] extract_related_files: working_dir={}, focused_file={}, tab_attention={}",
        working_dir.display(),
        focused_file.unwrap_or("none"),
        tab_attention.map(|ta| ta.last_focused.len()).unwrap_or(0)
    );

    // Debug: log tab_attention details
    if let Some(ref ta) = tab_attention {
        for (i, f) in ta.last_focused.iter().enumerate() {
            tracing::info!(
                "[Layer6] tab_attention[{}]: path={}, focus_time_sec={}, last_activated_sec_ago={}, was_edited={}",
                i, f.path, f.focus_time_sec, f.last_activated_sec_ago, f.was_edited
            );
        }
    }

    let mut file_scores: HashMap<String, ScoredFile> = HashMap::new();

    // Extract files mentioned by user
    let mentioned_files = user_message
        .map(|msg| extract_mentioned_files(msg))
        .unwrap_or_default();

    // 1. Active File (focused_file) - highest priority (+5)
    if let Some(file) = focused_file {
        tracing::info!("[Layer6] Processing focused_file: {}", file);
        let content = load_file_content(working_dir, file);
        tracing::info!("[Layer6] focused_file content loaded: {} bytes", content.as_ref().map(|c| c.len()).unwrap_or(0));
        file_scores.insert(
            file.to_string(),
            ScoredFile {
                path: file.to_string(),
                source: "editor_buffer".to_string(),
                relevance_reasons: vec!["user_focused".to_string()],
                content,
                score: SCORE_FOCUSED_FILE,
            },
        );
    } else {
        tracing::info!("[Layer6] No focused_file provided");
    }

    // 2. User mentioned files (+2)
    for mentioned in &mentioned_files {
        if let Some(existing) = file_scores.get_mut(mentioned) {
            existing.score += SCORE_USER_MENTIONED;
            existing.relevance_reasons.push("user_mentioned".to_string());
        } else {
            let content = load_file_content(working_dir, mentioned);
            file_scores.insert(
                mentioned.clone(),
                ScoredFile {
                    path: mentioned.clone(),
                    source: "workspace".to_string(),
                    relevance_reasons: vec!["user_mentioned".to_string()],
                    content,
                    score: SCORE_USER_MENTIONED,
                },
            );
        }
    }

    // 3. Last Focused Files from tab_attention
    if let Some(ref ta) = tab_attention {
        tracing::info!("[Layer6] Processing tab_attention last_focused: {} files", ta.last_focused.len());
        for lf in &ta.last_focused {
            tracing::info!(
                "[Layer6] tab_attention file: path={}, focus_time_sec={}, last_activated_sec_ago={}, was_edited={}",
                lf.path, lf.focus_time_sec, lf.last_activated_sec_ago, lf.was_edited
            );
            // Skip if already added (will just add scores)
            let mut score = 0u32;
            let mut reasons = Vec::new();

            // Focus time > 5s (+2)
            if lf.focus_time_sec > 5 {
                score += SCORE_FOCUS_TIME_5S;
                reasons.push("focus_time_5s".to_string());
            }

            // Recently activated < 60s (+1)
            if lf.last_activated_sec_ago < 60 {
                score += SCORE_RECENTLY_ACTIVATED;
                reasons.push("recently_activated".to_string());
            }

            // Was edited (+3 - treated as write_file)
            if lf.was_edited {
                score += SCORE_WRITE_FILE;
                reasons.push("user_edited".to_string());
            }

            if score > 0 || reasons.is_empty() {
                // Add basic reason if no special conditions
                if reasons.is_empty() {
                    reasons.push("user_viewed_in_tab".to_string());
                }

                if let Some(existing) = file_scores.get_mut(&lf.path) {
                    existing.score += score;
                    existing.relevance_reasons.extend(reasons);
                } else {
                    let content = load_file_content(working_dir, &lf.path);
                    file_scores.insert(
                        lf.path.clone(),
                        ScoredFile {
                            path: lf.path.clone(),
                            source: "workspace".to_string(),
                            relevance_reasons: reasons,
                            content,
                            score,
                        },
                    );
                }
            }
        }
    }

    // Sort by score (descending) and take top 3
    let mut scored_files: Vec<_> = file_scores.values().collect();
    scored_files.sort_by(|a, b| b.score.cmp(&a.score));

    // Convert to RelatedFile
    scored_files
        .into_iter()
        .take(3)
        .map(|sf| RelatedFile {
            path: sf.path.clone(),
            source: sf.source.clone(),
            relevance: sf.relevance_reasons.join(", "),
            content: sf.content.clone(),
            score: sf.score,
        })
        .collect()
}