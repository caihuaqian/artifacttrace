//! OAuth Event Broadcasting
//!
//! 提供 OAuth 认证成功事件的全局广播机制

use std::sync::OnceLock;
use tokio::sync::broadcast;
use serde::Serialize;

/// OAuth Provider 信息（广播给前端）
#[derive(Debug, Clone, Serialize)]
pub struct OAuthProviderReady {
    /// Provider 名称
    pub provider_name: String,
    /// API 类型
    pub api_type: String,
    /// API Key
    pub api_key: String,
    /// Base URL
    pub base_url: String,
    /// 用户 ID
    pub user_id: String,
}

/// 全局 OAuth 事件广播 channel
static OAUTH_EVENT_TX: OnceLock<broadcast::Sender<OAuthProviderReady>> = OnceLock::new();

/// 初始化 OAuth 事件广播 channel
pub fn init_oauth_event_channel() {
    let (tx, _) = broadcast::channel::<OAuthProviderReady>(16);
    OAUTH_EVENT_TX.set(tx).expect("OAuth event channel already initialized");
    tracing::info!("OAuth event broadcast channel initialized");
}

/// 获取 OAuth 事件订阅者
pub fn subscribe_oauth_events() -> Option<broadcast::Receiver<OAuthProviderReady>> {
    OAUTH_EVENT_TX.get().map(|tx| tx.subscribe())
}

/// 广播 OAuth Provider Ready 事件
pub fn broadcast_oauth_provider_ready(provider: OAuthProviderReady) -> Result<(), String> {
    let tx = OAUTH_EVENT_TX.get()
        .ok_or_else(|| "OAuth event channel not initialized".to_string())?;

    let provider_name = provider.provider_name.clone();
    tx.send(provider)
        .map_err(|e| format!("Failed to broadcast OAuth event: {}", e))?;

    tracing::info!("Broadcasted OAuth provider ready: {}", provider_name);
    Ok(())
}