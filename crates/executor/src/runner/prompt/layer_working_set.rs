//! Layer 6: Working Set (Related Files + Selected Code).
//!
//! This layer contains file contents from focused tabs and recently viewed files,
//! plus selected code snippets from the active file.
//!
//! Scoring algorithm:
//! | Condition | Score |
//! |-----------|-------|
//! | Currently focused | +5 |
//! | User mentioned in message | +2 |
//! | Focus time > 5s | +2 |
//! | Recently activated (< 60s) | +1 |
//! | Was edited (user_edited) | +3 |

use super::types::{RelatedFile, UiContext};
use super::utils::infer_file_type;

/// Constants for Working Set.
const WORKING_SET_MAX_FILES: usize = 3;           // 最多 3 个文件（由 scoring 决定）
const WORKING_SET_MAX_TOTAL_CHARS: usize = 25000; // 总字符上限
const ACTIVE_FILE_TRUNCATE: usize = 20000;        // Active File 单文件上限
const RELATED_FILE_TRUNCATE: usize = 5000;        // Related File 单文件上限

/// Build Layer 6: Current Working Set (Related Files + Selected Code).
///
/// Returns None if no related files are available.
/// If ui_context has selection and it matches the active file, inject selected code.
pub fn build_working_set_layer(related_files: &[RelatedFile], ui_context: Option<&UiContext>) -> Option<String> {
    if related_files.is_empty() {
        tracing::info!("[Layer6] build_working_set_layer: no related_files, returning None");
        return None;
    }

    tracing::info!(
        "[Layer6] build_working_set_layer: {} files, ui_context_focused={}, ui_context_selection={}",
        related_files.len(),
        ui_context.as_ref().and_then(|ctx| ctx.infer_focused_file()).unwrap_or("none"),
        ui_context.as_ref().map(|ctx| ctx.selection.is_some()).unwrap_or(false)
    );

    let mut section = String::new();
    section.push_str("# Current Working Set\n\n");
    section.push_str("## Working Set Rules\n\n");
    section.push_str("- This layer contains the latest known contents or excerpts of files relevant to the task.\n");
    section.push_str("- Files are selected by a scoring algorithm based on user attention and context.\n");
    section.push_str("- Higher scored files appear first. Score breakdown shown in metadata.\n");
    section.push_str("- Prefer this layer over historical file contents implied by Layer 3.\n");
    section.push_str("- Content may be full, excerpted, or summarized based on relevance and size.\n");
    section.push_str("- Selected code from the active file is included if the user made a selection.\n\n");

    let mut total_chars = 0;
    let mut files_included = 0;

    for file in related_files {
        if files_included >= WORKING_SET_MAX_FILES {
            break;
        }

        // Check if this file matches the focused file (for selection injection)
        let focused_file = ui_context.as_ref().and_then(|ctx| ctx.infer_focused_file());
        let is_focused = focused_file.map(|f| f == file.path).unwrap_or(false);
        let selection = if is_focused {
            ui_context.and_then(|ctx| ctx.selection.as_ref())
        } else {
            None
        };

        tracing::info!(
            "[Layer6] processing file '{}': is_focused={}, has_selection_for_this_file={}",
            file.path, is_focused, selection.is_some()
        );

        let file_section = build_file_section(file, selection);
        let section_chars = file_section.chars().count();

        if total_chars + section_chars <= WORKING_SET_MAX_TOTAL_CHARS {
            section.push_str(&file_section);
            total_chars += section_chars;
            files_included += 1;
        }
    }

    Some(section)
}

/// Build a single file section for Working Set.
/// If selection is provided, inject selected code snippet.
fn build_file_section(file: &RelatedFile, selection: Option<&super::types::TextSelection>) -> String {
    let mut section = String::new();

    // Determine if this is active file
    let is_active = file.relevance.contains("user_focused") || file.source == "editor_buffer";
    let truncate_size = if is_active { ACTIVE_FILE_TRUNCATE } else { RELATED_FILE_TRUNCATE };

    // Header
    if is_active {
        section.push_str(&format!("## Active File: `{}`\n\n", file.path));
    } else {
        section.push_str(&format!("## Related File: `{}`\n\n", file.path));
    }

    // Metadata
    section.push_str(&format!("- **Path**: `{}`\n", file.path));
    section.push_str(&format!("- **Source**: {}\n", file.source));
    section.push_str(&format!("- **Type**: {}\n", infer_file_type(&file.path)));
    section.push_str(&format!("- **Relevance**: {}\n", file.relevance));
    section.push_str(&format!("- **Score**: {} (higher = more relevant)\n", file.score));

    // Content
    if let Some(ref content) = file.content {
        let size = content.len();
        section.push_str(&format!("- **Size**: {} bytes\n", size));

        if content.len() <= truncate_size {
            // Full content
            section.push_str("- **Content status**: full\n\n");
            section.push_str(&format!("```{}\n", infer_file_type(&file.path)));
            section.push_str(content);
            if !content.ends_with("\n") {
                section.push_str("\n");
            }
            section.push_str("```\n\n");
        } else {
            // Truncated content
            let truncated: String = content.chars().take(truncate_size).collect();
            section.push_str(&format!("- **Content status**: truncated ({} chars shown)\n\n", truncate_size));
            section.push_str(&format!("```{}\n", infer_file_type(&file.path)));
            section.push_str(&truncated);
            if !truncated.ends_with("\n") {
                section.push_str("\n");
            }
            section.push_str("```\n\n");
        }
    } else {
        // No content
        section.push_str("- **Content status**: file_not_found\n\n");
        section.push_str(&format!("```{}\n\n```\n\n", infer_file_type(&file.path)));
    }

    // Inject selected code if available
    if let Some(sel) = selection {
        section.push_str("### Selected Code\n\n");
        section.push_str(&format!(
            "- **Location**: lines {}-{}\n",
            sel.start_line, sel.end_line
        ));
        section.push_str(&format!("- **Size**: {} bytes\n\n", sel.byte_count));
        section.push_str(&format!("```{}\n", infer_file_type(&file.path)));
        section.push_str(&sel.text);
        if !sel.text.ends_with("\n") {
            section.push_str("\n");
        }
        section.push_str("```\n\n");
    }

    section
}

/// Check if Layer 6 has any content.
pub fn has_working_set(related_files: &[RelatedFile]) -> bool {
    !related_files.is_empty()
}