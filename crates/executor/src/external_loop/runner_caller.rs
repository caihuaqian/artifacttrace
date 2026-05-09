//! Runner Caller
//!
//! 构造 runner.sh 执行命令。
//! runner.sh 从 env.sh 读取 SESSION_ID，不接受 --session-id 参数。
//!
//! 执行流程：
//! 1. cd 到 task_dir（runner.sh 在 task 目录下执行）
//! 2. source env.sh（注入环境变量）
//! 3. bash {workspace_dir}/{runner_path}（runner_path 是相对于 workspace 的路径）
//!
//! 支持五个命令：init, send, update-context, takeover, status

use std::path::Path;

/// 构造 runner.sh 执行命令
pub fn build_runner_command(
    task_dir: &Path,
    workspace_dir: &Path,
    run_dir: &Path,
    runner_path: &str,
    command: &str,
    _session_id: Option<&str>,  // SESSION_ID 已在 env.sh 中设置，runner.sh 从 env.sh 读取
) -> String {
    // runner.sh 在 task_dir 下执行，runner_path 是相对于 workspace 的路径
    // 所以 runner.sh 的绝对路径是 workspace_dir/runner_path
    let runner_abs_path = workspace_dir.join(runner_path);

    match command {
        "init" => format!(
            "cd {} && source {}/env.sh && bash {} init",
            task_dir.display(),
            run_dir.display(),
            runner_abs_path.display()
        ),
        "send" => format!(
            "cd {} && source {}/env.sh && bash {} send",
            task_dir.display(),
            run_dir.display(),
            runner_abs_path.display()
        ),
        "update-context" => format!(
            "cd {} && source {}/env.sh && bash {} update-context",
            task_dir.display(),
            run_dir.display(),
            runner_abs_path.display()
        ),
        "takeover" => format!(
            "cd {} && source {}/env.sh && bash {} takeover",
            task_dir.display(),
            run_dir.display(),
            runner_abs_path.display()
        ),
        "status" => format!(
            "cd {} && source {}/env.sh && bash {} status",
            task_dir.display(),
            run_dir.display(),
            runner_abs_path.display()
        ),
        _ => panic!("Invalid command: {}. Supported: init, send, update-context, takeover, status", command),
    }
}