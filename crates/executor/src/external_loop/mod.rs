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
mod external_runner_driver;
mod queue;

pub use registry::ExternalAgentRegistry;
pub use run_dir::RunDir;
pub use trace_reader::read_trace_result;
pub use runner_caller::build_runner_command;
pub use external_runner_driver::{
    // 五个公开函数
    execute_init, execute_send, execute_update_context, execute_takeover, execute_status,
    // 兼容旧 API
    external_agent_loop,
    // 类型定义
    OutputCallback, TraceEventCallback, RunnerResult, InputFiles,
};
pub use queue::{
    // 队列管理
    ExternalAgentQueue, RunningSession, QueuedRequest, ExecuteResult, QueuedRequestInfo,
    get_external_agent_queue,
    QueueNextCallback,
};