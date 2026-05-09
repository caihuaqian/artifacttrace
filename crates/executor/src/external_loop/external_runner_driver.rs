//! External Runner Driver - 外部智能体执行驱动
//!
//! 驱动外部 agent 的执行：runner.sh 执行 → trace.jsonl 监控
//!
//! TraceEvent 边界：
//! - API handler 通过 registry.publish() 发送 run_started/run_completed（run 级别，WebSocket 推送）
//! - runner.sh 写入 model_call_started/model_call_completed（call 级别，持久化到 trace.jsonl）
//! - Trace Watcher 实时推送 model_call_* 事件到 WebSocket
//!
//! 公开函数：
//! - execute_init()        - 初始化 session
//! - execute_send()        - 发送消息执行任务
//! - execute_update_context() - 更新上下文
//! - execute_takeover()    - 用户接管
//! - execute_status()      - 查询状态

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Sender, Receiver, RecvTimeoutError};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::time::Duration;
use artifacttrace_core::{
    RunnerEnv, ExternalAgentType,
    SessionStatus, ExternalCallResult, SessionYaml,
    TraceEvent, TraceEventType,
};
use crate::external_loop::{
    ExternalAgentRegistry, RunDir, build_runner_command, read_trace_result,
};
use crate::error::ExecutorError;
use portable_pty::{PtySize, CommandBuilder, native_pty_system, ExitStatus, ChildKiller};

/// Output callback type for streaming external agent output
/// Called with (run_id, agent_id, task_id, call_id, content, content_type)
pub type OutputCallback = Arc<dyn Fn(&str, &str, &str, &str, &str, &str) + Send + Sync>;

/// Trace event callback type for pushing trace events to WebSocket
pub type TraceEventCallback = Arc<dyn Fn(&TraceEvent) + Send + Sync>;

/// Execute context - 统一的执行参数结构
///
/// 包含所有 execute_xxx 函数需要的参数
#[derive(Clone)]
pub struct ExecuteContext {
    /// Run ID
    pub run_id: String,
    /// Agent ID
    pub agent_id: String,
    /// Task ID
    pub task_id: String,
    /// Workspace root directory
    pub workspace_dir: PathBuf,
    /// Session config
    pub session: SessionYaml,
    /// Layer 2: History summary
    pub history_summary: Option<String>,
    /// Layer 3: Recent conversation
    pub recent_conversation: Option<String>,
    /// Layer 4: Task context (TASK.md + SKILLS.md)
    pub context_update: Option<String>,
    /// Layer 6/7: User message (for send)
    pub msg: Option<String>,
    /// Layer 6: Selected content
    pub selected_content: Option<String>,
    /// Output callback for streaming
    pub output_callback: Option<OutputCallback>,
    /// Event callback for trace events
    pub event_callback: Option<TraceEventCallback>,
    /// Cancel flag
    pub cancel_flag: Option<Arc<AtomicBool>>,
}

impl std::fmt::Debug for ExecuteContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ExecuteContext")
            .field("run_id", &self.run_id)
            .field("agent_id", &self.agent_id)
            .field("task_id", &self.task_id)
            .field("workspace_dir", &self.workspace_dir)
            .field("session", &self.session)
            .field("history_summary", &self.history_summary)
            .field("recent_conversation", &self.recent_conversation)
            .field("context_update", &self.context_update)
            .field("msg", &self.msg)
            .field("selected_content", &self.selected_content)
            .field("output_callback", &self.output_callback.as_ref().map(|_| "OutputCallback"))
            .field("event_callback", &self.event_callback.as_ref().map(|_| "TraceEventCallback"))
            .field("cancel_flag", &self.cancel_flag)
            .finish()
    }
}

impl Default for ExecuteContext {
    fn default() -> Self {
        Self {
            run_id: String::new(),
            agent_id: String::new(),
            task_id: String::new(),
            workspace_dir: PathBuf::new(),
            session: SessionYaml::default(),
            history_summary: None,
            recent_conversation: None,
            context_update: None,
            msg: None,
            selected_content: None,
            output_callback: None,
            event_callback: None,
            cancel_flag: None,
        }
    }
}

/// Runner return result from runner.sh output/return.json
#[derive(Debug, Clone)]
pub struct RunnerResult {
    pub run_id: String,
    pub session_id: Option<String>,
    pub status: String,
    pub message: String,
    pub duration_ms: u64,
    pub model_call_id: Option<String>,
    pub takeover_type: Option<String>,
    pub takeover_url: Option<String>,
    pub takeover_command: Option<String>,
    pub session_status: Option<String>,
    pub can_takeover: Option<bool>,
    pub error: Option<String>,
}

/// Input files for runner commands (written to $INPUT_DIR)
#[derive(Debug, Clone, Default)]
pub struct InputFiles {
    /// msg.md (init/send 需要)
    pub msg: Option<String>,
    /// context_update.md (update-context 需要) - 整体上下文更新内容
    pub context_update: Option<String>,
    /// history_summary.md (send 需要) - 历史摘要，框架从 trace.jsonl 生成
    pub history_summary: Option<String>,
    /// recent_conversation.md (send 需要) - 最近对话，框架从 trace.jsonl 生成
    pub recent_conversation: Option<String>,
    /// selected_content.md (send 可选) - 用户选中的代码/文本
    pub selected_content: Option<String>,
}

/// Run directory configuration for different commands
#[derive(Debug, Clone)]
pub enum RunDirConfig {
    /// Create new run directory (send/update-context)
    /// 这些命令需要记录执行过程，放到 .at/run/run_xxx/
    NewRun {
        runs_dir: PathBuf,
        run_id: String,
    },
    /// Use agent directory with init subdirectory (init)
    /// init 放到 .at/external_agents/{agent_id}/init_{时间戳}/
    AgentInitDir {
        agent_dir: PathBuf,
        init_id: String,
    },
    /// Use agent directory with status subdirectory (status)
    /// status 放到 .at/external_agents/{agent_id}/status_{时间戳}/
    AgentStatusDir {
        agent_dir: PathBuf,
        status_id: String,
    },
    /// Use agent directory with takeover subdirectory (takeover)
    /// takeover 放到 .at/external_agents/{agent_id}/takeover_{时间戳}/
    AgentTakeoverDir {
        agent_dir: PathBuf,
        takeover_id: String,
    },
}

