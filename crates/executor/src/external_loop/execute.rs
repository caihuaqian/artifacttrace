//! Execute Functions - 外部智能体执行的五个公开函数

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{channel, Sender, Receiver};

use artifacttrace_core::{RunnerEnv, SessionStatus, ExternalCallResult, SessionYaml, TraceEvent};

use crate::error::ExecutorError;

use super::types::{OutputCallback, TraceEventCallback, RunnerResult, InputFiles, RunDirConfig};
use super::RunDir;
use super::ExternalAgentRegistry;
use super::runner_caller::build_runner_command;
use super::trace_watcher::spawn_trace_watcher;
use super::pty_executor::execute_with_pty;

// ============================================================================
// Public Functions (五个公开函数)
// ============================================================================

/// 执行 runner.sh init - 初始化 session
///
/// RUN_DIR: 放到 .at/run/run_xxx/ (和 send 一样的目录结构)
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
            RunDir::create(&runs_dir, &rid)?
        }
        RunDirConfig::AgentInitDir { agent_dir, init_id } => {
            std::fs::create_dir_all(&agent_dir)
                .map_err(|e| ExecutorError::IoError(format!("创建 agent 目录失败: {}", e)))?;
            let init_dir = agent_dir.join(&init_id);
            std::fs::create_dir_all(&init_dir)
                .map_err(|e| ExecutorError::IoError(format!("创建 init 目录失败: {}", e)))?;
            RunDir { path: init_dir }
        }
        RunDirConfig::AgentStatusDir { agent_dir, status_id } => {
            std::fs::create_dir_all(&agent_dir)
                .map_err(|e| ExecutorError::IoError(format!("创建 agent 目录失败: {}", e)))?;
            let status_dir = agent_dir.join(&status_id);
            std::fs::create_dir_all(&status_dir)
                .map_err(|e| ExecutorError::IoError(format!("创建 status 目录失败: {}", e)))?;
            RunDir { path: status_dir }
        }
        RunDirConfig::AgentTakeoverDir { agent_dir, takeover_id } => {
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
        write_input_files(&input_dir, &files)?;
    } else {
        write_empty_input_files(&input_dir)?;
    }

    // 4. 构造 env
    let session_id_from_env = session.custom_env_vars.as_ref()
        .and_then(|v| v.get("SESSION_ID").cloned());

    let task_dir = workspace_dir.join("tasks").join(&task_id);
    let task_md_file = task_dir.join("TASK.md");
    let skills_file = task_dir.join("SKILLS.md");

    let msg_file_path = input_dir.join("msg.md");
    let selected_content_file_path = input_dir.join("selected_content.md");
    let history_summary_file_path = input_dir.join("history_summary.md");
    let recent_conversation_file_path = input_dir.join("recent_conversation.md");
    let context_update_file_path = input_dir.join("context_update.md");
    let injection_plan_file_path = input_dir.join("injection_plan.json");

    let session_yaml_file = workspace_dir
        .join("tasks")
        .join(&task_id)
        .join(".at")
        .join("external_agents")
        .join(format!("{}.yaml", agent_id));

    let env = RunnerEnv {
        run_id: run_id.clone(),
        agent_id: agent_id.clone(),
        agent_type: session.agent_type.clone(),
        agent_template_id: session.template_id.clone(),
        history_summary_file: history_summary_file_path.clone(),
        recent_conversation_file: recent_conversation_file_path.clone(),
        task_id: task_id.clone(),
        task_dir: task_dir.clone(),
        task_file: task_md_file.clone(),
        skills_file: skills_file.clone(),
        injection_plan_file: injection_plan_file_path.clone(),
        workspace_dir: session.workspace_dir.clone().unwrap_or(workspace_dir.clone()),
        cwd: task_dir.clone(),
        msg_file: msg_file_path.clone(),
        selected_content_file: selected_content_file_path.clone(),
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
    let need_trace_watcher = command == "send";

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
    // takeover/status 不需要实时输出流，只读取 return.json 结果
    // init/send/update_context 需要 stdio 输出
    let need_output_stream = command == "send" || command == "init" || command == "update-context";
    let output_cb = if need_output_stream { output_callback.as_ref() } else { None };

    let exit_status = execute_with_pty(
        &shell_cmd,
        &task_dir,
        session.default_timeout_secs as u64,
        &run_id,
        &agent_id,
        &task_id,
        &call_id,
        output_cb,
        cancel_flag.clone(),
    ).await?;

    tracing::info!("execute: runner.sh exit status={:?}", exit_status);

    // 9. 通知 TraceWatcher 退出并等待完成
    if need_trace_watcher && event_callback.is_some() {
        tracing::info!("execute: notifying TraceWatcher to exit");
        done_tx.send(true).ok();
        tracing::info!("execute: waiting for TraceWatcher to complete");
        complete_rx.recv().ok();
        tracing::info!("execute: TraceWatcher completed");
    }

    // 10. 读取 return.json
    let return_json_path = output_dir.join("return.json");
    let mut result = parse_return_json(&return_json_path)?;

    // 11. 从 trace.jsonl 读取完整输出（用于 return run）
    // send 命令需要从 model_call_completed 的 outputs 获取完整内容
    if command == "send" {
        let trace_path = run_dir.trace_path();
        if trace_path.exists() {
            if let Ok(trace_result) = super::trace_reader::read_trace_result(&trace_path) {
                // 用 trace.jsonl 的完整输出替换 return.json 的 message
                if !trace_result.summary.is_empty() {
                    tracing::info!(
                        "execute: replacing message with trace output ({} chars -> {} chars)",
                        result.message.len(), trace_result.summary.len()
                    );
                    result.message = trace_result.summary;
                }
            }
        }
    }

    tracing::info!("execute: completed successfully, status={}, message_len={}", result.status, result.message.len());
    Ok(result)
}

