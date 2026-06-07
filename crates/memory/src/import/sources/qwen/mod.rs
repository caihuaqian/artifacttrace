//! Qwen source adapter - 从千问网页导入历史对话。
//!
//! 这一层只负责 Qwen 这个外部来源：
//! 1. 通过 Playwright CLI 连接 ArtifactTrace 管理的 Chrome
//! 2. 打开 Qwen 页面并判断登录态
//! 3. 点击左侧历史列表中的对话条目，逐个读取消息
//! 4. 把 Qwen 页面结构转换成统一的 `ExternalConversation`
//!
//! 注意：导入器是只读的。它不会发送消息、不会创建新对话、不会写 trace。

mod page_scripts;
mod playwright_cli;
mod types;

use std::collections::HashSet;
use std::sync::Mutex;

use chrono::Utc;

use super::super::types::{
    ExternalConversation, ExternalConversationRound, ExternalMessage, ExternalMessageRole,
    MemoryImportError, QWEN_SOURCE_TYPE,
};
use playwright_cli::PlaywrightCli;
use types::{QwenConversationPage, QwenRound};

/// Qwen 聊天首页。
const QWEN_CHAT_HOME: &str = "https://www.qianwen.com/chat";

/// 单次滚动后等待历史列表重新渲染的时间。
const HISTORY_SCROLL_WAIT_MS: u64 = 1200;

/// 点击一条历史对话后等待页面消息加载的时间。
const CONVERSATION_EXTRACT_RETRY_DELAY_MS: u64 = 800;

/// 点击一条历史对话后最多尝试提取消息的次数。
const CONVERSATION_EXTRACT_MAX_ATTEMPTS: usize = 8;

/// 连续多次尝试加载更多都没有得到新会话时停止，避免虚拟列表异常导致死循环。
const MAX_BOTTOM_ATTEMPTS: usize = 2;
const MAX_STALLED_ATTEMPTS: usize = 5;

/// 提取失败后的额外等待时间。
const EXTRACT_RETRY_EXTRA_WAIT_MS: u64 = 1000;

/// 单个 Qwen batch 的采集结果。
pub struct QwenBatchCollectResult {
    pub conversations: Vec<ExternalConversation>,
    pub source_exhausted: bool,
    pub stop_reason: Option<String>,
}

/// Qwen 批次抓取器。
///
/// 它持有同一个 playwright session，使左侧历史列表的滚动位置可以跨 batch 保留。
pub struct QwenCollector {
    cli: PlaywrightCli,
    next_visible_index: Mutex<usize>,
}

impl QwenCollector {
    pub fn from_env() -> Self {
        Self {
            cli: PlaywrightCli::from_env(),
            next_visible_index: Mutex::new(0),
        }
    }

    /// 初始化 Qwen 页面和登录态。
    pub async fn start(&self) -> Result<(), MemoryImportError> {
        self.cli.ensure_cdp_available().await?;
        self.cli.attach().await?;
        self.cli.goto(QWEN_CHAT_HOME).await?;
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;

        let login_state = self
            .cli
            .eval_json::<types::QwenLoginState>(page_scripts::CHECK_LOGIN_STATE)
            .await?;
        tracing::info!(
            "Qwen login state: url={}, has_chat_input={}, login_required={}",
            login_state.url,
            login_state.has_chat_input,
            login_state.login_required
        );

        if login_state.login_required {
            return Err(MemoryImportError::SourceLoginRequired {
                source_type: QWEN_SOURCE_TYPE.to_string(),
            });
        }

        Ok(())
    }

