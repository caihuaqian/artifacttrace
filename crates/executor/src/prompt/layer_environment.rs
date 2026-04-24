//! Layer 5: Current Environment (Working Directory + UI Context).
//!
//! This layer describes the current working environment and UI state.

use chrono::Datelike;

use super::types::UiContext;
use super::utils::infer_file_type;

/// Build Layer 5: Current Environment (Working Directory + UI Context).
///
/// Returns empty string if no environment context is available.
pub fn build_environment_layer(
    working_dir: &Option<std::path::PathBuf>,
    ui_context: &Option<UiContext>,
    extra_context: &[String],
    task_dir: &Option<std::path::PathBuf>,
) -> String {
    build_context_section(working_dir, ui_context, extra_context, task_dir)
}

/// Build unified context section (Environment + User Focus).
fn build_context_section(
    working_dir: &Option<std::path::PathBuf>,
    ui_context: &Option<UiContext>,
    extra_context: &[String],
    task_dir: &Option<std::path::PathBuf>,
) -> String {
    let has_working_dir = working_dir.is_some();
    let has_ui_context = ui_context.as_ref().map_or(false, |ctx| {
        ctx.infer_focused_file().is_some() || ctx.selection.is_some()
    });

    if !has_working_dir && !has_ui_context && extra_context.is_empty() {
        return String::new();
    }

    let mut section = String::new();

    // Environment subsection
    if let Some(ref dir) = working_dir {
        section.push_str("## Workspace\n");

        let now = chrono::Local::now();
        let time_str = now.format("%Y-%m-%d %H:%M:%S %Z").to_string();
        let weekday = now.weekday();

        section.push_str(&format!("- **Current Time**: {} ({})\n", time_str, weekday));
        section.push_str(&format!("- **Working Directory**: `{}`\n\n", dir.display()));

        // List top-level items
        if dir.exists() {
            section.push_str("- **Relevant paths**:\n");
            if let Ok(entries) = std::fs::read_dir(dir) {
                let mut dirs: Vec<String> = Vec::new();
                let mut files: Vec<String> = Vec::new();

                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    if name.starts_with('.') {
                        continue;
                    }
                    if entry.path().is_dir() {
                        dirs.push(format!("  - `{}/`", name));
                    } else {
                        files.push(format!("  - `{}`", name));
                    }
                }

                dirs.sort();
                files.sort();

                for d in dirs {
                    section.push_str(&d);
                    section.push_str("\n");
                }
                for f in files {
                    section.push_str(&f);
                    section.push_str("\n");
                }
            }
        }

        // Git branch info (if available)
        let git_branch = get_git_branch(dir);
        if let Some(branch) = git_branch {
            section.push_str(&format!("- **Git Branch**: `{}`\n", branch));
        }
    }

    // UI context subsection (brief summary only, selection content goes to Layer 6)
    if let Some(ref ctx) = ui_context {
        let ui_section = build_ui_state_summary(ctx, task_dir);
        if !ui_section.is_empty() {
            section.push_str("\n");
            section.push_str(&ui_section);
        }
    }

    // Extra context
    if !extra_context.is_empty() {
        section.push_str("\n## Additional Context\n\n");
        for ctx in extra_context {
            section.push_str(ctx);
            section.push_str("\n\n");
        }
    }

    section
}

/// Build UI State summary section (metadata only, no content).
fn build_ui_state_summary(context: &UiContext, task_dir: &Option<std::path::PathBuf>) -> String {
    let focused_file = context.infer_focused_file();
    if focused_file.is_none() && context.selection.is_none() {
        return String::new();
    }

    let mut section = String::new();
    section.push_str("## UI State\n");

    // Active File metadata
    if let Some(file) = focused_file {
        section.push_str(&format!("- **Active file**: `{}`\n", file));

        // Show file metadata (size, type)
        if let Some(ref dir) = task_dir {
            let file_path = dir.join(file);
            if file_path.exists() && file_path.is_file() {
                if let Ok(content) = std::fs::read_to_string(&file_path) {
                    let size = content.len();
                    section.push_str(&format!("  - Size: {} bytes\n", size));
                    section.push_str(&format!("  - Type: {}\n", infer_file_type(file)));
                }
            }
        }
    }

    // Selection summary (location only, content goes to Layer 6)
    if let Some(ref sel) = context.selection {
        section.push_str(&format!(
            "- **Selection**: lines {}-{} ({} bytes)\n",
            sel.start_line, sel.end_line, sel.byte_count
        ));
    }

    section
}

/// Get current git branch (if available).
fn get_git_branch(dir: &std::path::Path) -> Option<String> {
    let git_dir = dir.join(".git");
    if !git_dir.exists() {
        return None;
    }

    // Try to read HEAD file
    let head_path = git_dir.join("HEAD");
    if let Ok(head_content) = std::fs::read_to_string(&head_path) {
        // HEAD content is like "ref: refs/heads/branch-name" or just a commit hash
        if head_content.starts_with("ref: refs/heads/") {
            let branch = head_content.trim()
                .strip_prefix("ref: refs/heads/")
                .map(|s| s.to_string());
            return branch;
        } else {
            // Detached HEAD, show commit hash
            let hash = head_content.trim().to_string();
            if hash.len() >= 7 {
                return Some(format!("detached@{}", &hash[..7]));
            }
        }
    }

    None
}