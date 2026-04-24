//! Layer 4: Task Context (TASK.md + Skills).
//!
//! This layer contains task-specific context from TASK.md files and skills summary.
//!
//! Priority order:
//! 1. Root TASK.md (Primary Task Definition)
//! 2. Skills Summary (skills/skill_summary.md)
//! 3. Subdirectory TASK.md (Supplementary definitions)
//! 4. Task Context Rules (Hierarchy guidance)

use super::utils::remove_frontmatter;

/// Task Context Rules - Hierarchy guidance for the agent.
const TASK_CONTEXT_RULES: &str = r#"
## Task Context Rules

- The root TASK.md is the authoritative definition of the overall task.
- A subdirectory TASK.md may be more relevant when the user's current focus, selected files, or working set are inside that subdirectory.
- When local subtask details do not conflict with the root task, follow both.
- When they conflict, prefer the root task unless the user explicitly asks to work within the local subtask scope.
- A TODO.md file may exist in the task root to track execution progress and collaboration state. Read it when progress, status, or pending steps are relevant to the user's request.
"#;

/// Build Layer 4: Task Context (TASK.md + Skills Summary).
///
/// Returns None if no task context is available.
///
/// Layer structure (方案A: Primary + Supplementary):
/// 1. Primary Task Definition (root TASK.md)
/// 2. Skills Summary (skills/skill_summary.md)
/// 3. Subdirectory Task Definitions (expanded dirs)
/// 4. Task Context Rules
pub fn build_task_context_layer(
    _skills: &[(String, String)],
    task_definition: &Option<String>,
    skills_summary: &Option<String>,
    subdir_task_mds: &[(String, String)],
) -> Option<String> {
    if task_definition.is_none() && skills_summary.is_none() && subdir_task_mds.is_empty() {
        return None;
    }

    let mut parts = Vec::new();

    // 1. Primary Task Definition (root TASK.md) - highest priority
    if let Some(ref content) = task_definition {
        let clean_content = remove_frontmatter(content);
        parts.push(format!("## Primary Task Definition\n\n{}", clean_content));
    }

    // 2. Skills Summary (skills/skill_summary.md)
    if let Some(ref content) = skills_summary {
        let clean_content = remove_frontmatter(content);
        parts.push(format!("## Skills Summary\n\n> Source: skills/skill_summary.md\n\n{}", clean_content));
    }

    // 3. Subdirectory Task Definitions - supplementary
    if !subdir_task_mds.is_empty() {
        let subdir_section = subdir_task_mds
            .iter()
            .map(|(path, content)| {
                let clean_content = remove_frontmatter(content);
                let dir_name = path.replace("/TASK.md", "");
                format!("### {}/TASK.md\n\n{}", dir_name, clean_content)
            })
            .collect::<Vec<_>>()
            .join("\n\n");
        parts.push(format!("## Subdirectory Tasks (expanded directories)\n\n{}", subdir_section));
    }

    // 4. Task Context Rules - always append at the end
    parts.push(TASK_CONTEXT_RULES.to_string());

    let content = parts.join("\n\n");
    Some(format!("# Task Context\n\n{}", content))
}

/// Check if Layer 4 has any content.
pub fn has_task_context(
    _skills: &[(String, String)],
    task_definition: &Option<String>,
    skills_summary: &Option<String>,
    subdir_task_mds: &[(String, String)],
) -> bool {
    task_definition.is_some() || skills_summary.is_some() || !subdir_task_mds.is_empty()
}