// ============================================================================
// Public Functions (五个公开函数)
// ============================================================================

/// 执行 runner.sh init - 初始化 session
///
/// RUN_DIR: 放到 .at/run/run_xxx/ (和 send 一样的目录结构)
///
/// # ExecuteContext 字段使用说明
///
/// **必须提供（不可为 None）：**
/// - `run_id` - 执行标识
/// - `agent_id` - Agent ID
/// - `task_id` - Task ID
/// - `workspace_dir` - Workspace 根目录
/// - `session` - Session 配置
///
/// **可选（可以为 None）：**
/// - `context_update` - Layer 4: 任务上下文（TASK.md + SKILLS.md 概要）
/// - `history_summary` - Layer 2: 历史摘要
/// - `recent_conversation` - Layer 3: 最近对话
/// - `output_callback` - 输出流回调
/// - `event_callback` - Trace 事件回调
/// - `cancel_flag` - 取消标志
///
/// **不使用（传任何值都无效）：**
/// - `msg` - init 不需要用户消息
/// - `selected_content` - init 不需要选中内容
pub async fn execute_init(
    run_id: String,
    agent_id: String,
    task_id: String,
    workspace_dir: PathBuf,
    session: SessionYaml,
    context_update: Option<String>,
    history_summary: Option<String>,
    recent_conversation: Option<String>,
    output_callback: Option<OutputCallback>,
    event_callback: Option<TraceEventCallback>,
    cancel_flag: Option<Arc<AtomicBool>>,
) -> Result<RunnerResult, ExecutorError> {
    // init 现在也放到 .at/run/run_xxx/ 目录下（和 send 一样）
    let runs_dir = workspace_dir
        .join("tasks")
        .join(&task_id)
        .join(".at")
        .join("run");

    // 构造输入文件
    let input_files = InputFiles {
        msg: None,
        context_update,  // Layer 4
        history_summary,  // Layer 2
        recent_conversation,  // Layer 3
        selected_content: None,
    };

    execute(
        run_id.clone(), agent_id, task_id, workspace_dir, session,
        "init", Some(input_files),
        RunDirConfig::NewRun { runs_dir, run_id },
        output_callback, event_callback, cancel_flag,
    ).await
}

/// 执行 runner.sh send - 发送消息执行任务
///
/// RUN_DIR: 创建到 .at/run/run_xxx/ (需要记录执行过程)
///
/// # ExecuteContext 字段使用说明
///
/// **必须提供（不可为 None）：**
/// - `run_id` - 执行标识
/// - `agent_id` - Agent ID
/// - `task_id` - Task ID
/// - `workspace_dir` - Workspace 根目录
/// - `session` - Session 配置
/// - `msg` - Layer 7: 用户消息（必须有值）
///
/// **可选（可以为 None）：**
/// - `history_summary` - Layer 2: 历史摘要
/// - `recent_conversation` - Layer 3: 最近对话
/// - `selected_content` - Layer 6: 用户选中的代码/文本
/// - `output_callback` - 输出流回调
/// - `event_callback` - Trace 事件回调
/// - `cancel_flag` - 取消标志
///
/// **不使用（传任何值都无效）：**
/// - `context_update` - send 不需要整体上下文更新
pub async fn execute_send(
    run_id: String,
    agent_id: String,
    task_id: String,
    workspace_dir: PathBuf,
    session: SessionYaml,
    msg: String,
    history_summary: Option<String>,
    recent_conversation: Option<String>,
    selected_content: Option<String>,
    output_callback: Option<OutputCallback>,
    event_callback: Option<TraceEventCallback>,
    cancel_flag: Option<Arc<AtomicBool>>,
) -> Result<RunnerResult, ExecutorError> {
    // send 需要创建新 run 目录
    let runs_dir = workspace_dir
        .join("tasks")
        .join(&task_id)
        .join(".at")
        .join("run");

    let run_id_for_config = run_id.clone();
    let input_files = InputFiles {
        msg: Some(msg),
        context_update: None,
        history_summary,  // 由调用方提供
        recent_conversation,  // 由调用方提供
        selected_content,  // 由调用方提供
    };
    execute(
        run_id, agent_id, task_id, workspace_dir, session,
        "send", Some(input_files),
        RunDirConfig::NewRun { runs_dir, run_id: run_id_for_config },
        output_callback, event_callback, cancel_flag,
    ).await
}

/// 执行 runner.sh update-context - 更新上下文
///
/// RUN_DIR: 创建到 .at/run/run_xxx/ (需要记录更新过程)
///
/// 输入文件：
/// - context_update.md: 整体上下文更新内容（框架拼接 history/recent/task 后传入）
///
/// # ExecuteContext 字段使用说明
///
/// **必须提供（不可为 None）：**
/// - `run_id` - 执行标识
/// - `agent_id` - Agent ID
/// - `task_id` - Task ID
/// - `workspace_dir` - Workspace 根目录
/// - `session` - Session 配置
/// - `context_update` - 整体上下文更新内容（拼接好的完整内容）
///
/// **可选（可以为 None）：**
/// - `output_callback` - 输出流回调
/// - `event_callback` - Trace 事件回调
/// - `cancel_flag` - 取消标志
///
/// **不使用（传任何值都无效）：**
/// - `msg` - update-context 不需要用户消息
/// - `history_summary` - 由调用方在 context_update 中拼接
/// - `recent_conversation` - 由调用方在 context_update 中拼接
/// - `selected_content` - update-context 不需要选中内容
pub async fn execute_update_context(
    run_id: String,
    agent_id: String,
    task_id: String,
    workspace_dir: PathBuf,
    session: SessionYaml,
    context_update: String,  // 拼接好的整体内容
    output_callback: Option<OutputCallback>,
    event_callback: Option<TraceEventCallback>,
    cancel_flag: Option<Arc<AtomicBool>>,
) -> Result<RunnerResult, ExecutorError> {
    // update-context 需要创建新 run 目录
    let runs_dir = workspace_dir
        .join("tasks")
        .join(&task_id)
        .join(".at")
        .join("run");

    let run_id_for_config = run_id.clone();
    let input_files = InputFiles {
        msg: None,
        context_update: Some(context_update),
        history_summary: None,
        recent_conversation: None,
        selected_content: None,
    };
    execute(
        run_id, agent_id, task_id, workspace_dir, session,
        "update-context", Some(input_files),
        RunDirConfig::NewRun { runs_dir, run_id: run_id_for_config },
        output_callback, event_callback, cancel_flag,
    ).await
}

