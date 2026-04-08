//! Task Status - 任务标注状态存储
//!
//! 使用 JSONL 文件存储用户标注的任务完成状态
//! 文件路径: workspace/.at/task_status.jsonl

use std::path::PathBuf;
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// 任务标注状态
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum MarkedStatus {
    #[serde(rename = "completed")]
    Completed,
    #[serde(rename = "in_progress")]
    InProgress,
}

/// 任务标注记录
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskStatusRecord {
    /// 任务 ID
    pub task_id: String,
    /// 标注状态
    pub status: MarkedStatus,
    /// 标注时间 (ISO 8601)
    pub marked_at: String,
}

/// 任务状态管理器
pub struct TaskStatusManager {
    /// JSONL 文件路径
    file_path: PathBuf,
}

impl TaskStatusManager {
    /// 创建管理器
    pub fn new(workspace_root: &PathBuf) -> Self {
        let at_dir = workspace_root.join(".at");
        // 确保 .at 目录存在
        if !at_dir.exists() {
            std::fs::create_dir_all(&at_dir).ok();
        }
        let file_path = at_dir.join("task_status.jsonl");
        Self { file_path }
    }

    /// 获取所有任务的标注状态
    /// 返回 Map<task_id, MarkedStatus>，每个 task_id 只保留最新状态
    pub fn get_all_statuses(&self) -> HashMap<String, MarkedStatus> {
        let mut statuses: HashMap<String, (MarkedStatus, String)> = HashMap::new();

        if !self.file_path.exists() {
            return HashMap::new();
        }

        if let Ok(file) = File::open(&self.file_path) {
            let reader = BufReader::new(file);
            for line in reader.lines() {
                if let Ok(line) = line {
                    if line.trim().is_empty() {
                        continue;
                    }
                    if let Ok(record) = serde_json::from_str::<TaskStatusRecord>(&line) {
                        // 比较时间，保留最新的
                        let existing = statuses.get(&record.task_id);
                        if existing.is_none() || existing.unwrap().1 < record.marked_at {
                            statuses.insert(record.task_id, (record.status.clone(), record.marked_at.clone()));
                        }
                    }
                }
            }
        }

        // 只返回状态，不需要时间
        statuses.into_iter().map(|(k, (v, _))| (k, v)).collect()
    }

    /// 标注任务状态
    pub fn mark_status(&self, task_id: &str, status: MarkedStatus) -> Result<TaskStatusRecord, String> {
        let marked_at = chrono::Utc::now().to_rfc3339();
        let record = TaskStatusRecord {
            task_id: task_id.to_string(),
            status,
            marked_at: marked_at.clone(),
        };

        // 追加写入 JSONL 文件
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.file_path)
            .map_err(|e| format!("Failed to open task_status.jsonl: {}", e))?;

        let json_line = serde_json::to_string(&record)
            .map_err(|e| format!("Failed to serialize record: {}", e))?;

        writeln!(file, "{}", json_line)
            .map_err(|e| format!("Failed to write record: {}", e))?;

        Ok(record)
    }

    /// 清除任务标注状态（写入 null 状态的记录，表示取消标注）
    pub fn clear_status(&self, task_id: &str) -> Result<(), String> {
        // 写入一条特殊记录，表示清除状态
        // 前端读取时会忽略这条记录，但保留时间戳用于去重
        let marked_at = chrono::Utc::now().to_rfc3339();

        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.file_path)
            .map_err(|e| format!("Failed to open task_status.jsonl: {}", e))?;

        // 写入清除标记（使用特殊的 "clear" 状态）
        writeln!(file, "{}", serde_json::json!({
            "task_id": task_id,
            "status": null,
            "marked_at": marked_at,
            "cleared": true
        }))
            .map_err(|e| format!("Failed to write clear record: {}", e))?;

        Ok(())
    }
}

/// 全局 TaskStatusManager 实例
static TASK_STATUS_MANAGER: std::sync::OnceLock<TaskStatusManager> = std::sync::OnceLock::new();

/// 获取或创建 TaskStatusManager
pub fn get_task_status_manager(workspace_root: &PathBuf) -> &'static TaskStatusManager {
    TASK_STATUS_MANAGER.get_or_init(|| TaskStatusManager::new(workspace_root))
}