/// 写入输入文件
fn write_input_files(input_dir: &std::path::Path, files: &InputFiles) -> Result<(), ExecutorError> {
    if let Some(msg) = &files.msg {
        let msg_file = input_dir.join("msg.md");
        std::fs::write(&msg_file, msg)
            .map_err(|e| ExecutorError::IoError(format!("写入 msg.md 失败: {}", e)))?;
        tracing::info!("execute: wrote msg.md");
    }

    if let Some(context) = &files.context_update {
        let context_file = input_dir.join("context_update.md");
        std::fs::write(&context_file, context)
            .map_err(|e| ExecutorError::IoError(format!("写入 context_update.md 失败: {}", e)))?;
        tracing::info!("execute: wrote context_update.md");
    }

    // history_summary.md (send 需要)
    if let Some(history) = &files.history_summary {
        let history_file = input_dir.join("history_summary.md");
        std::fs::write(&history_file, history)
            .map_err(|e| ExecutorError::IoError(format!("写入 history_summary.md 失败: {}", e)))?;
    } else {
        let history_file = input_dir.join("history_summary.md");
        std::fs::write(&history_file, "")
            .map_err(|e| ExecutorError::IoError(format!("写入 history_summary.md 失败: {}", e)))?;
    }

    // recent_conversation.md (send 需要)
    if let Some(recent) = &files.recent_conversation {
        let recent_file = input_dir.join("recent_conversation.md");
        std::fs::write(&recent_file, recent)
            .map_err(|e| ExecutorError::IoError(format!("写入 recent_conversation.md 失败: {}", e)))?;
    } else {
        let recent_file = input_dir.join("recent_conversation.md");
        std::fs::write(&recent_file, "")
            .map_err(|e| ExecutorError::IoError(format!("写入 recent_conversation.md 失败: {}", e)))?;
    }

    // selected_content.md (send 可选)
    if let Some(selected) = &files.selected_content {
        let selected_file = input_dir.join("selected_content.md");
        std::fs::write(&selected_file, selected)
            .map_err(|e| ExecutorError::IoError(format!("写入 selected_content.md 失败: {}", e)))?;
    } else {
        let selected_file = input_dir.join("selected_content.md");
        std::fs::write(&selected_file, "")
            .map_err(|e| ExecutorError::IoError(format!("写入 selected_content.md 失败: {}", e)))?;
    }

    Ok(())
}

/// 写入空占位文件
fn write_empty_input_files(input_dir: &std::path::Path) -> Result<(), ExecutorError> {
    let files = ["msg.md", "context_update.md", "history_summary.md", "recent_conversation.md", "selected_content.md"];
    for file in files {
        std::fs::write(input_dir.join(file), "").ok();
    }
    Ok(())
}

/// 解析 return.json
fn parse_return_json(path: &std::path::Path) -> Result<RunnerResult, ExecutorError> {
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