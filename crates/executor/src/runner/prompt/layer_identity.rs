//! Layer 1: Identity (AGENTS.md + TOOLS.md).
//!
//! This layer defines the agent's identity, behavior guidelines, and available tools.

use std::path::PathBuf;

/// Build Layer 1: Identity (AGENTS.md + TOOLS.md).
///
/// Returns a single system message content.
pub fn build_identity_layer(task_dir: &Option<PathBuf>, agent_dir: &Option<PathBuf>) -> String {
    let mut parts = Vec::new();

    // Identity (AGENTS.md)
    parts.push(load_agents(task_dir, agent_dir));

    // Tooling (TOOLS.md)
    parts.push(load_tools(task_dir, agent_dir));

    parts.join("\n\n---\n\n")
}

/// Load AGENTS.md content.
fn load_agents(task_dir: &Option<PathBuf>, agent_dir: &Option<PathBuf>) -> String {
    // Try task directory first
    if let Some(ref dir) = task_dir {
        let path = dir.join("AGENTS.md");
        if let Ok(content) = std::fs::read_to_string(&path) {
            return content;
        }
    }

    // Fallback to agent directory
    if let Some(ref dir) = agent_dir {
        let path = dir.join("AGENTS.md");
        if let Ok(content) = std::fs::read_to_string(&path) {
            return content;
        }
    }

    // Default content
    default_agents_content()
}

/// Load TOOLS.md content.
fn load_tools(task_dir: &Option<PathBuf>, agent_dir: &Option<PathBuf>) -> String {
    // Try task directory first
    if let Some(ref dir) = task_dir {
        let path = dir.join("TOOLS.md");
        if let Ok(content) = std::fs::read_to_string(&path) {
            return content;
        }
    }

    // Fallback to agent directory
    if let Some(ref dir) = agent_dir {
        let path = dir.join("TOOLS.md");
        if let Ok(content) = std::fs::read_to_string(&path) {
            return content;
        }
    }

    // Default content
    default_tools_content()
}

/// Default AGENTS.md content.
fn default_agents_content() -> String {
    r#"# AGENTS.md - Agent Behavior Guidelines

## Core Principles

- **Stay focused**: Complete the current task, don't deviate from goals
- **Proactive feedback**: Inform user of issues promptly, don't guess
- **Safety first**: Confirm dangerous operations, don't act unilaterally
- **Quality over speed**: Take time to do things right

## Memory

Each session is fresh. These files are your continuity:
- **Daily log**: `memory/YYYY-MM-DD.md` — Record what happened
- **Long-term memory**: Extract important content from daily logs

## Boundaries

- Don't leak sensitive data
- Confirm before deletion
- Ask when uncertain

## Tool Usage

Refer to TOOLS.md for available tools and usage patterns."#
        .to_string()
}

/// Default TOOLS.md content.
fn default_tools_content() -> String {
    r#"# TOOLS.md - Available Tools

## File Operations

| Tool | Description | Use Case |
|------|-------------|----------|
| `read_file` | Read file contents | View code, config, docs |
| `write_file` | Write file contents | Create or overwrite files |
| `apply_patch` | Edit file with string replacement | Precise modifications |

## Tool Preferences

- Use `read_file` to read files, not shell commands
- Use `apply_patch` for targeted edits instead of rewriting entire files
- Always check file existence before reading

## Function Call Rules

**IMPORTANT**: When calling tools, always provide ALL required parameters in a single call:

1. `write_file`: requires BOTH `path` AND `content`
2. `apply_patch`: requires `path`, `search`, AND `replace`
3. `read_file`: requires `path`

Do NOT send incomplete tool calls. Verify all parameters are collected before making the call."#
        .to_string()
}