/// 执行 runner.sh takeover - 用户接管
///
/// RUN_DIR: 放到 .at/external_agents/{agent_id}/takeover_{时间戳}/
///
/// # ExecuteContext 字段使用说明
///
/// **必须提供（不可为 None）：**
/// - `run_id` - 执行标识（用作 takeover_id）
/// - `agent_id` - Agent ID
/// - `task_id` - Task ID
/// - `workspace_dir` - Workspace 根目录
/// - `session` - Session 配置
///
/// **可选（可以为 None）：**
/// - `output_callback` - 输出流回调
/// - `event_callback` - Trace 事件回调
/// - `cancel_flag` - 取消标志
///
/// **不使用（传任何值都无效）：**
/// - `msg` - takeover 不需要用户消息
/// - `history_summary` - takeover 不需要历史摘要
/// - `recent_conversation` - takeover 不需要最近对话
/// - `selected_content` - takeover 不需要选中内容
/// - `context_update` - takeover 不需要上下文更新
pub async fn execute_takeover(
    run_id: String,
    agent_id: String,
    task_id: String,
    workspace_dir: PathBuf,
    session: SessionYaml,
    output_callback: Option<OutputCallback>,
    event_callback: Option<TraceEventCallback>,
    cancel_flag: Option<Arc<AtomicBool>>,
) -> Result<RunnerResult, ExecutorError> {
    // takeover 使用 agent 目录下的 takeover_{时间戳} 子目录
    let agent_dir = workspace_dir
        .join("tasks")
        .join(&task_id)
        .join(".at")
        .join("external_agents")
        .join(&agent_id);

    let takeover_id = run_id.clone();
    execute(
        run_id, agent_id, task_id, workspace_dir, session,
        "takeover", None,
        RunDirConfig::AgentTakeoverDir { agent_dir, takeover_id },
        output_callback, event_callback, cancel_flag,
    ).await
}

/// 执行 runner.sh status - 查询状态
///
/// RUN_DIR: 放到 .at/external_agents/{agent_id}/status_{时间戳}/
///
/// # ExecuteContext 字段使用说明
///
/// **必须提供（不可为 None）：**
/// - `run_id` - 执行标识（用作 status_id）
/// - `agent_id` - Agent ID
/// - `task_id` - Task ID
/// - `workspace_dir` - Workspace 根目录
/// - `session` - Session 配置
///
/// **可选（可以为 None）：**
/// - `output_callback` - 输出流回调
/// - `event_callback` - Trace 事件回调
/// - `cancel_flag` - 取消标志
///
/// **不使用（传任何值都无效）：**
/// - `msg` - status 不需要用户消息
/// - `history_summary` - status 不需要历史摘要
/// - `recent_conversation` - status 不需要最近对话
/// - `selected_content` - status 不需要选中内容
/// - `context_update` - status 不需要上下文更新
pub async fn execute_status(
    run_id: String,
    agent_id: String,
    task_id: String,
    workspace_dir: PathBuf,
    session: SessionYaml,
    output_callback: Option<OutputCallback>,
    event_callback: Option<TraceEventCallback>,
    cancel_flag: Option<Arc<AtomicBool>>,
) -> Result<RunnerResult, ExecutorError> {
    // status 使用 agent 目录下的 status_{时间戳} 子目录
    let agent_dir = workspace_dir
        .join("tasks")
        .join(&task_id)
        .join(".at")
        .join("external_agents")
        .join(&agent_id);

    let status_id = run_id.clone();
    execute(
        run_id, agent_id, task_id, workspace_dir, session,
        "status", None,
        RunDirConfig::AgentStatusDir { agent_dir, status_id },
        output_callback, event_callback, cancel_flag,
    ).await
}

// ============================================================================
// Internal Common execute() Function
// ============================================================================

