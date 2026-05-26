//! ArtifactTrace API - WebSocket API 层
//!
//! 提供 Task/Run/Step/Artifact/Trace 的 WebSocket 接口
//! HTTP 提供 /health 健康检查、Chrome 管理、文件操作接口

pub mod config;
pub mod routes;
pub mod ws;
pub mod error;
pub mod run_registry;
pub mod file_watcher;
pub mod agent_registry;
pub mod callagent_handler;
pub mod chrome;
pub mod mcp;
pub mod history;
pub mod http;
pub mod oauth_event;

pub use routes::{create_app, run_server, health_check};
pub use error::ApiError;
pub use config::{init_settings, init_settings_from, get_settings, get_workspace_root, reload_settings};
pub use run_registry::{RunRegistry, get_run_registry, init_run_registry};
pub use agent_registry::{
    AgentCache, init_agent_registry, get_agent, get_agents_md, get_tools_md,
    get_agent_cache, reload_agent, remove_agent, list_agent_ids, get_all_agents,
};
pub use callagent_handler::{ApiCallAgentHandler, init_call_agent_handler,
    init_external_agent_event_handler, init_external_agent_queue_next_handler};
pub use history::{
    HistoryManager, TaskHistoryState, HistorySummary, CompactResult, TokenEstimate,
    get_history_manager, init_history_manager,
};
pub use oauth_event::{
    OAuthProviderReady, init_oauth_event_channel, subscribe_oauth_events, broadcast_oauth_provider_ready,
};