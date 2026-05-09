//! History Manager - 管理任务的历史消息状态
//!
//! 负责：
//! - History Summary (Layer 2) 管理
//! - Recent History (Layer 3) 加载
//! - Compact 操作
//! - Token 估算
//!
//! 持久化目录: tasks/{task_id}/.at/history/

mod compact;
mod estimate;
mod loader;
mod parser;
mod types;

pub use compact::*;
pub use estimate::*;
pub use loader::{load_history_messages, load_agent_history_messages};
pub use types::*;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::RwLock;

/// 任务历史状态（内存缓存）
#[derive(Debug, Clone)]
pub struct TaskHistoryState {
    /// Task ID
    pub task_id: String,
    /// History Summary 内容
    pub summary: Option<String>,
    /// 最后一个被 compact 的 run_id
    pub last_compacted_run_id: Option<String>,
    /// 保留的最近消息数量
    pub keep_recent_count: usize,
    /// 最后更新时间
    pub last_updated: std::time::Instant,
}

impl Default for TaskHistoryState {
    fn default() -> Self {
        Self {
            task_id: String::new(),
            summary: None,
            last_compacted_run_id: None,
            keep_recent_count: 5,
            last_updated: std::time::Instant::now(),
        }
    }
}

/// History Manager - 全局单例
pub struct HistoryManager {
    /// workspace 根目录
    workspace_root: PathBuf,
    /// 任务历史状态缓存: task_id -> TaskHistoryState
    task_states: RwLock<HashMap<String, TaskHistoryState>>,
}

impl HistoryManager {
    pub fn new(workspace_root: PathBuf) -> Self {
        Self {
            workspace_root,
            task_states: RwLock::new(HashMap::new()),
        }
    }

    /// 获取任务的历史目录路径
    fn get_history_dir(&self, task_id: &str) -> PathBuf {
        self.workspace_root
            .join("tasks")
            .join(task_id)
            .join(".at")
            .join("history")
    }

    /// 获取 History Summary（带缓存）
    pub async fn get_summary(&self, task_id: &str) -> Option<String> {
        // 1. 检查缓存
        {
            let states = self.task_states.read().await;
            if let Some(state) = states.get(task_id) {
                // 缓存有效期内（60秒）直接返回
                if state.last_updated.elapsed().as_secs() < 60 {
                    return state.summary.clone();
                }
            }
        }

        // 2. 从文件加载
        let state = self.load_state_from_file(task_id).await;

        // 3. 更新缓存
        {
            let mut states = self.task_states.write().await;
            states.insert(task_id.to_string(), state.clone());
        }

        state.summary
    }

    /// 获取完整的历史状态
    pub async fn get_state(&self, task_id: &str) -> TaskHistoryState {
        // 先尝试从缓存获取
        {
            let states = self.task_states.read().await;
            if let Some(state) = states.get(task_id) {
                if state.last_updated.elapsed().as_secs() < 60 {
                    return state.clone();
                }
            }
        }

        // 从文件加载
        let state = self.load_state_from_file(task_id).await;

        // 更新缓存
        {
            let mut states = self.task_states.write().await;
            states.insert(task_id.to_string(), state.clone());
        }

        state
    }

    /// 使缓存失效（发送消息后调用）
    pub async fn invalidate_cache(&self, task_id: &str) {
        let mut states = self.task_states.write().await;
        states.remove(task_id);
    }

    /// 从文件加载状态
    async fn load_state_from_file(&self, task_id: &str) -> TaskHistoryState {
        let history_dir = self.get_history_dir(task_id);

        if !history_dir.exists() {
            return TaskHistoryState {
                task_id: task_id.to_string(),
                summary: None,
                last_compacted_run_id: None,
                keep_recent_count: 5,
                last_updated: std::time::Instant::now(),
            };
        }

        // 加载最新的 summary 文件
        let latest_summary = self.load_latest_summary(&history_dir).await;

        match latest_summary {
            Some(summary) => TaskHistoryState {
                task_id: task_id.to_string(),
                summary: Some(summary.summary.clone()),
                last_compacted_run_id: Some(summary.compact_range.last_run_id.clone()),
                keep_recent_count: 5,
                last_updated: std::time::Instant::now(),
            },
            None => TaskHistoryState {
                task_id: task_id.to_string(),
                summary: None,
                last_compacted_run_id: None,
                keep_recent_count: 5,
                last_updated: std::time::Instant::now(),
            },
        }
    }

