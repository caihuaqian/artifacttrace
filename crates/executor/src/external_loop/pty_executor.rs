//! PTY Executor - 使用 PTY 执行 shell 命令

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[allow(unused_imports)]
use portable_pty::{native_pty_system, ChildKiller, CommandBuilder, ExitStatus, PtySize};

use crate::bundled_node::build_env_for_external_agent;
use crate::error::ExecutorError;

use super::types::OutputCallback;

/// 默认超时延长策略：有活动时每次延长的时间（秒）
const DEFAULT_EXTENSION_SECS: u64 = 60;

/// Execute shell command with PTY for real-time output streaming
///
/// 超时策略：
/// - 如果进程有持续输出（在 timeout 内有新数据），自动延长超时
/// - 避免长时间运行的任务被误杀
pub async fn execute_with_pty(
    shell_cmd: &str,
    working_dir: &PathBuf,
    workspace_dir: Option<&std::path::Path>,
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
            return Err(ExecutorError::IoError(format!(
                "Failed to create PTY: {}",
                e
            )));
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

        // 设置打包的 Node/Playwright 环境（兼容已有 PATH）
        // 优先用 workspace_dir 下的 node_playwright（找不到再回退到 exe 同目录）
        if let Some((path, node_path)) = build_env_for_external_agent(workspace_dir) {
            cmd.env("PATH", path);
            cmd.env("NODE_PATH", node_path);
            tracing::info!(
                "execute_with_pty: set bundled PATH and NODE_PATH (workspace_dir={:?})",
                workspace_dir
            );
        }
    }

    #[cfg(windows)]
    let mut cmd = CommandBuilder::new("cmd");
    #[cfg(windows)]
    {
        cmd.args(["/C", shell_cmd]);
        cmd.cwd(working_dir);

        // 设置打包的 Node/Playwright 环境（兼容已有 PATH）
        // 优先用 workspace_dir 下的 node_playwright（找不到再回退到 exe 同目录）
        if let Some((path, node_path)) = build_env_for_external_agent(workspace_dir) {
            cmd.env("PATH", path);
            cmd.env("NODE_PATH", node_path);
            tracing::info!(
                "execute_with_pty: set bundled PATH and NODE_PATH (workspace_dir={:?})",
                workspace_dir
            );
        }
    }

    let child = match pair.slave.spawn_command(cmd) {
        Ok(c) => c,
        Err(e) => {
            tracing::error!("execute_with_pty: failed to spawn command: {}", e);
            return Err(ExecutorError::IoError(format!(
                "Failed to spawn command: {}",
                e
            )));
        }
    };

    tracing::info!(
        "execute_with_pty: child spawned with pid={:?}",
        child.process_id()
    );

    let mut reader = match pair.master.try_clone_reader() {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("execute_with_pty: failed to clone reader: {}", e);
            return Err(ExecutorError::IoError(format!(
                "Failed to clone PTY reader: {}",
                e
            )));
        }
    };

    let (completion_tx, mut completion_rx) = tokio::sync::oneshot::channel::<Option<ExitStatus>>();

    let child_mutex = Arc::new(std::sync::Mutex::new(child));
    let child_mutex_for_blocking = Arc::clone(&child_mutex);

    // 共享的最后活动时间（用于超时延长）
    let last_activity_time = Arc::new(Mutex::new(Instant::now()));
    let last_activity_time_for_blocking = Arc::clone(&last_activity_time);
    let last_activity_time_for_timeout = Arc::clone(&last_activity_time);

    let run_id_clone = run_id.to_string();
    let agent_id_clone = agent_id.to_string();
    let task_id_clone = task_id.to_string();
    let call_id_clone = call_id.to_string();
    let callback_clone = output_callback.map(|cb| Arc::clone(cb));

    tokio::spawn(async move {
        let _ = tokio::task::spawn_blocking(move || {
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

                        // 更新共享的最后活动时间
                        if let Ok(mut t) = last_activity_time_for_blocking.lock() {
                            *t = Instant::now();
                        }

                        let data = &buf[..n];

                        if let Ok(s) = std::str::from_utf8(data) {
                            if let Some(cb) = &callback_clone {
                                cb(
                                    &run_id_clone,
                                    &agent_id_clone,
                                    &task_id_clone,
                                    &call_id_clone,
                                    s,
                                    "text",
                                );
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
        })
        .await;
    });

    let timeout_dur = Duration::from_secs(timeout_secs);
    let start_wait = std::time::Instant::now();
    let mut extended_timeout_count = 0u32;
    const MAX_EXTENSIONS: u32 = 10; // 最多延长10次，避免无限延长

    loop {
        if cancel_flag.load(Ordering::SeqCst) {
            tracing::info!("execute_with_pty: cancel flag detected, sending SIGTERM");
            if let Ok(mut c) = child_mutex.lock() {
                let _ = c.kill();
            }

            match tokio::time::timeout(Duration::from_secs(3), &mut completion_rx).await {
                Ok(Ok(status)) => return Ok(status),
                _ => return Ok(None),
            }
        }

        // 检查最后活动时间，决定是否延长超时
        let last_activity_ago = if let Ok(t) = last_activity_time_for_timeout.lock() {
            t.elapsed()
        } else {
            Duration::ZERO
        };

        // 如果最近10秒内有输出活动，且还没超过最大延长次数，则延长超时
        let should_extend = last_activity_ago < Duration::from_secs(10)
            && extended_timeout_count < MAX_EXTENSIONS;

        let effective_timeout = if should_extend {
            extended_timeout_count += 1;
            tracing::info!(
                "execute_with_pty: extending timeout due to recent activity ({}s ago, extension #{})",
                last_activity_ago.as_secs(),
                extended_timeout_count
            );
            timeout_dur + Duration::from_secs(DEFAULT_EXTENSION_SECS)
        } else {
            timeout_dur
        };

        if start_wait.elapsed() >= effective_timeout {
            tracing::warn!(
                "execute_with_pty: timeout after {}s (extended: {})",
                start_wait.elapsed().as_secs(),
                should_extend
            );
            if let Ok(mut c) = child_mutex.lock() {
                let _ = c.kill();
            }
            return Err(ExecutorError::IoError(format!(
                "Timeout after {}s",
                start_wait.elapsed().as_secs()
            )));
        }

        match tokio::time::timeout(Duration::from_millis(100), &mut completion_rx).await {
            Ok(Ok(status)) => return Ok(status),
            Ok(Err(_)) => return Ok(None),
            Err(_) => {}
        }
    }
}
