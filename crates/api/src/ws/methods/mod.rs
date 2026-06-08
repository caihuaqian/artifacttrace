//! WebSocket 方法实现
//!
//! JSON-RPC 风格的方法处理

pub mod task;
pub mod run;
pub mod trace;
pub mod system;
pub mod agent;
pub mod artifact;
pub mod settings;
pub mod tools;
pub mod history;
pub mod external_agents;
pub mod knowledge_sync;

pub use task::handle_tasks;
pub use run::{handle_runs, handle_runs_with_sub};
pub use trace::handle_trace;
pub use system::handle_system;
pub use agent::{handle_agents, handle_agents_with_sub};
pub use artifact::handle_artifacts;
pub use settings::handle_settings;
pub use tools::handle_tools;
pub use history::handle_history;
pub use external_agents::handle_external_agents;
pub use knowledge_sync::handle_knowledge_sync;

// 导出 init_scheduler 供服务器启动时调用
pub use run::init_scheduler;