//! Prompt builder for constructing system prompts.
//!
//! Uses an 8-layer prompt architecture:
//!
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
//!
//! # Path Resolution
//!
//! Prompt files are resolved in this order:
//! 1. Task directory (task specific overrides)
//! 2. Agent directory (agent defaults)
//! 3. Built-in defaults

mod types;
mod utils;
mod layer_identity;
mod layer_team_context;
mod layer_history_summary;
mod layer_task_context;
mod layer_environment;
mod layer_working_set;
mod build;

// Re-export types
pub use types::{UiContext, TextSelection, RelatedFile, TabAttentionSummary, LastFocusedFile, PromptData,
    TeamContextData, BuiltinAgentInfo, ExternalAgentInfo};

// Re-export layer functions
pub use layer_identity::build_identity_layer;
pub use layer_team_context::{build_team_context_layer, has_team_context};
pub use layer_history_summary::build_history_summary_layer;
pub use layer_task_context::{build_task_context_layer, has_task_context};
pub use layer_environment::build_environment_layer;
pub use layer_working_set::{build_working_set_layer, has_working_set};

// Re-export all layers builder
pub use build::build_all_layers;

// Re-export utilities
pub use utils::{infer_file_type, remove_frontmatter, load_file_content, extract_related_files_with_attention};

use std::path::PathBuf;

/// Prompt builder that constructs system prompts from template files.
///
/// Files are loaded from Task or Agent directories based on the Run context.
///
/// This is a convenience wrapper that uses PromptData internally.
pub struct PromptBuilder {
    data: PromptData,
}

impl PromptBuilder {
    /// Create a new PromptBuilder for a Run.
    ///
    /// # Arguments
    /// * `task_dir` - Path to the task directory (contains task.yaml, AGENTS.md, TOOLS.md)
    /// * `agent_dir` - Path to the agent directory (contains agent.yaml, AGENTS.md, TOOLS.md)
    pub fn new(task_dir: Option<PathBuf>, agent_dir: Option<PathBuf>) -> Self {
        Self {
            data: PromptData {
                task_dir,
                agent_dir,
                ..Default::default()
            },
        }
    }

    /// Create from task directory only.
    pub fn from_task(task_dir: PathBuf) -> Self {
        Self {
            data: PromptData {
                task_dir: Some(task_dir),
                ..Default::default()
            },
        }
    }

    /// Create from agent directory only.
    pub fn from_agent(agent_dir: PathBuf) -> Self {
        Self {
            data: PromptData {
                agent_dir: Some(agent_dir),
                ..Default::default()
            },
        }
    }

    /// Set working directory for context layer.
    pub fn with_working_dir(mut self, working_dir: PathBuf) -> Self {
        self.data.working_dir = Some(working_dir);
        self
    }

    /// Add extra context to the prompt.
    pub fn with_context(mut self, context: impl Into<String>) -> Self {
        self.data.extra_context.push(context.into());
        self
    }

    /// Set UI context (user focus and selection).
    pub fn with_ui_context(mut self, context: UiContext) -> Self {
        self.data.ui_context = Some(context);
        self
    }

    /// Set Team Context data (Layer 2 - multi-agent context).
    pub fn with_team_context(mut self, context: TeamContextData) -> Self {
        self.data.team_context = Some(context);
        self
    }

    /// Set History Summary content (Layer 3).
    pub fn with_history_summary(mut self, summary: impl Into<String>) -> Self {
        self.data.history_summary = Some(summary.into());
        self
    }

    /// Set Skills content (Layer 5).
    pub fn with_skills(mut self, skills: Vec<(String, String)>) -> Self {
        self.data.skills = skills;
        self
    }

    /// Set Task definition (Layer 5).
    pub fn with_task_definition(mut self, content: impl Into<String>) -> Self {
        self.data.task_definition = Some(content.into());
        self
    }

