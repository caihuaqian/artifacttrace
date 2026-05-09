//! Prompt types - Data structures for prompt building.
//!
//! These types are used across all prompt layers.

use std::path::PathBuf;
use artifacttrace_core::ToolPermissions;

/// UI context for injecting user focus information into the prompt.
#[derive(Debug, Clone, Default)]
pub struct UiContext {
    /// Selected text information
    pub selection: Option<TextSelection>,
    /// Tab attention info (focused file is first tab with last_activated_at=0)
    pub tab_attention: Option<TabAttentionSummary>,
}

impl UiContext {
    /// Infer focused file from tab_attention (last_activated_at=0 means currently focused)
    pub fn infer_focused_file(&self) -> Option<&str> {
        self.tab_attention.as_ref().and_then(|ta| {
            ta.last_focused.iter()
                .find(|f| f.last_activated_sec_ago == 0)
                .map(|f| f.path.as_str())
        })
    }
}

/// Selected text information.
#[derive(Debug, Clone)]
pub struct TextSelection {
    /// Selected text content
    pub text: String,
    /// Start line (1-based)
    pub start_line: u32,
    /// End line (1-based)
    pub end_line: u32,
    /// Byte offset from file start (UTF-8)
    pub byte_offset: u64,
    /// Byte length of selection (UTF-8)
    pub byte_count: u64,
}

/// Related file for Working Set (Layer 6).
#[derive(Debug, Clone)]
pub struct RelatedFile {
    /// File path (relative to task directory)
    pub path: String,
    /// Source: "editor_buffer" | "workspace" | "recently_written"
    pub source: String,
    /// Relevance reasons (multiple reasons possible, e.g. "user_mentioned, recently_viewed")
    pub relevance: String,
    /// File content (may be truncated)
    pub content: Option<String>,
    /// Priority score (higher = more relevant)
    pub score: u32,
}

/// Tab attention summary for Working Set (Layer 6).
#[derive(Debug, Clone, Default)]
pub struct TabAttentionSummary {
    /// Last focused files (sorted by last_activated_at, max 5)
    pub last_focused: Vec<LastFocusedFile>,
}

/// Last focused file info.
#[derive(Debug, Clone)]
pub struct LastFocusedFile {
    /// File path (relative to task directory)
    pub path: String,
    /// Focus time in seconds
    pub focus_time_sec: u32,
    /// Last activated seconds ago
    pub last_activated_sec_ago: u32,
    /// Was edited by user
    pub was_edited: bool,
}

/// Prompt builder data container.
///
/// This struct holds all the data needed for building prompt layers.
pub struct PromptData {
    /// Path to task directory (primary source)
    pub task_dir: Option<PathBuf>,
    /// Path to agent directory (fallback source)
    pub agent_dir: Option<PathBuf>,
    /// Working directory path (for context layer)
    pub working_dir: Option<PathBuf>,
    /// Additional context to inject
    pub extra_context: Vec<String>,
    /// UI context (user focus and selection)
    pub ui_context: Option<UiContext>,
    /// Team Context data (Layer 2 - multi-agent context)
    pub team_context: Option<TeamContextData>,
    /// History Summary content (Layer 3)
    pub history_summary: Option<String>,
    /// Skills to inject (skill_id -> content) (Layer 5)
    pub skills: Vec<(String, String)>,
    /// Task definition (TASK.md content) (Layer 5)
    pub task_definition: Option<String>,
    /// Skills summary (skills/skill_summary.md content) (Layer 5)
    pub skills_summary: Option<String>,
    /// Subdirectory TASK.md files (Layer 5)
    pub subdir_task_mds: Vec<(String, String)>,
    /// Related files for Working Set (Layer 7)
    pub related_files: Vec<RelatedFile>,
}

impl Default for PromptData {
    fn default() -> Self {
        Self {
            task_dir: None,
            agent_dir: None,
            working_dir: None,
            extra_context: Vec::new(),
            ui_context: None,
            team_context: None,
            history_summary: None,
            skills: Vec::new(),
            task_definition: None,
            skills_summary: None,
            subdir_task_mds: Vec::new(),
            related_files: Vec::new(),
        }
    }
}

// ============================================================================
// Team Context Data Structures (Layer 2)
// ============================================================================

/// Team context data for multi-agent collaboration (Layer 2).
///
/// Provides context about available agents and tool routing rules.
pub struct TeamContextData {
    /// Current agent ID
    pub current_agent_id: String,
    /// Current agent name (display name)
    pub current_agent_name: String,
    /// Current agent permissions
    pub tool_permissions: ToolPermissions,
    /// Built-in agents (from workspace/agents/)
    pub builtin_agents: Vec<BuiltinAgentInfo>,
    /// External agents (from tasks/{taskId}/.at/external_agents/)
    pub external_agents: Vec<ExternalAgentInfo>,
}

impl TeamContextData {
    /// Check if current agent has call_agent permission
    /// Uses is_tool_allowed() to respect whitelist mode properly
    pub fn can_call_agent(&self) -> bool {
        self.tool_permissions.is_tool_allowed("call_agent", "builtin")
    }

    /// Check if current agent has external_agent tool available
    pub fn has_external_agent_tool(&self) -> bool {
        // external_agent is a builtin tool, check if it's not denied
        self.tool_permissions.is_tool_allowed("external_agent", "builtin")
    }
}

/// Built-in agent info for Team Context.
#[derive(Debug, Clone)]
pub struct BuiltinAgentInfo {
    /// Agent ID (e.g., "阿工", "阿器")
    pub agent_id: String,
    /// Display name
    pub name: String,
    /// Description (from agent.json)
    pub description: Option<String>,
}

/// External agent info for Team Context.
#[derive(Debug, Clone)]
pub struct ExternalAgentInfo {
    /// Agent ID (e.g., "researcher_001")
    pub agent_id: String,
    /// Template ID used to create this agent
    pub template_id: String,
    /// Current status (ready, uninitialized, etc.)
    pub status: String,
    /// Last run summary (if available)
    pub last_run_summary: Option<String>,
}