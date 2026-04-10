//! File History — 文件读写历史记录模块
//!
//! 以 Agent 为单位记录文件操作历史：
//! - 每次 Agent 读/写文件后，由小模型后台总结，存入 per-file JSONL
//! - 下次 read_file 时先返回 history，Agent 决定是否需要全量读取
//! - Agent 交接（delegate）时注入父 Agent 的 file history

pub mod storage;
pub mod classifier;
pub mod prompts;
pub mod realtime;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// 文件操作类型
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileOperation {
    Read,
    Write,
    Modify,
    Delete,
}

impl FileOperation {
    pub fn display_name(&self) -> &str {
        match self {
            Self::Read => "read",
            Self::Write => "write",
            Self::Modify => "modify",
            Self::Delete => "delete",
        }
    }
}

/// 单条文件历史记录
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileHistoryEntry {
    /// 产生该记录的 Run ID
    pub run_id: String,
    /// 操作文件的 Agent ID
    pub agent_id: String,
    /// 记录创建时间
    pub timestamp: DateTime<Utc>,
    /// 文件路径（相对于 workspace）
    pub file_path: String,
    /// 操作类型
    pub operation: FileOperation,
    /// 小模型生成的总结（Agent 从文件中获得了什么信息 / 做了什么修改）
    pub summary: String,
    /// 是否仍然有效（消费时由 classifier 按需标记）
    pub valid: bool,
    /// 生成总结时使用的模型
    pub model_used: String,
    /// 操作时文件的 mtime（毫秒时间戳），用于检测外部修改
    pub file_mtime: Option<i64>,
}