/// 内部共性执行函数
///
/// 五个公开函数都调用此函数，只是参数不同
async fn execute(
    run_id: String,
    agent_id: String,
    task_id: String,
    workspace_dir: PathBuf,
    session: SessionYaml,
    command: &str,
    input_files: Option<InputFiles>,
    run_dir_config: RunDirConfig,
    output_callback: Option<OutputCallback>,
    event_callback: Option<TraceEventCallback>,
    cancel_flag: Option<Arc<AtomicBool>>,
) -> Result<RunnerResult, ExecutorError> {
    tracing::info!("execute: starting for run_id={}, task_id={}, agent_id={}, command={}",
        run_id, task_id, agent_id, command);

    // 1. 根据 RunDirConfig 创建或使用目录
    let run_dir = match run_dir_config {
        RunDirConfig::NewRun { runs_dir, run_id: rid } => {
            // 创建新 run 目录
            tracing::info!("execute: creating new run_dir under {}", runs_dir.display());
            RunDir::create(&runs_dir, &rid)?
        }
        RunDirConfig::AgentInitDir { agent_dir, init_id } => {
            // init 使用 agent 目录下的 init_{id} 子目录
            tracing::info!("execute: using agent_dir {} with init_id {}", agent_dir.display(), init_id);
            std::fs::create_dir_all(&agent_dir)
                .map_err(|e| ExecutorError::IoError(format!("创建 agent 目录失败: {}", e)))?;

            let init_dir = agent_dir.join(&init_id);
            std::fs::create_dir_all(&init_dir)
                .map_err(|e| ExecutorError::IoError(format!("创建 init 目录失败: {}", e)))?;

            RunDir { path: init_dir }
        }
        RunDirConfig::AgentStatusDir { agent_dir, status_id } => {
            // status 使用 agent 目录下的 status_{id} 子目录
            tracing::info!("execute: using agent_dir {} with status_id {}", agent_dir.display(), status_id);
            std::fs::create_dir_all(&agent_dir)
                .map_err(|e| ExecutorError::IoError(format!("创建 agent 目录失败: {}", e)))?;

            let status_dir = agent_dir.join(&status_id);
            std::fs::create_dir_all(&status_dir)
                .map_err(|e| ExecutorError::IoError(format!("创建 status 目录失败: {}", e)))?;

            RunDir { path: status_dir }
        }
        RunDirConfig::AgentTakeoverDir { agent_dir, takeover_id } => {
            // takeover 使用 agent 目录下的 takeover_{id} 子目录
            tracing::info!("execute: using agent_dir {} with takeover_id {}", agent_dir.display(), takeover_id);
            std::fs::create_dir_all(&agent_dir)
                .map_err(|e| ExecutorError::IoError(format!("创建 agent 目录失败: {}", e)))?;

            let takeover_dir = agent_dir.join(&takeover_id);
            std::fs::create_dir_all(&takeover_dir)
                .map_err(|e| ExecutorError::IoError(format!("创建 takeover 目录失败: {}", e)))?;

            RunDir { path: takeover_dir }
        }
    };
    tracing::info!("execute: run_dir={}", run_dir.path.display());

    // 2. 创建标准目录结构
    let input_dir = run_dir.path.join("input");
    let output_dir = run_dir.path.join("output");
    let log_dir = run_dir.path.join("log");
    let state_dir = run_dir.path.join("state");

    std::fs::create_dir_all(&input_dir)
        .map_err(|e| ExecutorError::IoError(format!("创建 input 目录失败: {}", e)))?;
    std::fs::create_dir_all(&output_dir)
        .map_err(|e| ExecutorError::IoError(format!("创建 output 目录失败: {}", e)))?;
    std::fs::create_dir_all(&log_dir)
        .map_err(|e| ExecutorError::IoError(format!("创建 log 目录失败: {}", e)))?;
    std::fs::create_dir_all(&state_dir)
        .map_err(|e| ExecutorError::IoError(format!("创建 state 目录失败: {}", e)))?;

    // 3. 写入输入文件
    if let Some(files) = input_files {
        // msg.md (init/send)
        if let Some(msg) = files.msg {
            let msg_file = input_dir.join("msg.md");
            std::fs::write(&msg_file, msg)
                .map_err(|e| ExecutorError::IoError(format!("写入 msg.md 失败: {}", e)))?;
            tracing::info!("execute: wrote msg.md");
        }

        // context_update.md (update-context)
        if let Some(context) = files.context_update {
            let context_file = input_dir.join("context_update.md");
            std::fs::write(&context_file, context)
                .map_err(|e| ExecutorError::IoError(format!("写入 context_update.md 失败: {}", e)))?;
            tracing::info!("execute: wrote context_update.md");
        }

        // history_summary.md (send - 框架从 trace.jsonl 生成)
        if let Some(history) = files.history_summary {
            let history_file = input_dir.join("history_summary.md");
            std::fs::write(&history_file, history)
                .map_err(|e| ExecutorError::IoError(format!("写入 history_summary.md 失败: {}", e)))?;
        } else {
            // send 命令需要此文件，即使为空
            let history_file = input_dir.join("history_summary.md");
            std::fs::write(&history_file, "")
                .map_err(|e| ExecutorError::IoError(format!("写入 history_summary.md 失败: {}", e)))?;
        }

        // recent_conversation.md (send - 框架从 trace.jsonl 生成)
        if let Some(recent) = files.recent_conversation {
            let recent_file = input_dir.join("recent_conversation.md");
            std::fs::write(&recent_file, recent)
                .map_err(|e| ExecutorError::IoError(format!("写入 recent_conversation.md 失败: {}", e)))?;
        } else {
            let recent_file = input_dir.join("recent_conversation.md");
            std::fs::write(&recent_file, "")
                .map_err(|e| ExecutorError::IoError(format!("写入 recent_conversation.md 失败: {}", e)))?;
        }

        // selected_content.md (send 可选)
        if let Some(selected) = files.selected_content {
            let selected_file = input_dir.join("selected_content.md");
            std::fs::write(&selected_file, selected)
                .map_err(|e| ExecutorError::IoError(format!("写入 selected_content.md 失败: {}", e)))?;
        } else {
            let selected_file = input_dir.join("selected_content.md");
            std::fs::write(&selected_file, "")
                .map_err(|e| ExecutorError::IoError(format!("写入 selected_content.md 失败: {}", e)))?;
        }
    } else {
        // 无输入文件时创建空占位文件（部分命令需要）
        let msg_file = input_dir.join("msg.md");
        let context_file = input_dir.join("context_update.md");
        let history_file = input_dir.join("history_summary.md");
        let recent_file = input_dir.join("recent_conversation.md");
        let selected_file = input_dir.join("selected_content.md");

        std::fs::write(&msg_file, "").ok();
        std::fs::write(&context_file, "").ok();
        std::fs::write(&history_file, "").ok();
        std::fs::write(&recent_file, "").ok();
        std::fs::write(&selected_file, "").ok();
    }

    // 4. 构造 env（根据 command 和 session）
    // 从 session 的 custom_env_vars 获取 SESSION_ID
    let session_id_from_env = session.custom_env_vars.as_ref()
        .and_then(|v| v.get("SESSION_ID").cloned());

    // Task 目录和文件
    let task_dir = workspace_dir.join("tasks").join(&task_id);
    let task_md_file = task_dir.join("TASK.md");
    let skills_file = task_dir.join("SKILLS.md");

    // msg_file 和 selected_content_file 的绝对路径
    let msg_file_path = input_dir.join("msg.md");
    let selected_content_file_path = input_dir.join("selected_content.md");
    let history_summary_file_path = input_dir.join("history_summary.md");
    let recent_conversation_file_path = input_dir.join("recent_conversation.md");
    let context_update_file_path = input_dir.join("context_update.md");
    let injection_plan_file_path = input_dir.join("injection_plan.json");

    // Session yaml 文件路径（runner.sh 可直接更新状态）
    let session_yaml_file = workspace_dir
        .join("tasks")
        .join(&task_id)
        .join(".at")
        .join("external_agents")
        .join(format!("{}.yaml", agent_id));

    let env = RunnerEnv {
        // Layer 1: Identity
        run_id: run_id.clone(),
        agent_id: agent_id.clone(),
        agent_type: session.agent_type.clone(),
        agent_template_id: session.template_id.clone(),

        // Layer 2/3: History
        history_summary_file: history_summary_file_path.clone(),
        recent_conversation_file: recent_conversation_file_path.clone(),

        // Layer 4: Task Context
        task_id: task_id.clone(),
        task_dir: task_dir.clone(),
        task_file: task_md_file.clone(),
        skills_file: skills_file.clone(),

        // Injection Plan
        injection_plan_file: injection_plan_file_path.clone(),

        // Layer 5: Environment
        workspace_dir: session.workspace_dir.clone().unwrap_or(workspace_dir.clone()),
        cwd: task_dir.clone(),

        // Layer 7: User Request
        msg_file: msg_file_path.clone(),
        selected_content_file: selected_content_file_path.clone(),

        // Session & Run
        session_id: session_id_from_env,
        run_dir: run_dir.path.clone(),
        timeout_secs: session.default_timeout_secs,
        session_yaml_file,
        custom_env_vars: session.custom_env_vars.clone(),
    };

    tracing::info!("execute: env custom_env_vars = {:?}", env.custom_env_vars);
    tracing::info!("execute: env run_dir = {}", env.run_dir.display());
    tracing::info!("execute: env session_id = {:?}", env.session_id);

    // 5. 写入 env.sh
    run_dir.write_env(&env)?;
    tracing::info!("execute: wrote env.sh");

    // 6. 构造 shell 命令
    let runner_path = &session.runner_path;
    let shell_cmd = build_runner_command(&task_dir, &workspace_dir, &run_dir.path, runner_path, command, env.session_id.as_deref());

    tracing::info!("execute: executing runner.sh with PTY...");
    tracing::info!("execute: shell_cmd:\n{}", shell_cmd);

    // Generate call_id for external_call_output_chunk events
    let call_id = format!("ext_{}", chrono::Utc::now().timestamp() % 100000);

    // Create cancel flag if not provided
    let cancel_flag = cancel_flag.unwrap_or_else(|| Arc::new(AtomicBool::new(false)));

    // 7. 启动 Trace Watcher（仅 send 需要）
    // init/update-context/takeover/status 不需要实时推送 model_call 事件
    let need_trace_watcher = command == "send";

    // 使用 channel 进行双向同步
    // - done_tx: execute 发送通知告诉 TraceWatcher 可以退出
    // - done_rx: TraceWatcher 接收通知
    // - complete_tx: TraceWatcher 发送确认告诉 execute 已完成
    // - complete_rx: execute 等待 TraceWatcher 完成
    let (done_tx, done_rx) = channel::<bool>();
    let (complete_tx, complete_rx) = channel::<bool>();

    if need_trace_watcher && event_callback.is_some() {
        tracing::info!("execute: Starting TraceWatcher for trace_path={}", run_dir.trace_path().display());
        let cb = event_callback.clone().unwrap();
        spawn_trace_watcher(
            run_dir.trace_path(),
            run_id.clone(),
            task_id.clone(),
            agent_id.clone(),
            cb,
            cancel_flag.clone(),
            done_rx,
            complete_tx,
        );
    } else {
        tracing::info!("execute: TraceWatcher not needed for command={}", command);
    }

    // 8. 执行 PTY
    let exit_status = execute_with_pty(
        &shell_cmd,
        &task_dir,
        session.default_timeout_secs as u64,
        &run_id,
        &agent_id,
        &task_id,
        &call_id,
        output_callback.as_ref(),
        cancel_flag.clone(),
    ).await?;

    tracing::info!("execute: runner.sh exit status={:?}", exit_status);

    // 9. 通知 TraceWatcher 退出并等待完成
    if need_trace_watcher && event_callback.is_some() {
        tracing::info!("execute: notifying TraceWatcher to exit");
        done_tx.send(true).ok();  // 发送退出通知
        tracing::info!("execute: waiting for TraceWatcher to complete");
        complete_rx.recv().ok();  // 等待 TraceWatcher 完成
        tracing::info!("execute: TraceWatcher completed");
    }

    // 10. 读取 return.json
    let return_json_path = output_dir.join("return.json");
    let result = parse_return_json(&return_json_path)?;

    tracing::info!("execute: completed successfully, status={}", result.status);
    Ok(result)
}

