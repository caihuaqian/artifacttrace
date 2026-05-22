//! Context Injection Plan - 上下文注入计划
//!
//! 用户调用智能体时，框架生成的上下文注入计划，包含：
//! - taskItems: 从 TASK.md、技能等任务级上下文提取的文件
//! - workingItems: 从当前工作集提取的文件
//! - manualItems: 用户手动添加的文件
//! - removedItems: 用户手动移除的文件路径列表
//!
//! InjectMode 枚举：
//! - full: 注入全文（inline / upload / path_only）
//! - excerpt: 注入片段（head_tail / selected_window）
//! - none: 不注入

use serde::{Deserialize, Serialize};

/// 上下文注入计划
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct InjectionPlan {
    /// 任务级上下文项（TASK.md, skills 等）
    #[serde(default)]
    pub task_items: Vec<InjectionItem>,

    /// 工作集项（打开的文件、相关文件）
    #[serde(default)]
    pub working_items: Vec<InjectionItem>,

    /// 用户手动添加项
    #[serde(default)]
    pub manual_items: Vec<InjectionItem>,

    /// 用户移除的文件路径列表
    #[serde(default)]
    pub removed_items: Vec<String>,

    /// 被排除的敏感文件
    #[serde(default)]
    pub excluded_items: Vec<ExcludedItem>,

    /// 总估算 token 数
    #[serde(default)]
    pub total_estimated_tokens: u64,

    /// 摘要文本（如 "约 2.2K tokens"）
    #[serde(default)]
    pub summary: String,
}

/// 单个注入项
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InjectionItem {
    /// 文件路径（相对于 task 目录）
    pub path: String,

    /// 注入模式: full | excerpt | none
    #[serde(default = "default_inject_mode")]
    pub inject_mode: InjectMode,

    /// 原因说明（如 "当前文件", "相关文件", "手动添加"）
    #[serde(default)]
    pub reason: String,

    /// 估算 token 数
    #[serde(default)]
    pub estimated_tokens: u64,

    /// 片段策略（仅 excerpt 时有效）
    #[serde(default)]
    pub excerpt_strategy: Option<ExcerptStrategy>,

    /// 相关性评分（用于排序，分数越高越相关）
    /// 评分规则：
    /// - Currently focused (last_activated_at == 0): +5
    /// - Focus time > 5s: +2
    /// - Recently activated (< 60s): +1
    /// - Was edited: +3
    #[serde(default)]
    pub score: u32,
}

fn default_inject_mode() -> InjectMode {
    InjectMode::Full
}

/// 注入模式
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InjectMode {
    /// 注入全文
    Full,

    /// 注入片段
    Excerpt,

    /// 不注入
    None,
}

impl Default for InjectMode {
    fn default() -> Self {
        Self::Full
    }
}

impl std::fmt::Display for InjectMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            InjectMode::Full => write!(f, "full"),
            InjectMode::Excerpt => write!(f, "excerpt"),
            InjectMode::None => write!(f, "none"),
        }
    }
}

/// 片段策略
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExcerptStrategy {
    /// 取头尾
    HeadTail,

    /// 选中窗口（基于 cursor 位置）
    SelectedWindow,
}

impl Default for ExcerptStrategy {
    fn default() -> Self {
        Self::HeadTail
    }
}

/// 被排除的文件
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExcludedItem {
    /// 文件路径
    pub path: String,

    /// 排除原因（如 "敏感文件规则", ".env 匹配"）
    pub reason: String,
}

// ============================================================================
// Helper functions
// ============================================================================

impl InjectionPlan {
    /// 创建空的 InjectionPlan
    pub fn empty() -> Self {
        Self::default()
    }

    /// 计算总 token 数并生成摘要
    pub fn calculate_summary(&mut self) {
        self.total_estimated_tokens = self.task_items.iter()
            .chain(self.working_items.iter())
            .chain(self.manual_items.iter())
            .filter(|item| item.inject_mode != InjectMode::None)
            .map(|item| item.estimated_tokens)
            .sum();

        self.summary = Self::format_token_summary(self.total_estimated_tokens);
    }

    /// 格式化 token 数为摘要文本
    pub fn format_token_summary(tokens: u64) -> String {
        if tokens < 1000 {
            format!("{} tokens", tokens)
        } else if tokens < 10000 {
            format!("约 {:.1}K tokens", tokens as f64 / 1000.0)
        } else {
            format!("约 {:.0}K tokens", tokens as f64 / 1000.0)
        }
    }

