//! ArtifactTrace API - WebSocket API 层
//!
//! 提供 Task/Run/Step/Artifact/Trace 的 WebSocket 接口
//! HTTP 提供 /health 健康检查、Chrome 管理、Memory Gateway、文件操作接口

pub mod agent_registry;
pub mod callagent_handler;
pub mod chrome;
pub mod clipboard;
pub mod config;
pub mod daemon;
pub mod error;
pub mod file_watcher;
pub mod history;
pub mod http;
pub mod mcp;
pub mod memory_gateway;
pub mod persistent_services;
pub mod routes;
pub mod run_registry;
pub mod ws;

pub use agent_registry::{
    get_agent, get_agent_cache, get_agents_md, get_all_agents, get_tools_md, init_agent_registry,
    list_agent_ids, reload_agent, remove_agent, AgentCache,
};
pub use callagent_handler::{
    init_call_agent_handler, init_external_agent_event_handler,
    init_external_agent_queue_next_handler, ApiCallAgentHandler,
};
pub use config::{
    get_settings, get_workspace_root, init_settings, init_settings_from, reload_settings,
};
pub use error::ApiError;
pub use history::{
    get_history_manager, init_history_manager, CompactResult, HistoryManager, HistorySummary,
    TaskHistoryState, TokenEstimate,
};
pub use routes::{create_app, health_check, run_server};
pub use run_registry::{get_run_registry, init_run_registry, RunRegistry};