/// 解析 return.json
fn parse_return_json(path: &PathBuf) -> Result<RunnerResult, ExecutorError> {
    if !path.exists() {
        tracing::warn!("parse_return_json: file not found: {}", path.display());
        return Ok(RunnerResult {
            run_id: "".to_string(),
            session_id: None,
            status: "failed".to_string(),
            message: "return.json not found".to_string(),
            duration_ms: 0,
            model_call_id: None,
            takeover_type: None,
            takeover_url: None,
            takeover_command: None,
            session_status: None,
            can_takeover: None,
            error: Some("return.json_not_found".to_string()),
        });
    }

    let content = std::fs::read_to_string(path)
        .map_err(|e| ExecutorError::IoError(format!("读取 return.json 失败: {}", e)))?;

    let json: serde_json::Value = serde_json::from_str(&content)
        .map_err(|e| ExecutorError::ParseError(format!("解析 return.json 失败: {}", e)))?;

    Ok(RunnerResult {
        run_id: json["runId"].as_str().unwrap_or("").to_string(),
        session_id: json["sessionId"].as_str().map(|s| s.to_string()),
        status: json["status"].as_str().unwrap_or("unknown").to_string(),
        message: json["message"].as_str().unwrap_or("").to_string(),
        duration_ms: json["duration_ms"].as_u64().unwrap_or(0),
        model_call_id: json["modelCallId"].as_str().map(|s| s.to_string()),
        takeover_type: json["takeoverType"].as_str().map(|s| s.to_string()),
        takeover_url: json["takeoverUrl"].as_str().map(|s| s.to_string()),
        takeover_command: json["takeoverCommand"].as_str().map(|s| s.to_string()),
        session_status: json["sessionStatus"].as_str().map(|s| s.to_string()),
        can_takeover: json["canTakeover"].as_bool(),
        error: json["error"].as_str().map(|s| s.to_string()),
    })
}

// ============================================================================
// Legacy Compatibility: external_agent_loop
// ============================================================================

