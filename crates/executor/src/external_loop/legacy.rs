//! Legacy External Agent Loop - 兼容旧 API，统一处理五种命令

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use artifacttrace_core::{SessionStatus, ExternalCallResult, SessionYaml};

use crate::error::ExecutorError;

use super::types::{OutputCallback, TraceEventCallback, RunnerResult};
use super::execute::{execute_init, execute_send, execute_update_context, execute_takeover, execute_status};
use super::ExternalAgentRegistry;

/// 外部智能体执行循环（统一处理五种命令）
///
/// 此函数统一处理 init/send/update_context/takeover/status 五种命令
/// 新代码应使用此函数作为统一入口
///
/// 参数说明：
/// - command: 命令类型 (init/send/update_context/takeover/status)
/// - msg: 用户消息（仅 send 使用）
/// - context_update: 上下文更新内容（仅 update_context 和 init 使用）
/// - history_summary: 历史摘要内容（Layer 2），由调用方从 HistoryManager 获取
/// - recent_conversation: 最近对话内容（Layer 3），由调用方从 HistoryManager 获取
/// - selected_content: 用户选中的代码/文本（仅 send 使用）
pub async fn external_agent_loop(
    run_id: String,
    task_id: String,
    agent_id: String,
    workspace_dir: PathBuf,
    command: &str,
    msg: Option<String>,
    context_update: Option<String>,
    history_summary: Option<String>,
    recent_conversation: Option<String>,
    selected_content: Option<String>,
    output_callback: Option<OutputCallback>,
    event_callback: Option<TraceEventCallback>,
    cancel_flag: Option<Arc<AtomicBool>>,
) -> Result<RunnerResult, ExecutorError> {
    tracing::info!("external_agent_loop: starting for run_id={}, task_id={}, agent_id={}, command={}",
        run_id, task_id, agent_id, command);

    // 加载 Registry
    let registry = ExternalAgentRegistry::load(&task_id, &workspace_dir)?;

    // 获取 session
    let session = registry.get(&agent_id)?
        .ok_or_else(|| ExecutorError::ConfigError(format!("Agent not found: {}", agent_id)))?;

    tracing::info!("external_agent_loop: session status={}, runner_path={}",
        session.status, session.runner_path);

    // 根据 command 决定执行哪个函数
    let result = match command {
        "init" => {
            tracing::info!("external_agent_loop: executing init");
            execute_init(
                run_id.clone(),
                agent_id.clone(),
                task_id.clone(),
                workspace_dir.clone(),
                session.clone(),
                context_update,
                history_summary,
                recent_conversation,
                output_callback,
                event_callback,
                cancel_flag,
            ).await?
        },
        "send" => {
            tracing::info!("external_agent_loop: executing send");
            let msg_text = msg.unwrap_or_default();
            execute_send(
                run_id.clone(),
                agent_id.clone(),
                task_id.clone(),
                workspace_dir.clone(),
                session.clone(),
                msg_text,
                history_summary,
                recent_conversation,
                selected_content,
                output_callback,
                event_callback,
                cancel_flag,
            ).await?
        },
        "update_context" => {
            tracing::info!("external_agent_loop: executing update_context");
            let context_text = context_update.unwrap_or_default();
            execute_update_context(
                run_id.clone(),
                agent_id.clone(),
                task_id.clone(),
                workspace_dir.clone(),
                session.clone(),
                context_text,
                output_callback,
                event_callback,
                cancel_flag,
            ).await?
        },
        "takeover" => {
            tracing::info!("external_agent_loop: executing takeover");
            execute_takeover(
                run_id.clone(),
                agent_id.clone(),
                task_id.clone(),
                workspace_dir.clone(),
                session.clone(),
                output_callback,
                event_callback,
                cancel_flag,
            ).await?
        },
        "status" => {
            tracing::info!("external_agent_loop: executing status");
            execute_status(
                run_id.clone(),
                agent_id.clone(),
                task_id.clone(),
                workspace_dir.clone(),
                session.clone(),
                output_callback,
                event_callback,
                cancel_flag,
            ).await?
        },
        _ => {
            return Err(ExecutorError::ConfigError(format!("Unknown command: {}", command)));
        }
    };

    // 更新 registry（仅 init/send 需要）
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

    tracing::info!("external_agent_loop: completed with status={}, message_len={}",
        result.status, result.message.len());

    Ok(result)
}

/// 兼容旧 API：根据 session 状态自动选择 init 或 send
///
/// 此函数保留以兼容现有调用方，内部根据 session.status 决定 init 或 send
/// 新代码应使用 external_agent_loop 并明确指定 command
pub async fn external_agent_loop_auto(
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
    // 加载 Registry
    let registry = ExternalAgentRegistry::load(&task_id, &workspace_dir)?;

    // 获取 session
    let session = registry.get(&agent_id)?
        .ok_or_else(|| ExecutorError::ConfigError(format!("Agent not found: {}", agent_id)))?;

    // 根据 session 状态决定 command
    let command = match session.status {
        SessionStatus::Uninitialized => "init",
        _ => "send",
    };

    let result = external_agent_loop(
        run_id,
        task_id,
        agent_id,
        workspace_dir,
        command,
        msg,
        None,  // context_update
        history_summary,
        recent_conversation,
        selected_content,
        output_callback,
        event_callback,
        cancel_flag,
    ).await?;

    // 转换为 ExternalCallResult
    Ok(ExternalCallResult {
        status: if result.status == "completed" || result.status == "success" || result.status == "takeover_ready" { "success" } else { "failed" }.to_string(),
        session_id: result.session_id,
        summary: result.message,
        duration_ms: result.duration_ms,
    })
}