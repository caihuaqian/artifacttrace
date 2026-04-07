//! Task 对象定义
//!
//! Task - Agent 所承担的工作目标（意图级对象）
//! 以文件夹为中心，属性从文件系统推断

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

/// Task 状态 - 动态计算，不从文件读取
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    /// 待执行
    Pending,
    /// 执行中
    Running,
    /// 已完成
    Completed,
    /// 执行失败
    Failed,
}

/// Task - Agent 所承担的工作目标
///
/// 属性来源：
/// - id: 文件夹名
/// - title: 从文件夹名推导
/// - created_at: 文件夹创建时间
/// - updated_at: 文件夹修改时间
/// - status: 从 runs 动态计算
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Task {
    /// 唯一标识符 (文件夹名)
    pub id: String,
    /// 任务标题 (从文件夹名推导)
    pub title: String,
    /// 创建时间 (文件夹创建时间)
    pub created_at: DateTime<Utc>,
    /// 更新时间 (文件夹修改时间)
    pub updated_at: DateTime<Utc>,
    /// 任务状态 (从 runs 动态计算)
    pub status: TaskStatus,
}

impl Task {
    /// 从文件夹路径读取 Task 信息
    pub fn from_dir(path: &Path) -> Option<Self> {
        if !path.is_dir() {
            return None;
        }

        let id = path.file_name()?.to_string_lossy().to_string();
        let title = Self::derive_title(&id);

        let metadata = fs::metadata(path).ok()?;

        // 获取创建时间 (不同平台处理)
        let created_at = metadata.created()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| DateTime::from_timestamp(d.as_secs() as i64, d.subsec_nanos()))
            .flatten()
            .unwrap_or_else(Utc::now);

        let updated_at = metadata.modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| DateTime::from_timestamp(d.as_secs() as i64, d.subsec_nanos()))
            .flatten()
            .unwrap_or_else(Utc::now);

        // 计算 status (从 runs 目录)
        let status = Self::compute_status(path);

        Some(Self {
            id,
            title,
            created_at,
            updated_at,
            status,
        })
    }

    /// 从文件夹名推导标题
    /// "03-30-test-task" -> "Test Task"
    fn derive_title(id: &str) -> String {
        // 去掉日期前缀 (MM-DD-)
        let without_date = if id.len() > 6 && id.chars().nth(2) == Some('-') && id.chars().nth(5) == Some('-') {
            &id[6..]
        } else {
            id
        };

        // 将连字符转为空格，首字母大写
        without_date
            .split('-')
            .map(|word| {
                let mut chars = word.chars();
                match chars.next() {
                    None => String::new(),
                    Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// 从 tasks/{task_id}/.at/run 目录计算状态
    /// 规则：显示最新一个 run 的状态
    fn compute_status(task_path: &Path) -> TaskStatus {
        // 获取 task_id
        let task_id = match task_path.file_name() {
            Some(name) => name.to_string_lossy().to_string(),
            None => return TaskStatus::Pending,
        };

        // 获取 workspace_root: task_path = workspace_root/tasks/{task_id}
        let workspace_root = match task_path.parent().and_then(|p| p.parent()) {
            Some(root) => root,
            None => return TaskStatus::Pending,
        };

        let at_run_dir = workspace_root.join("tasks").join(&task_id).join(".at").join("run");

        if !at_run_dir.exists() {
            return TaskStatus::Pending;
        }

        // 收集所有 run 及其修改时间
        let mut runs: Vec<(std::time::SystemTime, String)> = Vec::new();

        if let Ok(entries) = fs::read_dir(&at_run_dir) {
            for entry in entries.flatten() {
                let run_dir = entry.path();
                if run_dir.is_dir() {
                    let trace_path = run_dir.join("trace.jsonl");
                    if trace_path.exists() {
                        // 获取 trace 文件的修改时间作为 run 的最后更新时间
                        if let Ok(metadata) = fs::metadata(&trace_path) {
                            if let Ok(modified) = metadata.modified() {
                                // 从 trace 判断状态
                                if let Ok(content) = fs::read_to_string(&trace_path) {
                                    let status = Self::parse_run_status_from_trace(&content);
                                    runs.push((modified, status.to_string()));
                                }
                            }
                        }
                    }
                }
            }
        }

        if runs.is_empty() {
            return TaskStatus::Pending;
        }

        // 按修改时间排序，最新的在前面
        runs.sort_by(|a, b| b.0.cmp(&a.0));

        // 返回最新 run 的状态
        match runs[0].1.as_str() {
            "running" => TaskStatus::Running,
            "completed" => TaskStatus::Completed,
            "failed" => TaskStatus::Failed,
            _ => TaskStatus::Pending,
        }
    }

    /// 从 trace 内容解析 run 状态
    fn parse_run_status_from_trace(content: &str) -> &str {
        let mut status = "pending";
        for line in content.lines() {
            if line.contains("\"run_started\"") {
                status = "running";
            } else if line.contains("\"run_completed\"") {
                status = "completed";
            } else if line.contains("\"run_failed\"") {
                status = "failed";
            }
        }
        status
    }

    /// 创建新的 Task 目录
    pub fn create_dir(workspace_root: &Path, title: &str) -> Result<String, String> {
        // 生成 ID: MM-DD-title-kebab-case
        let today = Utc::now();
        let date_prefix = today.format("%m-%d").to_string();
        let title_kebab = title
            .to_lowercase()
            .replace(' ', "-")
            .replace(|c: char| !c.is_alphanumeric() && c != '-', "");

        let id = format!("{}-{}", date_prefix, title_kebab);

        let task_path = workspace_root.join("tasks").join(&id);

        if task_path.exists() {
            return Err(format!("Task directory already exists: {}", id));
        }

        // 创建目录结构
        fs::create_dir_all(&task_path).map_err(|e| format!("Failed to create task directory: {}", e))?;
        fs::create_dir_all(task_path.join("inputs")).map_err(|e| e.to_string())?;
        fs::create_dir_all(task_path.join("outputs")).map_err(|e| e.to_string())?;

        Ok(id)
    }
}