/// 外部智能体执行循环（兼容旧 API）
///
/// 此函数保留以兼容现有调用方，内部根据 session.status 决定 init 或 send
/// 新代码应使用 execute_init / execute_send 等函数
///
/// 参数说明：
/// - history_summary: 历史摘要内容（Layer 2），由调用方从 HistoryManager 获取
/// - recent_conversation: 最近对话内容（Layer 3），由调用方从 HistoryManager 获取
/// - selected_content: 用户选中的代码/文本
pub async fn external_agent_loop(
    run_id: String,
    task_id: String,
    agent_id: String,
    workspace_dir: PathBuf,
    msg: Option<String>,
    history_summary: Option<String>,
    recent_conversation: Option<String>,
    selected_content: Option<String>,
    output_callback: Option<OutputCallback>,
    event_callback: Option<TraceEventCallback>,
    cancel_flag: Option<Arc<AtomicBool>>,
) -> Result<ExternalCallResult, ExecutorError> {
    tracing::info!("external_agent_loop: starting for run_id={}, task_id={}, agent_id={}", run_id, task_id, agent_id);

    // 加载 Registry
    let registry = ExternalAgentRegistry::load(&task_id, &workspace_dir)?;

    // 获取 session
    let session = registry.get(&agent_id)?
        .ok_or_else(|| ExecutorError::ConfigError(format!("Agent not found: {}", agent_id)))?;

    tracing::info!("external_agent_loop: session status={}, runner_path={}",
        session.status, session.runner_path);

    // 根据 session 状态决定 command
    let (result, command) = match session.status {
        SessionStatus::Uninitialized => {
            tracing::info!("external_agent_loop: session uninitialized, executing init");
            let r = execute_init(
                run_id.clone(),
                agent_id.clone(),
                task_id.clone(),
                workspace_dir.clone(),
                session.clone(),
                None,  // context_update
                history_summary.clone(),
                recent_conversation.clone(),
                output_callback,
                event_callback,
                cancel_flag,
            ).await?;
            (r, "init")
        },
        _ => {
            tracing::info!("external_agent_loop: session ready, executing send");
            let msg_text = msg.unwrap_or_default();
            let r = execute_send(
                run_id.clone(),
                agent_id.clone(),
                task_id.clone(),
                workspace_dir.clone(),
                session.clone(),
                msg_text,
                history_summary,  // 传入历史摘要
                recent_conversation,  // 传入最近对话
                selected_content,  // 传入选中内容
                output_callback,
                event_callback,
                cancel_flag,
            ).await?;
            (r, "send")
        }
    };

    // 更新 registry（仅 init 需要）
    if command == "init" && result.session_id.is_some() {
        // 读取 custom_env_vars.sh
        let runs_dir = workspace_dir
            .join("tasks")
            .join(&task_id)
            .join(".at")
            .join("run");
        let run_dir_path = runs_dir.join(&run_id);
        let custom_env_vars_file = run_dir_path.join("output/custom_env_vars.sh");

        if custom_env_vars_file.exists() {
            let vars_content = std::fs::read_to_string(&custom_env_vars_file)
                .map_err(|e| ExecutorError::IoError(format!("读取 custom_env_vars.sh 失败: {}", e)))?;

            let mut new_vars = std::collections::HashMap::new();
            for line in vars_content.lines() {
                if line.starts_with("export ") {
                    let line = line.trim_start_matches("export ");
                    if let Some((key, value)) = line.split_once("=") {
                        let value = value.trim_matches('"');
                        new_vars.insert(key.to_string(), value.to_string());
                    }
                }
            }

            registry.update_session_with_custom_env_vars(&agent_id, &run_id, new_vars)?;
        }
    } else if command == "send" && result.session_id.is_some() {
        registry.update_session(&agent_id, result.session_id.as_ref().unwrap(), &run_id)?;
    }

    // 转换为 ExternalCallResult
    Ok(ExternalCallResult {
        status: if result.status == "completed" || result.status == "success" { "success" } else { "failed" }.to_string(),
        session_id: result.session_id,
        summary: result.message,
        duration_ms: result.duration_ms,
    })
}

// ============================================================================
// Internal: Trace Watcher
// ============================================================================