    /// Set Skills summary (skills/skill_summary.md content) (Layer 5).
    pub fn with_skills_summary(mut self, content: impl Into<String>) -> Self {
        self.data.skills_summary = Some(content.into());
        self
    }

    /// Set Subdirectory TASK.md files (Layer 5).
    pub fn with_subdir_task_mds(mut self, subdirs: Vec<(String, String)>) -> Self {
        self.data.subdir_task_mds = subdirs;
        self
    }

    /// Set Related files for Working Set (Layer 7).
    pub fn with_related_files(mut self, files: Vec<RelatedFile>) -> Self {
        self.data.related_files = files;
        self
    }

    /// Check if Layer 5 has any content.
    pub fn has_skills(&self) -> bool {
        !self.data.skills.is_empty()
    }

    pub fn has_task_definition(&self) -> bool {
        self.data.task_definition.is_some()
    }

    pub fn has_subdir_task_mds(&self) -> bool {
        !self.data.subdir_task_mds.is_empty()
    }

    pub fn has_related_files(&self) -> bool {
        has_working_set(&self.data.related_files)
    }

    /// Check if UI context is set.
    pub fn has_ui_context(&self) -> bool {
        self.data.ui_context.is_some()
    }

    /// Build Layer 1: Identity (AGENTS.md + TOOLS.md).
    pub fn build_identity_layer(&self) -> String {
        build_identity_layer(&self.data.task_dir, &self.data.agent_dir)
    }

    /// Build Layer 2: Team Context (multi-agent collaboration context).
    pub fn build_team_context_layer(&self) -> Option<String> {
        build_team_context_layer(&self.data.team_context)
    }

    /// Build Layer 3: History Summary (optional).
    pub fn build_history_summary_layer(&self) -> Option<String> {
        build_history_summary_layer(&self.data.history_summary)
    }

    /// Build Layer 5: Task Context (Skills + TASK.md + Skills Summary).
    pub fn build_task_context_layer(&self) -> Option<String> {
        build_task_context_layer(&self.data.skills, &self.data.task_definition, &self.data.skills_summary, &self.data.subdir_task_mds)
    }

    /// Build Layer 6: Current Environment.
    pub fn build_environment_layer(&self) -> String {
        build_environment_layer(&self.data.working_dir, &self.data.ui_context, &self.data.extra_context, &self.data.task_dir)
    }

    /// Build Layer 7: Current Working Set.
    pub fn build_working_set_layer(&self) -> Option<String> {
        build_working_set_layer(&self.data.related_files, self.data.ui_context.as_ref())
    }

    /// Build all layers as ChatMessage array.
    pub fn build_all_layers(&self, user_message: &str, recent_history: &[artifacttrace_llm::ChatMessage]) -> Vec<artifacttrace_llm::ChatMessage> {
        build_all_layers(&self.data, user_message, recent_history)
    }

    // Legacy aliases for backward compatibility
    #[deprecated(note = "Use build_identity_layer() instead")]
    pub fn build_layer1(&self) -> String {
        self.build_identity_layer()
    }

    #[deprecated(note = "Use build_history_summary_layer() instead")]
    pub fn build_layer2(&self) -> Option<String> {
        self.build_history_summary_layer()
    }

    #[deprecated(note = "Use build_environment_layer() instead")]
    pub fn build_layer5(&self) -> String {
        self.build_environment_layer()
    }

    #[deprecated(note = "Use build_working_set_layer() instead")]
    pub fn build_layer6(&self) -> Option<String> {
        self.build_working_set_layer()
    }

    /// Legacy build method - now returns Layer 1 only.
    #[deprecated(note = "Use build_identity_layer() for Layer 1, or build_all_layers() for complete messages")]
    pub fn build(&self) -> String {
        self.build_identity_layer()
    }

    /// Build history header (legacy).
    pub fn build_history_header() -> String {
        "# HISTORY.md - Conversation Context\n\nThe following is the user's request and any previous conversation history.".to_string()
    }
}