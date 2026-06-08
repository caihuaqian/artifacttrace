//! Qwen 页面原始数据结构。
//!
//! 这些类型只代表从网页 DOM 中提取出来的临时数据。
//! 真正给记忆系统使用的稳定结构是 `ExternalConversation`。

use serde::Deserialize;

/// Qwen 页面登录态探测结果。
#[derive(Debug, Deserialize)]
pub struct QwenLoginState {
    /// 当前页面 URL。
    pub url: String,

    /// 是否存在聊天输入框。
    pub has_chat_input: bool,

    /// 是否判断为需要登录。
    pub login_required: bool,
}

/// 左侧历史列表当前可见状态。
#[derive(Debug, Clone, Deserialize)]
pub struct QwenHistorySnapshot {
    /// 当前可见的候选会话数量。
    pub item_count: usize,
}

/// 左侧历史列表滚动结果。
#[derive(Debug, Deserialize)]
pub struct QwenScrollResult {
    /// 是否找到了可滚动容器。
    pub ok: bool,

    /// 是否实际发生了滚动。
    pub moved: bool,

    /// 是否已经滚动到底。
    pub at_bottom: bool,

    /// 错误信息。
    pub error: Option<String>,
}

/// 单个 Qwen 对话页面解析结果。
#[derive(Debug, Deserialize)]
pub struct QwenConversationPage {
    /// Qwen URL 中的 conversation id。
    pub conversation_id: String,

    /// 页面标题或侧边栏标题。
    pub title: Option<String>,

    /// 页面里解析出的对话轮次。
    #[serde(default)]
    pub rounds: Vec<QwenRound>,
}

/// Qwen 页面中的一轮对话。
#[derive(Debug, Deserialize)]
pub struct QwenRound {
    /// 用户消息文本。
    pub user: Option<String>,

    /// 助手回复文本。
    pub assistant: Option<String>,
}