    /// 从当前滚动位置开始抓取下一批 Qwen 历史会话。
    pub async fn collect_next_batch(
        &self,
        import_run_id: &str,
        collected_at: chrono::DateTime<Utc>,
        batch_size: usize,
        seen_conversation_ids: &mut HashSet<String>,
    ) -> Result<QwenBatchCollectResult, MemoryImportError> {
        let timestamp_ms = collected_at.timestamp_millis();
        let mut conversations = Vec::new();
        let mut bottom_attempts: usize = 0;
        let mut stalled_attempts: usize = 0;
        let mut stop_reason = None;
        let mut last_scroll_moved = true;

        while conversations.len() < batch_size {
            let snapshot = self
                .cli
                .eval_json::<types::QwenHistorySnapshot>(page_scripts::INSPECT_HISTORY_LIST)
                .await?;

            if snapshot.item_count == 0 {
                tracing::info!("Qwen import found no visible history items");
                stalled_attempts += 1;
                if stalled_attempts >= MAX_STALLED_ATTEMPTS {
                    stop_reason = Some("empty_visible_candidates".to_string());
                    break;
                }

                if !self.scroll_to_next_visible_page().await? {
                    bottom_attempts += 1;
                    if bottom_attempts >= MAX_BOTTOM_ATTEMPTS {
                        stop_reason = Some("reached_bottom".to_string());
                        break;
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(HISTORY_SCROLL_WAIT_MS))
                        .await;
                }

                continue;
            }

            let start_index = self.next_visible_index();
            if start_index >= snapshot.item_count {
                if !self.scroll_to_next_visible_page().await? {
                    bottom_attempts += 1;
                    if bottom_attempts >= MAX_BOTTOM_ATTEMPTS {
                        stop_reason = Some("reached_bottom".to_string());
                        break;
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(HISTORY_SCROLL_WAIT_MS))
                        .await;
                }
                continue;
            }

            tracing::info!(
                "Found {} visible Qwen history candidates, start_index={}",
                snapshot.item_count,
                start_index
            );
            let mut added_from_visible_items = 0;

            for index in start_index..snapshot.item_count {
                if conversations.len() >= batch_size {
                    break;
                }

                tracing::info!("Clicking Qwen conversation candidate: index={}", index);
                self.set_next_visible_index(index + 1);

                let title = match self.cli.click_history_item(index).await {
                    Ok(title) => title,
                    Err(err) => {
                        tracing::warn!("Failed to click Qwen history candidate {}: {}", index, err);
                        continue;
                    }
                };

                let extract_result = self.wait_and_extract_conversation().await;

                let page = match extract_result {
                    Ok(Some(page)) => Some(page),
                    Ok(None) => {
                        tracing::warn!(
                            "Qwen history candidate {} extraction returned no messages, retrying after {}ms",
                            index,
                            EXTRACT_RETRY_EXTRA_WAIT_MS
                        );
                        tokio::time::sleep(std::time::Duration::from_millis(
                            EXTRACT_RETRY_EXTRA_WAIT_MS,
                        ))
                        .await;
                        self.wait_and_extract_conversation().await.ok().flatten()
                    }
                    Err(e) => {
                        tracing::warn!("Failed to extract conversation at index {}: {}", index, e);
                        None
                    }
                };

                if let Some(page) = page {
                    tracing::info!(
                        "Extracted conversation: id={}, title={:?}, rounds={}",
                        page.conversation_id,
                        page.title,
                        page.rounds.len(),
                    );

                    if let Some(conversation) =
                        normalize_conversation(import_run_id, &title, page, timestamp_ms)
                    {
                        if seen_conversation_ids.insert(conversation.conversation_id.clone()) {
                            added_from_visible_items += 1;
                            conversations.push(conversation);
                        } else {
                            tracing::info!(
                                "Skip duplicated Qwen conversation in current import run: {}",
                                conversation.conversation_id
                            );
                        }
                    }
                }
            }

            if conversations.len() >= batch_size {
                return Ok(QwenBatchCollectResult {
                    conversations,
                    source_exhausted: false,
                    stop_reason: None,
                });
            }

            if added_from_visible_items > 0 {
                bottom_attempts = 0;
                stalled_attempts = 0;
            } else if !last_scroll_moved {
                bottom_attempts += 1;
                if bottom_attempts >= MAX_BOTTOM_ATTEMPTS {
                    stop_reason = Some("reached_bottom".to_string());
                    break;
                }
            } else {
                stalled_attempts += 1;
                if stalled_attempts >= MAX_STALLED_ATTEMPTS {
                    stop_reason = Some("history_load_stalled".to_string());
                    break;
                }
            }

            let scroll_ok = self.scroll_to_next_visible_page().await?;
            if scroll_ok {
                last_scroll_moved = true;
            } else {
                last_scroll_moved = false;
                bottom_attempts += 1;
                if bottom_attempts >= MAX_BOTTOM_ATTEMPTS {
                    stop_reason = Some("reached_bottom".to_string());
                    break;
                }

                let wait_ms = if stalled_attempts >= 2 {
                    HISTORY_SCROLL_WAIT_MS * 2
                } else {
                    HISTORY_SCROLL_WAIT_MS
                };
                tokio::time::sleep(std::time::Duration::from_millis(wait_ms)).await;
            }
        }

        Ok(QwenBatchCollectResult {
            conversations,
            source_exhausted: true,
            stop_reason: stop_reason.or_else(|| Some("source_exhausted".to_string())),
        })
    }