    /// 获取所有要注入的文件路径（排除 none 模式）
    pub fn get_injectable_paths(&self) -> Vec<String> {
        self.task_items.iter()
            .chain(self.working_items.iter())
            .chain(self.manual_items.iter())
            .filter(|item| item.inject_mode != InjectMode::None)
            .map(|item| item.path.clone())
            .collect()
    }

    /// 检查文件是否在 removed_items 中
    pub fn is_removed(&self, path: &str) -> bool {
        self.removed_items.contains(&path.to_string())
    }

    /// 移除一个文件
    pub fn remove_file(&mut self, path: &str) {
        // 添加到 removed_items
        if !self.removed_items.contains(&path.to_string()) {
            self.removed_items.push(path.to_string());
        }

        // 从各列表中移除
        self.task_items.retain(|item| item.path != path);
        self.working_items.retain(|item| item.path != path);
        self.manual_items.retain(|item| item.path != path);

        // 重新计算摘要
        self.calculate_summary();
    }

    /// 撤销移除一个文件
    pub fn undo_remove(&mut self, path: &str) {
        self.removed_items.retain(|p| p != path);
    }

    /// 手动添加一个文件
    pub fn add_manual_file(&mut self, path: &str, estimated_tokens: u64) {
        // 检查是否已存在
        if self.task_items.iter().any(|i| i.path == path)
            || self.working_items.iter().any(|i| i.path == path)
            || self.manual_items.iter().any(|i| i.path == path)
        {
            return;
        }

        // 从 removed_items 中移除（如果存在）
        self.removed_items.retain(|p| p != path);

        // 添加到 manual_items
        self.manual_items.push(InjectionItem {
            path: path.to_string(),
            inject_mode: InjectMode::Full,
            reason: "手动添加".to_string(),
            estimated_tokens,
            excerpt_strategy: None,
            score: 10,  // 手动添加最高优先级
        });

        // 重新计算摘要
        self.calculate_summary();
    }

    /// 批量注入文件（来自 call_agent 的 injected_files）
    ///
    /// 这些文件会被添加到 working_items，标记为 "call_agent注入"
    /// score = 8（高优先级，仅次于手动添加和当前焦点文件）
    pub fn add_injected_files(&mut self, files: &[String], task_dir: &std::path::Path) {
        for path in files {
            // 检查是否已存在（避免重复）
            if self.task_items.iter().any(|i| &i.path == path)
                || self.working_items.iter().any(|i| &i.path == path)
                || self.manual_items.iter().any(|i| &i.path == path)
            {
                continue;
            }

            // 从 removed_items 中移除（如果存在）
            self.removed_items.retain(|p| p != path);

            // 估算 token 数（读取文件内容）
            let full_path = task_dir.join(path);
            let estimated_tokens = if full_path.exists() {
                std::fs::read_to_string(&full_path)
                    .map(|content| (content.len() / 4) as u64)
                    .unwrap_or(0)
            } else {
                // 文件不存在，估算为 0（实际注入时会跳过）
                0
            };

            // 添加到 working_items
            self.working_items.push(InjectionItem {
                path: path.clone(),
                inject_mode: InjectMode::Full,
                reason: "call_agent注入".to_string(),
                estimated_tokens,
                excerpt_strategy: None,
                score: 8,  // 高优先级，仅次于手动添加(10)和当前焦点(5)
            });
        }

        // 重新计算摘要
        self.calculate_summary();
    }
}

impl InjectionItem {
    /// 创建新的注入项
    pub fn new(path: String, inject_mode: InjectMode, reason: String, estimated_tokens: u64, score: u32) -> Self {
        Self {
            path,
            inject_mode,
            reason,
            estimated_tokens,
            excerpt_strategy: None,
            score,
        }
    }

    /// 创建全文注入项
    pub fn full(path: String, reason: String, estimated_tokens: u64, score: u32) -> Self {
        Self::new(path, InjectMode::Full, reason, estimated_tokens, score)
    }

    /// 创建片段注入项
    pub fn excerpt(path: String, reason: String, estimated_tokens: u64, strategy: ExcerptStrategy, score: u32) -> Self {
        Self {
            path,
            inject_mode: InjectMode::Excerpt,
            reason,
            estimated_tokens,
            excerpt_strategy: Some(strategy),
            score,
        }
    }
}