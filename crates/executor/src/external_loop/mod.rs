//! External Agent Loop - 外部智能体执行引擎
//!
//! 驱动外部 agent 的执行：runner.sh 执行 → trace.jsonl 监控
//!
//! 公开函数（五个命令）：
//! - execute_init()        - 初始化 session
//! - execute_send()        - 发送消息执行任务
//! - execute_update_context() - 更新上下文
//! - execute_takeover()    - 用户接管
//! - execute_status()      - 查询状态
//!
//! 队列管理：
//! - ExternalAgentQueue - 基于 SESSION_ID 的队列管理
//! - get_external_agent_queue() - 获取全局队列实例

mod registry;
mod run_dir;
mod trace_reader;
mod runner_caller;
mod queue;

// 拆分后的模块
mod types;
mod execute;
mod trace_watcher;
mod pty_executor;
pub use pty_executor::execute_with_pty;
mod output_parser;
pub use output_parser::StreamOutputParser;
mod legacy;

pub use registry::ExternalAgentRegistry;
pub use run_dir::RunDir;
pub use trace_reader::read_trace_result;
pub use runner_caller::build_runner_command;

// 从 types.rs 导出类型
pub use types::{
    OutputCallback, TraceEventCallback, RunnerResult, InputFiles, RunDirConfig,
};

// 从 execute.rs 导出五个公开函数
pub use execute::{
    execute_init, execute_send, execute_update_context, execute_takeover, execute_status,
};

// 从 legacy.rs 导出兼容旧 API
pub use legacy::external_agent_loop;

// 从 queue.rs 导出队列管理
pub use queue::{
    ExternalAgentQueue, RunningSession, QueuedRequest, QueuedRequestInfo,
    get_external_agent_queue,
    QueueNextCallback,
};