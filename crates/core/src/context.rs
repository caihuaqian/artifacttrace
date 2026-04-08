//! Run context types for cross-crate sharing
//!
//! These types are used by both the API layer (for WebSocket messages)
//! and the executor layer (for tool execution context).

use serde::{Deserialize, Serialize};

/// UI 上下文信息 - 用于注入用户的注意力焦点
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct RunStartContext {
    /// 当前聚焦的文件（相对于 task 目录）
    #[serde(default)]
    pub focused_file: Option<String>,

    /// 选中的文本
    #[serde(default)]
    pub selection: Option<TextSelection>,
}

/// 选中的文本信息
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct TextSelection {
    /// 选中的文本内容
    pub text: String,
    /// 起始行号（1-based）
    pub start_line: u32,
    /// 结束行号（1-based）
    pub end_line: u32,
    /// 选中文本在文件中的字节偏移量（从文件开头算起，UTF-8）
    #[serde(default)]
    pub byte_offset: u64,
    /// 选中文本的字节长度（UTF-8）
    #[serde(default)]
    pub byte_count: u64,
}