/// Spawn a trace watcher that monitors trace.jsonl increments and pushes events
///
/// 使用 channel 进行双向同步：
/// - done_rx: 接收 execute 发来的退出通知（使用 recv_timeout，可立即响应）
/// - complete_tx: 发送完成确认给 execute
fn spawn_trace_watcher(
    trace_path: PathBuf,
    run_id: String,
    _task_id: String,
    _agent_id: String,
    event_callback: TraceEventCallback,
    cancel_flag: Arc<AtomicBool>,
    done_rx: Receiver<bool>,
    complete_tx: Sender<bool>,
) {
    std::thread::spawn(move || {
        tracing::info!("[TraceWatcher] ====== STARTED for run_id={}, trace_path={} ======", run_id, trace_path.display());
        let mut last_read_pos: u64 = 0;
        let mut buffer: Vec<u8> = Vec::new();
        let check_interval = Duration::from_millis(100);
        let mut loop_count = 0;

        loop {
            loop_count += 1;

            // Check cancel flag
            if cancel_flag.load(Ordering::SeqCst) {
                tracing::info!("[TraceWatcher] loop#{} Cancel flag detected, writing failed events", loop_count);
                write_cancelled_events(&trace_path, &run_id, &_agent_id, &event_callback);
                break;
            }

            // Use recv_timeout instead of sleep - can immediately respond to done notification
            match done_rx.recv_timeout(check_interval) {
                Ok(_) => {
                    // Received done notification - do final check and exit
                    tracing::info!("[TraceWatcher] loop#{} Received done notification, doing final check", loop_count);

                    // Final read - ensure all events are captured
                    if trace_path.exists() {
                        if let Ok(file) = std::fs::File::open(&trace_path) {
                            let final_size = file.metadata().map(|m| m.len()).unwrap_or(0);
                            if final_size > last_read_pos {
                                if let Ok(mut file) = std::fs::File::open(&trace_path) {
                                    if file.seek(SeekFrom::Start(last_read_pos)).is_ok() {
                                        let bytes_to_read = (final_size - last_read_pos) as usize;
                                        let mut read_buf = vec![0u8; bytes_to_read];
                                        if let Ok(n) = file.read(&mut read_buf) {
                                            buffer.extend_from_slice(&read_buf[..n]);
                                        }
                                    }
                                }
                            }
                        }
                    }

                    // Process all remaining lines in buffer
                    while let Some(newline_pos) = buffer.iter().position(|&b| b == b'\n') {
                        let line_bytes: Vec<u8> = buffer.drain(..newline_pos + 1).collect();
                        let line = String::from_utf8_lossy(&line_bytes[..newline_pos]);
                        if !line.trim().is_empty() {
                            if let Ok(event) = serde_json::from_str::<TraceEvent>(&line) {
                                match event.event_type {
                                    TraceEventType::ModelCallStarted
                                    | TraceEventType::ModelCallCompleted
                                    | TraceEventType::ModelCallFailed
                                    | TraceEventType::ToolCallStarted
                                    | TraceEventType::ToolCallCompleted
                                    | TraceEventType::ToolCallFailed => {
                                        tracing::info!("[TraceWatcher] Final: Pushing event {:?}", event.event_type);
                                        event_callback(&event);
                                    }
                                    _ => {}
                                }
                            }
                        }
                    }

                    // Send completion confirmation to execute
                    complete_tx.send(true).ok();
                    tracing::info!("[TraceWatcher] ====== EXITED for run_id={} ======", run_id);
                    break;
                }
                Err(RecvTimeoutError::Timeout) => {
                    // Timeout - continue to check file
                }
                Err(RecvTimeoutError::Disconnected) => {
                    // Channel disconnected - exit immediately
                    tracing::info!("[TraceWatcher] loop#{} Channel disconnected, exiting", loop_count);
                    break;
                }
            }

            // Check file exists
            if !trace_path.exists() {
                if loop_count % 10 == 0 {
                    tracing::debug!("[TraceWatcher] loop#{} File does not exist yet: {}", loop_count, trace_path.display());
                }
                continue;
            }

            // Check file size and read new content
            if let Ok(file) = std::fs::File::open(&trace_path) {
                let current_size = file.metadata().map(|m| m.len()).unwrap_or(0);

                if current_size > last_read_pos {
                    tracing::info!("[TraceWatcher] loop#{} File grew from {} to {} bytes", loop_count, last_read_pos, current_size);

                    if let Ok(mut file) = std::fs::File::open(&trace_path) {
                        if file.seek(SeekFrom::Start(last_read_pos)).is_ok() {
                            let bytes_to_read = (current_size - last_read_pos) as usize;
                            let mut read_buf = vec![0u8; bytes_to_read];
                            if let Ok(n) = file.read(&mut read_buf) {
                                tracing::info!("[TraceWatcher] loop#{} Read {} new bytes into buffer", loop_count, n);
                                buffer.extend_from_slice(&read_buf[..n]);
                                last_read_pos += n as u64;
                            }
                        }
                    }

                    // Process complete lines from buffer
                    while let Some(newline_pos) = buffer.iter().position(|&b| b == b'\n') {
                        let line_bytes: Vec<u8> = buffer.drain(..newline_pos + 1).collect();
                        let line = String::from_utf8_lossy(&line_bytes[..newline_pos]);

                        tracing::info!("[TraceWatcher] loop#{} Found complete line ({} bytes): {}",
                            loop_count, line.len(), if line.len() > 100 { &line[..100] } else { &line });

                        if line.trim().is_empty() {
                            continue;
                        }

                        if let Ok(event) = serde_json::from_str::<TraceEvent>(&line) {
                            tracing::info!("[TraceWatcher] loop#{} Parsed event type: {:?}", loop_count, event.event_type);
                            match event.event_type {
                                TraceEventType::ModelCallStarted
                                | TraceEventType::ModelCallCompleted
                                | TraceEventType::ModelCallFailed
                                | TraceEventType::ToolCallStarted
                                | TraceEventType::ToolCallCompleted
                                | TraceEventType::ToolCallFailed => {
                                    tracing::info!("[TraceWatcher] loop#{} >>> CALLING event_callback for {:?}", loop_count, event.event_type);
                                    event_callback(&event);
                                }
                                _ => {}
                            }
                        } else {
                            tracing::warn!("[TraceWatcher] loop#{} Failed to parse line as TraceEvent: {}", loop_count, &line);
                        }
                    }
                }
            }
        }
    });
}

/// Write failed events for incomplete model_call/tool_call when cancelled
fn write_cancelled_events(
    trace_path: &PathBuf,
    run_id: &str,
    agent_id: &str,
    event_callback: &TraceEventCallback,
) {
    use std::collections::HashSet;

    let content = std::fs::read_to_string(trace_path).unwrap_or_default();
    let events: Vec<serde_json::Value> = content.lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .collect();

    let mut incomplete_model_calls: HashSet<String> = HashSet::new();
    let mut incomplete_tool_calls: HashSet<String> = HashSet::new();

    for event in &events {
        let event_type = event["event_type"].as_str().unwrap_or("");
        match event_type {
            "model_call_started" => {
                let id = event["model_call_id"].as_str().unwrap_or("");
                incomplete_model_calls.insert(id.to_string());
            }
            "model_call_completed" | "model_call_failed" => {
                let id = event["model_call_id"].as_str().unwrap_or("");
                incomplete_model_calls.remove(id);
            }
            "tool_call_started" => {
                let id = event["tool_call_id"].as_str().unwrap_or("");
                incomplete_tool_calls.insert(id.to_string());
            }
            "tool_call_completed" | "tool_call_failed" => {
                let id = event["tool_call_id"].as_str().unwrap_or("");
                incomplete_tool_calls.remove(id);
            }
            _ => {}
        }
    }

    let timestamp = chrono::Utc::now().timestamp_millis() as u64;

    for model_call_id in incomplete_model_calls {
        let failed_event = TraceEvent::new(TraceEventType::ModelCallFailed, run_id, agent_id)
            .with_model_call_id(&model_call_id)
            .with_head(artifacttrace_core::DpmlHead::failed("用户取消".to_string()));

        if let Err(e) = append_to_trace(trace_path, &failed_event) {
            tracing::warn!("[TraceWatcher] Failed to write model_call_failed: {:?}", e);
        }
        event_callback(&failed_event);
    }

    for tool_call_id in incomplete_tool_calls {
        let failed_event = TraceEvent::new(TraceEventType::ToolCallFailed, run_id, agent_id)
            .with_tool_call_id(&tool_call_id)
            .with_head(artifacttrace_core::DpmlHead::failed("用户取消".to_string()));

        if let Err(e) = append_to_trace(trace_path, &failed_event) {
            tracing::warn!("[TraceWatcher] Failed to write tool_call_failed: {:?}", e);
        }
        event_callback(&failed_event);
    }
}

