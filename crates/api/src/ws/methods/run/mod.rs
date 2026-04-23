//! Run 模块
//!
//! 处理 Run 相关的 WebSocket 消息和调度。

mod handlers;
mod scheduler;
pub mod utils;

// Re-export public API
pub use handlers::{handle_runs, handle_runs_with_sub, init_scheduler, handle_tools_cancel_by_tool_call_id};

// Re-export unified prompt builders for other modules
pub use scheduler::{
    PromptBuildConfig, PromptBuildResult, PromptTokenStats,
    build_prompt_layers,
    build_full_prompt,
    build_export_prompt,
    get_history_layer_stats,
    get_previous_summary_for_compact,
};