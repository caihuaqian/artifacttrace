//! File History Realtime Types — 实时处理所需的数据结构
//!
//! 类型定义放在 core 中，实际处理逻辑在 executor crate 中。

use super::FileOperation;

/// 一次 agentic loop 迭代中待总结的文件操作
#[derive(Debug, Clone)]
pub struct PendingSummary {
    /// 本轮涉及的文件操作
    pub file_ops: Vec<FileOp>,
    /// 该轮 model 输出的附带文本（tool_calls 时的 content 字段）
    pub model_text_with_tools: Option<String>,
}

/// 单个文件操作
#[derive(Debug, Clone)]
pub struct FileOp {
    /// 文件路径
    pub file_path: String,
    /// 操作类型
    pub operation: FileOperation,
    /// 工具名称
    pub tool_name: String,
    /// 操作时文件的 mtime（毫秒时间戳）
    pub file_mtime: Option<i64>,
}
