//! Interactive PTY spawn for external agent resume terminal.
//!
//! 复用 `tools/shell.rs::execute_pty` 的 PTY 创建 + reader loop + `set_pty_handles` 模式，
//! 但不绑定 Tool 执行/timeout，专为 external agent（claude/codex）的内嵌交互终端：
//! spawn 后把输出采集到 `ToolContext`（供 `/ws/terminal` 增量读取），PTY writer/master
//! 注册到 registry（供 `/ws/terminal` 写 stdin / resize）。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use portable_pty::{CommandBuilder, PtySize, native_pty_system};

use crate::tool_context::{ProcessSourceType, ToolContext};
use crate::tool_context_registry::get_tool_context_registry;

/// 为 external agent 内嵌终端构造一个 `ToolContext`（不绑定 Run/Agent 执行）。
/// `/ws/terminal` 要求 tool_context 在 registry 里且 status=Running 才能连。
pub fn build_external_terminal_context(
    agent_id: String,
    task_id: String,
    workspace_root: PathBuf,
    task_dir: PathBuf,
    command: String,
) -> ToolContext {
    use std::collections::VecDeque;
    use std::sync::Mutex;
    use std::time::Instant;

    let id = format!("tc_{}", uuid::Uuid::new_v4());
    let start_timestamp_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;

    ToolContext {
        id,
        tool_call_id: format!("external_terminal_{}", agent_id),
        tool_name: "external_agent_terminal".to_string(),
        status: Mutex::new(artifacttrace_core::ToolCallStatus::Running),
        start_time: Instant::now(),
        start_timestamp_ms,
        cancel_flag: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        switch_to_background_flag: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        cancel_callback: None,
        pid: Mutex::new(None),
        output_head: Mutex::new(String::new()),
        output_tail: Mutex::new(VecDeque::new()),
        total_output_bytes: Mutex::new(0),
        error: Mutex::new(None),
        result: Mutex::new(None),
        input_file_refs: Mutex::new(Vec::new()),
        output_file_refs: Mutex::new(Vec::new()),
        modified_file_refs: Mutex::new(Vec::new()),
        command: Some(command),
        arguments: None,
        permit: None,
        run_id: String::new(),
        agent_id,
        task_id: Some(task_id),
        workspace_root,
        task_dir: Some(task_dir),
        depth: 0,
        max_agent_depth: 0,
        root_run_id: None,
        history_mode: None,
        ui_context: None,
        mode: None,
        injection_plan: None,
        event_callback: None,
        persistent: false,
        persistent_name: None,
        source_type: ProcessSourceType::Shell,
    }
}

/// 为 external agent spawn 一个交互式 PTY。
/// - 输出采集到 `ctx`（`emit_output`），供 `/ws/terminal` 增量读取；
/// - PTY writer/master 注册到 registry，供 `/ws/terminal` 写 stdin / resize；
/// - reader loop 跑在 `spawn_blocking` 里，子进程退出（EOF）时把 status 置 Completed。
pub fn spawn_interactive_pty(
    ctx: Arc<ToolContext>,
    command: &str,
    working_dir: &Path,
    extra_env: &HashMap<String, String>,
) -> Result<(), String> {
    let pty_system = native_pty_system();
    let pair = pty_system
        .openpty(PtySize {
            rows: 24,
            cols: 80,
            pixel_width: 0,
            pixel_height: 0,
        })
        .map_err(|e| format!("Failed to create PTY: {}", e))?;

    let mut cmd = CommandBuilder::new("sh");
    cmd.arg("-c");
    cmd.arg(command);
    cmd.cwd(working_dir);

    // 继承当前进程环境（含 PATH，使 claude/codex 可见）
    for (k, v) in std::env::vars() {
        cmd.env(k, v);
    }
    // 额外 env（SESSION_ID、HTTP_PROXY/HTTPS_PROXY 等）
    for (k, v) in extra_env.iter() {
        cmd.env(k, v);
    }

    let child = pair
        .slave
        .spawn_command(cmd)
        .map_err(|e| format!("Failed to spawn command: {}", e))?;
    if let Some(pid) = child.process_id() {
        ctx.update_pid(pid);
    }

    let mut reader = pair
        .master
        .try_clone_reader()
        .map_err(|e| format!("Failed to clone PTY reader: {}", e))?;
    let writer = pair
        .master
        .take_writer()
        .map_err(|e| format!("Failed to take PTY writer: {}", e))?;

    // 注册 PTY handles，/ws/terminal 连上即可读写 + 切异步模式（避免超时 kill）
    if let Some(reg) = get_tool_context_registry() {
        reg.set_pty_handles(&ctx.id, writer, pair.master);
        reg.switch_async_mode(&ctx.id);
    }

    // reader loop：阻塞读 PTY，采集到 ctx；子进程退出（EOF）时置 Completed
    let ctx_for_loop = Arc::clone(&ctx);
    let cancel_flag = ctx.cancel_flag.clone();
    let child_mutex = Arc::new(std::sync::Mutex::new(child));

    tokio::spawn(async move {
        let ctx_b = Arc::clone(&ctx_for_loop);
        let cancel_b = cancel_flag.clone();
        let child_b = Arc::clone(&child_mutex);
        let _ = tokio::task::spawn_blocking(move || {
            use portable_pty::ChildKiller;
            let mut buf = [0u8; 4096];
            loop {
                if cancel_b.load(std::sync::atomic::Ordering::SeqCst) {
                    if let Ok(mut c) = child_b.lock() {
                        let _ = c.kill();
                    }
                    return;
                }
                match reader.read(&mut buf) {
                    Ok(0) => {
                        if let Ok(mut st) = ctx_b.status.lock() {
                            *st = artifacttrace_core::ToolCallStatus::Completed;
                        }
                        return;
                    }
                    Ok(n) => {
                        let data = &buf[..n];
                        if let Ok(s) = std::str::from_utf8(data) {
                            ctx_b.emit_output("pty", s);
                        } else {
                            ctx_b.emit_output_raw("pty", data);
                        }
                    }
                    Err(e) => {
                        if e.kind() == std::io::ErrorKind::WouldBlock {
                            std::thread::sleep(std::time::Duration::from_millis(10));
                            continue;
                        }
                        return;
                    }
                }
            }
        })
        .await;
    });

    Ok(())
}
