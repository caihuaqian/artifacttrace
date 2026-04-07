//! task 命令 - 任务管理

use artifacttrace_core::Task;
use std::path::Path;

pub fn create(title: &str, workspace_root: &Path) -> anyhow::Result<()> {
    match Task::create_dir(workspace_root, title) {
        Ok(task_id) => {
            let task_path = workspace_root.join("tasks").join(&task_id);
            if let Some(task) = Task::from_dir(&task_path) {
                println!("✅ Task created successfully!");
                println!("   ID: {}", task.id);
                println!("   Title: {}", task.title);
                println!("   Status: {:?}", task.status);
            } else {
                println!("✅ Task directory created: {}", task_id);
            }
        }
        Err(e) => {
            println!("❌ Failed to create task: {}", e);
        }
    }

    Ok(())
}

pub fn list(workspace_root: &Path) -> anyhow::Result<()> {
    println!("📋 Task List");
    println!();

    let tasks_dir = workspace_root.join("tasks");

    if !tasks_dir.exists() {
        println!("No tasks found.");
        return Ok(());
    }

    let mut tasks = Vec::new();

    if let Ok(entries) = std::fs::read_dir(&tasks_dir) {
        for entry in entries.flatten() {
            let task_dir = entry.path();
            if task_dir.is_dir() {
                if let Some(task) = Task::from_dir(&task_dir) {
                    tasks.push(task);
                }
            }
        }
    }

    if tasks.is_empty() {
        println!("No tasks found.");
        return Ok(());
    }

    // 按创建时间排序
    tasks.sort_by(|a, b| b.created_at.cmp(&a.created_at));

    for task in tasks {
        println!("  {} - {} [{:?}]", task.id, task.title, task.status);
    }

    Ok(())
}

pub fn show(task_id: &str, workspace_root: &Path) -> anyhow::Result<()> {
    let task_path = workspace_root.join("tasks").join(task_id);

    match Task::from_dir(&task_path) {
        Some(task) => {
            println!("📋 Task: {}", task.id);
            println!();
            println!("   Title: {}", task.title);
            println!("   Status: {:?}", task.status);
            println!("   Created: {}", task.created_at.format("%Y-%m-%d %H:%M:%S"));
            println!("   Updated: {}", task.updated_at.format("%Y-%m-%d %H:%M:%S"));
        }
        None => {
            println!("Task not found: {}", task_id);
        }
    }

    Ok(())
}