    async fn wait_and_extract_conversation(
        &self,
    ) -> Result<Option<QwenConversationPage>, MemoryImportError> {
        let mut last_page = None;
        let mut last_round_count = 0;

        for _ in 0..CONVERSATION_EXTRACT_MAX_ATTEMPTS {
            tokio::time::sleep(std::time::Duration::from_millis(
                CONVERSATION_EXTRACT_RETRY_DELAY_MS,
            ))
            .await;

            let page = self
                .cli
                .eval_json::<QwenConversationPage>(page_scripts::EXTRACT_CONVERSATION)
                .await?;

            if page.rounds.len() > 0 && page.rounds.len() == last_round_count {
                return Ok(Some(page));
            }

            last_round_count = page.rounds.len();
            last_page = Some(page);
        }

        if let Some(page) = last_page {
            if page.rounds.is_empty() {
                tracing::warn!(
                    "Qwen conversation did not load messages: id={}, title={:?}",
                    page.conversation_id,
                    page.title,
                );
                return Ok(None);
            }
            return Ok(Some(page));
        }

        Ok(None)
    }

    async fn scroll_to_next_visible_page(&self) -> Result<bool, MemoryImportError> {
        let scroll_result = self.cli.scroll_history_list().await?;
        if !scroll_result.ok {
            tracing::warn!(
                "Failed to scroll Qwen history list: {:?}",
                scroll_result.error
            );
            return Ok(false);
        }

        if !scroll_result.moved {
            tracing::info!(
                "Qwen history list reached bottom: moved={}, at_bottom={}",
                scroll_result.moved,
                scroll_result.at_bottom
            );
            return Ok(false);
        }

        self.set_next_visible_index(0);
        tokio::time::sleep(std::time::Duration::from_millis(HISTORY_SCROLL_WAIT_MS)).await;
        if scroll_result.at_bottom {
            tracing::info!("Qwen history list moved to the bottom; scanning final visible page");
        }
        Ok(true)
    }

    fn next_visible_index(&self) -> usize {
        self.next_visible_index
            .lock()
            .map(|guard| *guard)
            .unwrap_or(0)
    }

    fn set_next_visible_index(&self, index: usize) {
        if let Ok(mut guard) = self.next_visible_index.lock() {
            *guard = index;
        }
    }
}

/// 把 Qwen 页面原始结构转换成统一的 ExternalConversation。
fn normalize_conversation(
    import_run_id: &str,
    fallback_title: &Option<String>,
    page: QwenConversationPage,
    timestamp_ms: i64,
) -> Option<ExternalConversation> {
    let conversation_id = if page.conversation_id.trim().is_empty() {
        format!("qwen_{}_unknown", import_run_id)
    } else {
        page.conversation_id
    };

    let mut rounds = Vec::new();
    for (index, raw_round) in page.rounds.into_iter().enumerate() {
        if let Some(round) = normalize_round(&conversation_id, index, raw_round, timestamp_ms) {
            rounds.push(round);
        }
    }

    if rounds.is_empty() {
        tracing::warn!(
            "Qwen conversation {} skipped because no user/assistant messages were parsed",
            conversation_id
        );
        return None;
    }

    Some(ExternalConversation {
        conversation_id,
        title: fallback_title.clone().or(page.title),
        rounds,
    })
}

/// 转换单轮对话。
fn normalize_round(
    conversation_id: &str,
    index: usize,
    raw_round: QwenRound,
    timestamp_ms: i64,
) -> Option<ExternalConversationRound> {
    let round_index = index + 1;
    let mut messages = Vec::new();

    if let Some(content) = clean_optional_text(raw_round.user) {
        messages.push(ExternalMessage {
            message_id: Some(format!("{}_round_{}_user", conversation_id, round_index)),
            role: ExternalMessageRole::User,
            content,
            timestamp_ms,
        });
    }

    if let Some(content) = clean_optional_text(raw_round.assistant) {
        messages.push(ExternalMessage {
            message_id: Some(format!(
                "{}_round_{}_assistant",
                conversation_id, round_index
            )),
            role: ExternalMessageRole::Assistant,
            content,
            timestamp_ms,
        });
    }

    if messages.is_empty() {
        return None;
    }

    Some(ExternalConversationRound {
        round_index,
        messages,
    })
}

/// 清理页面脚本传回来的文本。
fn clean_optional_text(value: Option<String>) -> Option<String> {
    let text = value?.trim().to_string();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}