    /// 加载最新的 summary 文件
    async fn load_latest_summary(&self, history_dir: &PathBuf) -> Option<HistorySummary> {
        let mut files: Vec<String> = std::fs::read_dir(history_dir)
            .ok()?
            .filter_map(|e| e.ok())
            .filter(|e| {
                let name = e.file_name().to_string_lossy().to_string();
                name.starts_with("hs_") && name.ends_with(".json")
            })
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();

        if files.is_empty() {
            return None;
        }

        // 按文件名排序（时间戳在文件名中）
        files.sort();
        files.reverse(); // 最新的在前

        let latest_file = history_dir.join(&files[0]);
        let content = std::fs::read_to_string(&latest_file).ok()?;
        serde_json::from_str(&content).ok()
    }

    /// 执行 Compact
    pub async fn compact(
        &self,
        task_id: &str,
        agent_id: Option<&str>,
        keep_recent: usize,
    ) -> Result<CompactResult, String> {
        // 调用 compact 模块的实现
        compact::compact_history(self, task_id, agent_id, keep_recent).await
    }

    /// 检查是否有足够的 run 可以 compact
    /// 返回可 compact 的 run 数量
    pub fn check_can_compact(&self, task_id: &str, keep_recent: usize) -> usize {
        compact::get_runs_to_compact_count(self, task_id, keep_recent)
    }

    /// 获取精确的 History token 统计
    pub async fn get_history_stats(&self, task_id: &str) -> HistoryStats {
        estimate::get_history_stats(self, task_id).await
    }

    /// 估算完整输入 token（包含 context）
    pub async fn estimate_total_tokens(
        &self,
        task_id: &str,
        agent_id: &str,
        user_input: Option<&str>,
        focused_file: Option<&str>,
        selection: Option<&str>,
    ) -> TokenEstimate {
        estimate::estimate_total_tokens(self, task_id, agent_id, user_input, focused_file, selection).await
    }

    /// 加载最近对话的文本形式（用于外部智能体 input 目录）
    ///
    /// # Arguments
    /// * `task_id` - Task ID
    /// * `agent_id` - Agent ID（用于过滤）
    /// * `max_runs` - 最大加载 run 数量
    ///
    /// Returns: 格式化的对话文本，每个消息用 `<message role="xxx">` 包裹
    pub async fn load_recent_messages_text(
        &self,
        task_id: &str,
        agent_id: &str,
        max_runs: usize,
    ) -> Option<String> {
        let at_run_dir = self.workspace_root
            .join("tasks")
            .join(task_id)
            .join(".at")
            .join("run");

        // 加载消息（workgroup 模式，不过滤 agent）
        let messages = load_history_messages(
            &at_run_dir,
            task_id,
            agent_id,
            max_runs,
            false,  // workgroup 模式
            None,   // 不限制 after_run_id
        );

        if messages.is_empty() {
            return None;
        }

        // 转换为文本格式
        let mut text = String::new();
        for msg in messages {
            let role = msg.role.as_str();
            if let Some(content) = &msg.content {
                text.push_str(&format!("<message role=\"{}\">\n{}\n</message>\n", role, content));
            }
        }

        Some(text)
    }
}

/// 全局单例
static HISTORY_MANAGER: std::sync::OnceLock<Arc<HistoryManager>> = std::sync::OnceLock::new();

pub fn init_history_manager(workspace_root: PathBuf) {
    let _ = HISTORY_MANAGER.get_or_init(|| Arc::new(HistoryManager::new(workspace_root)));
}

pub fn get_history_manager() -> Arc<HistoryManager> {
    HISTORY_MANAGER.get_or_init(|| Arc::new(HistoryManager::new(PathBuf::new()))).clone()
}