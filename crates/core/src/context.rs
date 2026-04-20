//! Run context types for cross-crate sharing
//!
//! These types are used by both the API layer (for WebSocket messages)
//! and the executor layer (for tool execution context).

use serde::{Deserialize, Serialize};

/// UI 上下文信息 - 用于注入用户的注意力焦点和 Task Context
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct RunStartContext {
    /// 选中的文本
    #[serde(default)]
    pub selection: Option<TextSelection>,

    /// 展开的目录列表（用于 Layer 4: 查找 subdir TASK.md）
    #[serde(default)]
    pub expanded_dirs: Vec<String>,

    /// 标签页注意力信息（用于 Layer 6: Working Set）
    /// focused_file 通过 tab_attention.tabs 中 last_activated_at=0 的推断
    #[serde(default)]
    pub tab_attention: Option<TabAttentionContext>,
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

/// 标签页注意力信息
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct TabAttentionContext {
    /// 标签页列表
    #[serde(default)]
    pub tabs: Vec<TabInfo>,
}

/// 单个标签页信息
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct TabInfo {
    /// 文件路径（相对于 task 目录）
    pub path: String,
    /// 累计聚焦时间（毫秒）
    pub focus_time_ms: u64,
    /// 最后激活时间（秒之前）
    pub last_activated_at: u64,
    /// 是否被编辑过
    #[serde(default)]
    pub was_edited: bool,
}

impl RunStartContext {
    /// 获取选中文本
    pub fn selection(&self) -> Option<&TextSelection> {
        self.selection.as_ref()
    }

    /// 获取展开的目录列表
    pub fn expanded_dirs(&self) -> &[String] {
        &self.expanded_dirs
    }

    /// 获取标签页注意力信息
    pub fn tab_attention(&self) -> Option<&TabAttentionContext> {
        self.tab_attention.as_ref()
    }

    /// 从 tab_attention 推断 focused_file（last_activated_at=0 的 tab）
    pub fn infer_focused_file(&self) -> Option<&str> {
        self.tab_attention.as_ref().and_then(|ta| {
            ta.tabs.iter()
                .find(|t| t.last_activated_at == 0)
                .map(|t| t.path.as_str())
        })
    }
}