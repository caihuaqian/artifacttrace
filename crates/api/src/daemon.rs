//! Daemon 进程管理
//!
//! 提供通用后台进程的启动、停止功能

use artifacttrace_executor::tool_context::{ProcessSourceType, ToolContext};
use artifacttrace_executor::tool_context_registry::get_tool_context_registry;
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};

/// 启动 Daemon 进程
///
/// # Arguments
/// * `name` - 服务名称（用于标识）
/// * `command` - 可执行命令
/// * `args` - 命令参数
/// * `env` - 环境变量
/// * `workspace_root` - workspace 根目录
/// * `workdir` - 工作目录（相对于 workspace_root）
///
/// # Returns
/// * `Ok((tool_context_id, pid))` - 启动成功
/// * `Err(String)` - 启动失败
pub fn start_daemon_process(
    name: &str,
    command: &str,
    args: &[String],
    env: &HashMap<String, String>,
    workspace_root: &PathBuf,
    workdir: Option<&str>,
) -> Result<(String, Option<u32>), String> {
    // 解析工作目录：默认为 workspace_root，如果指定了 workdir 则相对于 workspace_root
    let working_dir = if let Some(wd) = workdir {
        if wd.is_empty() || wd == "." {
            workspace_root.clone()
        } else {
            workspace_root.join(wd)
        }
    } else {
        workspace_root.clone()
    };

    // 创建日志目录
    let log_dir = workspace_root.join(".at").join("logs");
    std::fs::create_dir_all(&log_dir).map_err(|e| format!("无法创建日志目录: {}", e))?;

    let log_path = log_dir.join(format!("{}.log", name));

    #[cfg(unix)]
    {
        // 构建环境变量字符串
        let env_str = env
            .iter()
            .map(|(k, v)| format!("{}={}", k, v))
            .collect::<Vec<_>>()
            .join(" ");

        // 构建参数字符串
        let args_str = args
            .iter()
            .map(|a| {
                if a.contains(' ') || a.contains('"') {
                    format!("\"{}\"", a.replace('"', "\\\""))
                } else {
                    a.clone()
                }
            })
            .collect::<Vec<_>>()
            .join(" ");

        // quoted command path
        let quoted_cmd = if command.contains(' ') {
            format!("\"{}\"", command)
        } else {
            command.to_string()
        };

        #[cfg(target_os = "linux")]
        let shell_cmd = if env.is_empty() {
            format!(
                "setsid {} {} > \"{}\" 2>&1",
                quoted_cmd,
                args_str,
                log_path.display()
            )
        } else {
            format!(
                "setsid {} {} {} > \"{}\" 2>&1",
                env_str,
                quoted_cmd,
                args_str,
                log_path.display()
            )
        };

        #[cfg(target_os = "macos")]
        // 使用双 fork 模式让进程完全脱离进程组
        let shell_cmd = if env.is_empty() {
            format!(
                "( nohup {} {} > \"{}\" 2>&1 & )",
                quoted_cmd,
                args_str,
                log_path.display()
            )
        } else {
            format!(
                "( {} {} {} > \"{}\" 2>&1 & )",
                env_str,
                quoted_cmd,
                args_str,
                log_path.display()
            )
        };

        tracing::info!("Launching daemon '{}': sh -c '{}'", name, shell_cmd);
        tracing::info!("Daemon '{}' working_dir: {}", name, working_dir.display());

        let mut shell = Command::new("sh");
        shell.arg("-c").arg(&shell_cmd);
        shell.current_dir(&working_dir);

        match shell.spawn() {
            Ok(shell_child) => {
                let shell_pid = shell_child.id();
                drop(shell_child); // 不等待 shell 退出

                let tool_context_id = format!("daemon_{}", uuid::Uuid::new_v4());

                tracing::info!(
                    "Daemon '{}' spawned (shell PID {} was transient)",
                    name,
                    shell_pid
                );

                // 注意：detached 进程无法获取真实 PID
                // 由调用方通过其他方式检测（如端口、文件锁等）
                Ok((tool_context_id, None))
            }
            Err(e) => Err(format!("启动 daemon '{}' 失败: {}", name, e)),
        }
    }

    #[cfg(not(unix))]
    {
        // Windows: 使用 start 命令后台启动
        let args_str = args.join(" ");
        let env_str = env
            .iter()
            .map(|(k, v)| format!("set {}={}", k, v))
            .collect::<Vec<_>>()
            .join(" && ");

        let shell_cmd = if env.is_empty() {
            format!(
                "start /B {} {} > \"{}\" 2>&1",
                command,
                args_str,
                log_path.display()
            )
        } else {
            format!(
                "{} && start /B {} {} > \"{}\" 2>&1",
                env_str,
                command,
                args_str,
                log_path.display()
            )
        };

        tracing::info!("Launching daemon '{}': cmd /c '{}'", name, shell_cmd);
        tracing::info!("Daemon '{}' working_dir: {}", name, working_dir.display());

        let mut shell = Command::new("cmd");
        shell.arg("/c").arg(&shell_cmd);
        shell.current_dir(&working_dir);

        match shell.spawn() {
            Ok(child) => {
                let pid = child.id();
                let tool_context_id = format!("daemon_{}", uuid::Uuid::new_v4());
                tracing::info!("Daemon '{}' started with PID {}", name, pid);
                Ok((tool_context_id, Some(pid)))
            }
            Err(e) => Err(format!("启动 daemon '{}' 失败: {}", name, e)),
        }
    }
}