/// Append a single event to trace.jsonl
fn append_to_trace(trace_path: &PathBuf, event: &TraceEvent) -> Result<(), std::io::Error> {
    use std::fs::OpenOptions;
    use std::io::Write;

    let line = serde_json::to_string(event).unwrap_or_default();
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(trace_path)?;
    writeln!(file, "{}", line)?;
    file.flush()?;
    Ok(())
}

// ============================================================================
// Internal: PTY Execution
// ============================================================================

/// Execute shell command with PTY for real-time output streaming
async fn execute_with_pty(
    shell_cmd: &str,
    working_dir: &PathBuf,
    timeout_secs: u64,
    run_id: &str,
    agent_id: &str,
    task_id: &str,
    call_id: &str,
    output_callback: Option<&OutputCallback>,
    cancel_flag: Arc<AtomicBool>,
) -> Result<Option<ExitStatus>, ExecutorError> {
    let pty_system = native_pty_system();

    let pair = match pty_system.openpty(PtySize {
        rows: 24,
        cols: 80,
        pixel_width: 0,
        pixel_height: 0,
    }) {
        Ok(p) => p,
        Err(e) => {
            tracing::error!("execute_with_pty: failed to openpty: {}", e);
            return Err(ExecutorError::IoError(format!("Failed to create PTY: {}", e)));
        }
    };

    tracing::info!("execute_with_pty: PTY created");

    #[cfg(unix)]
    let mut cmd = CommandBuilder::new("sh");
    #[cfg(unix)]
    {
        cmd.arg("-c");
        cmd.arg(shell_cmd);
        cmd.cwd(working_dir);
    }

    #[cfg(windows)]
    let mut cmd = CommandBuilder::new("cmd");
    #[cfg(windows)]
    {
        cmd.args(["/C", shell_cmd]);
        cmd.cwd(working_dir);
    }

    let mut child = match pair.slave.spawn_command(cmd) {
        Ok(c) => c,
        Err(e) => {
            tracing::error!("execute_with_pty: failed to spawn command: {}", e);
            return Err(ExecutorError::IoError(format!("Failed to spawn command: {}", e)));
        }
    };

    tracing::info!("execute_with_pty: child spawned with pid={:?}", child.process_id());

    let mut reader = match pair.master.try_clone_reader() {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("execute_with_pty: failed to clone reader: {}", e);
            return Err(ExecutorError::IoError(format!("Failed to clone PTY reader: {}", e)));
        }
    };

    let (completion_tx, mut completion_rx) = tokio::sync::oneshot::channel::<Option<ExitStatus>>();

    let child_mutex = Arc::new(std::sync::Mutex::new(child));
    let child_mutex_for_blocking = Arc::clone(&child_mutex);

    let run_id_clone = run_id.to_string();
    let agent_id_clone = agent_id.to_string();
    let task_id_clone = task_id.to_string();
    let call_id_clone = call_id.to_string();
    let callback_clone = output_callback.map(|cb| Arc::clone(cb));

    tokio::spawn(async move {
        tokio::task::spawn_blocking(move || {
            let mut buf = [0u8; 4096];
            let mut last_read_time = std::time::Instant::now();
            const NO_OUTPUT_TIMEOUT_MS: u64 = 100;

            loop {
                match reader.read(&mut buf) {
                    Ok(0) => {
                        tracing::info!("execute_with_pty: PTY EOF");
                        let status = if let Ok(mut c) = child_mutex_for_blocking.lock() {
                            c.try_wait().ok().flatten()
                        } else {
                            None
                        };
                        completion_tx.send(status).ok();
                        return;
                    }
                    Ok(n) => {
                        last_read_time = std::time::Instant::now();
                        let data = &buf[..n];

                        if let Ok(s) = std::str::from_utf8(data) {
                            if let Some(cb) = &callback_clone {
                                cb(&run_id_clone, &agent_id_clone, &task_id_clone, &call_id_clone, s, "text");
                            }
                        }
                    }
                    Err(e) => {
                        if e.kind() == std::io::ErrorKind::WouldBlock {
                            if last_read_time.elapsed().as_millis() > NO_OUTPUT_TIMEOUT_MS as u128 {
                                let status = if let Ok(mut c) = child_mutex_for_blocking.lock() {
                                    c.try_wait().ok().flatten()
                                } else {
                                    None
                                };
                                if status.is_some() {
                                    completion_tx.send(status).ok();
                                    return;
                                }
                            }
                            std::thread::sleep(std::time::Duration::from_millis(10));
                            continue;
                        }
                        completion_tx.send(None).ok();
                        return;
                    }
                }
            }
        }).await;
    });

    let timeout_dur = Duration::from_secs(timeout_secs);
    let start_wait = std::time::Instant::now();

    loop {
        if cancel_flag.load(Ordering::SeqCst) {
            tracing::info!("execute_with_pty: cancel flag detected, sending SIGTERM");
            if let Ok(mut c) = child_mutex.lock() {
                c.kill();
            }

            match tokio::time::timeout(Duration::from_secs(3), &mut completion_rx).await {
                Ok(Ok(status)) => return Ok(status),
                _ => return Ok(None),
            }
        }

        if start_wait.elapsed() >= timeout_dur {
            tracing::warn!("execute_with_pty: timeout after {}s", timeout_secs);
            if let Ok(mut c) = child_mutex.lock() {
                c.kill();
            }
            return Err(ExecutorError::IoError(format!("Timeout after {}s", timeout_secs)));
        }

        match tokio::time::timeout(Duration::from_millis(100), &mut completion_rx).await {
            Ok(Ok(status)) => return Ok(status),
            Ok(Err(_)) => return Ok(None),
            Err(_) => {}
        }
    }
}