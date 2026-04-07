//! Type definitions for HistoryManager.

use serde::{Deserialize, Serialize};

/// History Summary 文件结构
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistorySummary {
    /// 格式版本号
    pub version: u32,

    /// 文件 ID（不含扩展名）
    pub id: String,

    /// 创建时间 (ISO 8601)
    pub created_at: String,

    /// Compact 的 run 范围
    pub compact_range: CompactRange,

    /// 上一个 summary 的 ID（首次为 null）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub previous_summary_id: Option<String>,

    /// 摘要内容（Markdown 格式）
    pub summary: String,

    /// Token 信息
    pub tokens: TokenInfo,

    /// 元数据
    pub metadata: SummaryMetadata,
}

/// Compact 的 run 范围
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompactRange {
    /// 最后一个被 compact 的 run（用于下次增量 compact 的起点）
    pub last_run_id: String,

    /// 被 compact 的 run 数量
    pub run_count: usize,
}

/// Token 信息
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenInfo {
    /// 原始消息的 token 数
    pub original_messages: usize,

    /// 摘要的 token 数
    pub summary: usize,

    /// 节省的 token 数
    pub saved: usize,
}

/// Summary 元数据
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SummaryMetadata {
    /// 生成摘要使用的模型
    pub model_used: String,

    /// 生成耗时（毫秒）
    pub generation_duration_ms: u64,
}

/// Compact 操作结果
#[derive(Debug, Clone, Serialize)]
pub struct CompactResult {
    /// 新生成的 summary ID
    pub summary_id: String,

    /// 被 compact 的 run 数量
    pub compacted_runs: usize,

    /// 原始消息的 token 数
    pub original_tokens: usize,

    /// 摘要的 token 数
    pub summary_tokens: usize,

    /// 节省的 token 数
    pub saved_tokens: usize,
}

/// Token 估算结果（完整估算，包含 context）
#[derive(Debug, Clone, Serialize)]
pub struct TokenEstimate {
    /// System Prompt token 数（不含 history）
    pub system_prompt_tokens: usize,

    /// History Summary token 数
    pub history_summary_tokens: usize,

    /// 历史消息 token 数
    pub history_messages_tokens: usize,

    /// 用户输入 token 数
    pub user_input_tokens: usize,

    /// Context token 数（focused file + selection）
    pub context_tokens: usize,

    /// 总 token 数
    pub total_tokens: usize,

    /// 是否有 Compact Summary
    pub has_summary: bool,

    /// 最近消息数量
    pub recent_messages_count: usize,
}

/// History token 统计（精确值，不含估算）
#[derive(Debug, Clone, Serialize)]
pub struct HistoryStats {
    /// History Summary token 数（精确）
    pub history_summary_tokens: usize,

    /// 历史消息 token 数（精确）
    pub history_messages_tokens: usize,

    /// 是否有 Compact Summary
    pub has_summary: bool,

    /// 最近消息数量
    pub recent_messages_count: usize,
}

use std::path::PathBuf;

/// Run 信息（用于 Compact 模块）
#[derive(Debug, Clone)]
pub struct RunInfo {
    /// Run ID
    pub run_id: String,
    /// Run 目录路径
    pub run_dir: PathBuf,
    /// 创建时间
    pub created_at: Option<std::time::SystemTime>,
}