/// 注册 Daemon 到 ToolContextRegistry
///
/// 由 persistent_services.rs 调用，在进程启动后注册
pub fn register_daemon(
    name: &str,
    tool_context_id: &str,
    pid: Option<u32>,
    workspace_root: Option<PathBuf>,
) {
    let registry = get_tool_context_registry();
    if let Some(reg) = registry {
        // 创建 cancel_callback 来 kill 进程
        let cancel_cb = Arc::new(|p: u32| {
            tracing::info!("Daemon cancel_callback: killing PID {}", p);
            #[cfg(unix)]
            {
                let _ = std::process::Command::new("kill")
                    .arg("-9")
                    .arg(p.to_string())
                    .output();
            }
            #[cfg(not(unix))]
            {
                let _ = std::process::Command::new("taskkill")
                    .args(["/F", "/PID", &p.to_string()])
                    .output();
            }
        });

        let ctx = ToolContext {
            id: tool_context_id.to_string(),
            source_type: ProcessSourceType::Daemon,
            pid: Mutex::new(pid),
            workspace_root: workspace_root.unwrap_or_default(),
            persistent: true,
            persistent_name: Some(name.to_string()),
            // 其他必要字段
            tool_call_id: format!("daemon_{}", name),
            tool_name: "daemon".to_string(),
            status: Mutex::new(artifacttrace_core::ToolCallStatus::Running),
            start_time: std::time::Instant::now(),
            start_timestamp_ms: std::time::SystemTime::now()
                .duration_since(std::time::SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_millis() as u64,
            cancel_flag: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            switch_to_background_flag: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            cancel_callback: pid.map(|_p| Arc::clone(&cancel_cb) as Arc<dyn Fn(u32) + Send + Sync>),
            output_head: Mutex::new(String::new()),
            output_tail: Mutex::new(std::collections::VecDeque::new()),
            total_output_bytes: Mutex::new(0),
            error: Mutex::new(None),
            result: Mutex::new(None),
            input_file_refs: Mutex::new(Vec::new()),
            output_file_refs: Mutex::new(Vec::new()),
            modified_file_refs: Mutex::new(Vec::new()),
            command: None,
            arguments: None,
            permit: None,
            run_id: String::new(),
            agent_id: String::new(),
            task_id: None,
            task_dir: None,
            depth: 0,
            max_agent_depth: 4,
            root_run_id: None,
            history_mode: None,
            ui_context: None,
            mode: None,
            injection_plan: None,
            event_callback: None,
        };
        let ctx_arc = reg.register_sync(ctx);
        tracing::info!(
            "Registered daemon '{}' to ToolContextRegistry: id={}",
            name,
            ctx_arc.id
        );
    }
}

/// 停止 Daemon 进程
///
/// # Arguments
/// * `pid` - 进程 PID
///
/// # Returns
/// * `Ok(())` - 停止成功
/// * `Err(String)` - 停止失败
pub fn stop_daemon_process(pid: u32) -> Result<(), String> {
    #[cfg(unix)]
    {
        // 先发送 SIGTERM，等待 2 秒，再发送 SIGKILL
        let term_result = Command::new("kill")
            .arg("-15")
            .arg(pid.to_string())
            .output();

        match term_result {
            Ok(output) if output.status.success() => {
                tracing::info!("Sent SIGTERM to daemon PID {}", pid);

                // 等待进程退出
                for _ in 0..10 {
                    std::thread::sleep(std::time::Duration::from_millis(200));
                    // 检查进程是否还存在
                    let check = Command::new("kill")
                        .arg("-0") // 只是检查进程存在
                        .arg(pid.to_string())
                        .output();
                    if let Ok(o) = check {
                        if !o.status.success() {
                            tracing::info!("Daemon PID {} exited gracefully", pid);
                            return Ok(());
                        }
                    }
                }

                // 进程未退出，发送 SIGKILL
                tracing::warn!("Daemon PID {} did not exit, sending SIGKILL", pid);
                let kill_result = Command::new("kill").arg("-9").arg(pid.to_string()).output();

                match kill_result {
                    Ok(o) if o.status.success() => Ok(()),
                    Ok(o) => Err(format!(
                        "SIGKILL 失败: {}",
                        String::from_utf8_lossy(&o.stderr)
                    )),
                    Err(e) => Err(format!("执行 kill 失败: {}", e)),
                }
            }
            Ok(_output) => {
                // SIGTERM 失败，直接 SIGKILL
                tracing::warn!("SIGTERM failed, sending SIGKILL to PID {}", pid);
                let kill_result = Command::new("kill").arg("-9").arg(pid.to_string()).output();

                match kill_result {
                    Ok(o) if o.status.success() => Ok(()),
                    Ok(o) => Err(format!(
                        "SIGKILL 失败: {}",
                        String::from_utf8_lossy(&o.stderr)
                    )),
                    Err(e) => Err(format!("执行 kill 失败: {}", e)),
                }
            }
            Err(e) => Err(format!("发送终止信号失败: {}", e)),
        }
    }

    #[cfg(not(unix))]
    {
        // Windows: 使用 taskkill
        let result = Command::new("taskkill")
            .args(["/F", "/PID", &pid.to_string()])
            .output();

        match result {
            Ok(output) if output.status.success() => {
                tracing::info!("Killed daemon PID {}", pid);
                Ok(())
            }
            Ok(output) => Err(format!(
                "taskkill 失败: {}",
                String::from_utf8_lossy(&output.stderr)
            )),
            Err(e) => Err(format!("执行 taskkill 失败: {}", e)),
        }
    }
}

/// 检查进程是否存活
pub fn is_process_alive(pid: u32) -> bool {
    #[cfg(unix)]
    {
        let result = Command::new("kill").arg("-0").arg(pid.to_string()).output();
        result.map(|o| o.status.success()).unwrap_or(false)
    }

    #[cfg(not(unix))]
    {
        // Windows: 使用 tasklist 检查
        let result = Command::new("tasklist")
            .args(["/FI", &format!("PID eq {}", pid)])
            .output();
        result
            .map(|o| {
                let stdout = String::from_utf8_lossy(&o.stdout);
                stdout.contains(&pid.to_string())
            })
            .unwrap_or(false)
    }
}
