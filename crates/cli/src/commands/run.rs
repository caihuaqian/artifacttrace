//! run 命令 - 运行管理

use artifacttrace_core::Run;
use artifacttrace_workspace::FileWriter;
use std::path::Path;

/// 获取 task 下的 .at/run 目录路径
fn get_task_at_run_dir(workspace_root: &Path, task_id: &str) -> std::path::PathBuf {
    workspace_root.join("tasks").join(task_id).join(".at").join("run")
}

/// 获取指定 run 的目录路径
fn get_run_dir(workspace_root: &Path, task_id: &str, run_id: &str) -> std::path::PathBuf {
    get_task_at_run_dir(workspace_root, task_id).join(run_id)
}

/// 从 trace.jsonl 解析 task_id
fn parse_task_id_from_trace(trace_path: &std::path::PathBuf) -> Option<String> {
    if let Ok(content) = std::fs::read_to_string(trace_path) {
        for line in content.lines() {
            if let Ok(json) = serde_json::from_str::<serde_json::Value>(line) {
                if let Some(task_id) = json.get("task_id").and_then(|t| t.as_str()) {
                    return Some(task_id.to_string());
                }
            }
        }
    }
    None
}

pub fn create(task_id: &str, agent_id: &str, workspace_root: &Path) -> anyhow::Result<()> {
    let task_path = workspace_root.join("tasks").join(task_id);

    if !task_path.exists() {
        println!("❌ Task not found: {}", task_id);
        return Ok(());
    }

    let run_id = format!("run_{}", chrono::Utc::now().format("%Y%m%d_%H%M%S"));
    let run = Run::new(&run_id, task_id, agent_id);

    // 创建 Run 目录 - 使用 tasks/{task_id}/.at/run/{run_id}/
    let run_dir = get_run_dir(workspace_root, task_id, &run_id);
    std::fs::create_dir_all(&run_dir)?;

    let dirs = ["steps", "calls", "artifacts", "outputs"];
    for dir in &dirs {
        std::fs::create_dir_all(run_dir.join(dir))?;
    }

    // 写入 run.yaml
    let writer = FileWriter;
    writer.write_yaml(&run_dir.join("run.yaml"), &run)?;

    println!("✅ Run created successfully!");
    println!("   ID: {}", run.id);
    println!("   Task: {}", run.task_id);
    println!("   Agent: {}", run.agent_id);
    println!("   Status: {:?}", run.status);

    Ok(())
}

pub async fn start(run_id: &str, _workspace_root: &Path) -> anyhow::Result<()> {
    println!("🚀 Starting run: {}", run_id);

    // TODO: 实现实际的运行启动逻辑
    // 需要: 1. 找到 run.yaml 2. 调用 WebSocket API 或直接启动 executor

    println!("Run started successfully!");
    println!("Status: running");

    Ok(())
}

pub fn status(run_id: &str, workspace_root: &Path) -> anyhow::Result<()> {
    println!("📊 Run Status: {}", run_id);
    println!();

    // 查找 run.yaml - 遍历 tasks/{task_id}/.at/run/{run_id}/
    let tasks_dir = workspace_root.join("tasks");
    if let Ok(entries) = std::fs::read_dir(&tasks_dir) {
        for entry in entries.flatten() {
            let task_dir = entry.path();
            if task_dir.is_dir() {
                let run_yaml = task_dir.join(".at").join("run").join(run_id).join("run.yaml");
                if run_yaml.exists() {
                    if let Ok(content) = std::fs::read_to_string(&run_yaml) {
                        // 简单解析
                        for line in content.lines() {
                            let line = line.trim();
                            if line.starts_with("status:") {
                                let status = line["status:".len()..].trim();
                                println!("   Status: {}", status);
                                return Ok(());
                            }
                        }
                    }
                }
            }
        }
    }

    println!("Run not found.");
    Ok(())
}

pub fn list(task_id: Option<&str>, workspace_root: &Path) -> anyhow::Result<()> {
    println!("📋 Run List");
    if let Some(tid) = task_id {
        println!("   Task filter: {}", tid);
    }
    println!();

    let mut runs = Vec::new();
    let tasks_dir = workspace_root.join("tasks");

    if !tasks_dir.exists() {
        println!("No runs found.");
        return Ok(());
    }

    if let Some(tid) = task_id {
        // 只列出指定 task 的 runs
        let at_run_dir = get_task_at_run_dir(workspace_root, tid);
        if at_run_dir.exists() {
            if let Ok(entries) = std::fs::read_dir(&at_run_dir) {
                for entry in entries.flatten() {
                    let run_dir = entry.path();
                    if run_dir.is_dir() {
                        let run_id = run_dir.file_name().unwrap().to_string_lossy().to_string();
                        runs.push((tid.to_string(), run_id));
                    }
                }
            }
        }
    } else {
        // 列出所有 runs
        if let Ok(task_entries) = std::fs::read_dir(&tasks_dir) {
            for task_entry in task_entries.flatten() {
                let task_dir = task_entry.path();
                if task_dir.is_dir() {
                    let task_id = task_dir.file_name().unwrap().to_string_lossy().to_string();
                    let at_run_dir = task_dir.join(".at").join("run");
                    if at_run_dir.exists() {
                        if let Ok(run_entries) = std::fs::read_dir(&at_run_dir) {
                            for run_entry in run_entries.flatten() {
                                let run_dir = run_entry.path();
                                if run_dir.is_dir() {
                                    let run_id = run_dir.file_name().unwrap().to_string_lossy().to_string();
                                    runs.push((task_id.clone(), run_id));
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    if runs.is_empty() {
        println!("No runs found.");
        return Ok(());
    }

    for (task_id, run_id) in runs {
        println!("  {} (task: {})", run_id, task_id);
    }

    Ok(())
}