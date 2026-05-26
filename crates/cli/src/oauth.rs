//! OAuth 认证模块
//!
//! 处理 OPL OAuth 认证流程：
//! 1. 接收 OAuth callback (at://opl.chat/auth/callback?code=xxx)
//! 2. 用 code 换取 token
//! 3. 获取用户信息 (custom_data 包含 api_key)
//! 4. 保存到 .at/opl.chat.auth.json

use std::path::PathBuf;
use std::fs;
use serde::{Deserialize, Serialize};

/// OPL OAuth 配置
const CLIENT_ID: &str = "7wf1j4lyz6kboz7vrac4m";
const CLIENT_SECRET: &str = "sf47VE8gyCkBxHkwv4vWHtXOvybcjBzo";
const TOKEN_ENDPOINT: &str = "https://account.opl.chat/oidc/token";
const USERINFO_ENDPOINT: &str = "https://account.opl.chat/oidc/me";
const LLM_PROVIDER_BASE_URL: &str = "http://8.130.212.230:21062/v1/";

/// OPL 认证信息存储结构
#[derive(Debug, Serialize, Deserialize)]
pub struct OplAuthInfo {
    /// 用户唯一标识
    pub user_id: String,
    /// Access token
    pub access_token: String,
    /// Refresh token (可选)
    pub refresh_token: Option<String>,
    /// Token 过期时间 (Unix timestamp)
    pub expires_at: u64,
    /// LLM API Key
    pub llm_api_key: String,
    /// LLM Provider Base URL
    pub provider_base_url: String,
    /// 创建时间
    pub created_at: String,
    /// 最后更新时间
    pub updated_at: String,
}

/// Token response from OAuth provider
#[derive(Debug, Deserialize)]
struct TokenResponse {
    access_token: String,
    #[serde(default)]
    refresh_token: Option<String>,
    expires_in: u64,
    token_type: String,
}

/// UserInfo response from OAuth provider
#[derive(Debug, Deserialize)]
struct UserInfoResponse {
    sub: String,
    #[serde(default)]
    custom_data: Option<CustomData>,
}

#[derive(Debug, Deserialize)]
struct CustomData {
    #[serde(rename = "apiKeys")]
    api_keys: Vec<ApiKey>,
}

#[derive(Debug, Deserialize)]
struct ApiKey {
    id: String,
    value: String,
}

/// 处理 OAuth 回调，完成认证流程
pub async fn handle_oauth_callback(
    workspace_root: &PathBuf,
    code: &str,
) -> Result<OplAuthInfo, String> {
    tracing::info!("Handling OAuth callback with code: {}", code);

    // 1. 用 code 换取 token
    let token = exchange_code_for_token(code).await?;
    tracing::info!("Got access token, expires in {}s", token.expires_in);

    // 2. 用 token 获取用户信息
    let userinfo = get_user_info(&token.access_token).await?;
    tracing::info!("Got user info: sub={}", userinfo.sub);

    // 3. 提取 API Key
    let llm_api_key = userinfo
        .custom_data
        .as_ref()
        .and_then(|cd| cd.api_keys.first())
        .map(|ak| ak.value.clone())
        .ok_or_else(|| "No API key found in custom_data".to_string())?;

    tracing::info!("Got LLM API key: {} chars", llm_api_key.len());

    // 4. 构建认证信息
    let now = chrono::Utc::now();
    let expires_at = now.timestamp() as u64 + token.expires_in;

    let auth_info = OplAuthInfo {
        user_id: userinfo.sub.clone(),
        access_token: token.access_token.clone(),
        refresh_token: token.refresh_token.clone(),
        expires_at,
        llm_api_key: llm_api_key.clone(),
        provider_base_url: LLM_PROVIDER_BASE_URL.to_string(),
        created_at: now.to_rfc3339(),
        updated_at: now.to_rfc3339(),
    };

    // 5. 保存到文件
    save_auth_info(workspace_root, &auth_info)?;

    Ok(auth_info)
}

/// 用 code 换取 token
async fn exchange_code_for_token(code: &str) -> Result<TokenResponse, String> {
    let client = reqwest::Client::new();

    let params = [
        ("grant_type", "authorization_code"),
        ("code", code),
        ("redirect_uri", "at://opl.chat/auth/callback"),
        ("client_id", CLIENT_ID),
        ("client_secret", CLIENT_SECRET),
    ];

    let response = client
        .post(TOKEN_ENDPOINT)
        .form(&params)
        .send()
        .await
        .map_err(|e| format!("Token request failed: {}", e))?;

    if !response.status().is_success() {
        let body = response.text().await.unwrap_or_default();
        return Err(format!("Token exchange failed: {}", body));
    }

    let token: TokenResponse = response
        .json()
        .await
        .map_err(|e| format!("Failed to parse token response: {}", e))?;

    Ok(token)
}

/// 用 access token 获取用户信息
async fn get_user_info(access_token: &str) -> Result<UserInfoResponse, String> {
    let client = reqwest::Client::new();

    let response = client
        .get(USERINFO_ENDPOINT)
        .header("Authorization", format!("Bearer {}", access_token))
        .send()
        .await
        .map_err(|e| format!("UserInfo request failed: {}", e))?;

    if !response.status().is_success() {
        let body = response.text().await.unwrap_or_default();
        return Err(format!("UserInfo request failed: {}", body));
    }

    let userinfo: UserInfoResponse = response
        .json()
        .await
        .map_err(|e| format!("Failed to parse userinfo response: {}", e))?;

    Ok(userinfo)
}

/// 保存认证信息到文件
fn save_auth_info(workspace_root: &PathBuf, auth_info: &OplAuthInfo) -> Result<(), String> {
    let at_dir = workspace_root.join(".at");
    fs::create_dir_all(&at_dir).map_err(|e| format!("Failed to create .at dir: {}", e))?;

    let auth_file = at_dir.join("opl.chat.auth.json");
    let content = serde_json::to_string_pretty(auth_info)
        .map_err(|e| format!("Failed to serialize auth info: {}", e))?;

    fs::write(&auth_file, content)
        .map_err(|e| format!("Failed to write auth file: {}", e))?;

    tracing::info!("Saved auth info to {}", auth_file.display());
    println!("Saved auth info to {}", auth_file.display());

    Ok(())
}

/// 加载认证信息
pub fn load_auth_info(workspace_root: &PathBuf) -> Option<OplAuthInfo> {
    let auth_file = workspace_root.join(".at").join("opl.chat.auth.json");

    if !auth_file.exists() {
        return None;
    }

    let content = fs::read_to_string(&auth_file).ok()?;
    serde_json::from_str(&content).ok()
}

/// 检查认证是否过期
pub fn is_auth_expired(auth_info: &OplAuthInfo) -> bool {
    let now = chrono::Utc::now().timestamp() as u64;
    now >= auth_info.expires_at
}

/// 刷新 token (如果有 refresh_token)
pub async fn refresh_token(workspace_root: &PathBuf, auth_info: &OplAuthInfo) -> Result<OplAuthInfo, String> {
    let refresh_token = auth_info.refresh_token.as_ref()
        .ok_or_else(|| "No refresh token available".to_string())?;

    let client = reqwest::Client::new();

    let params = [
        ("grant_type", "refresh_token"),
        ("refresh_token", refresh_token.as_str()),
        ("client_id", CLIENT_ID),
        ("client_secret", CLIENT_SECRET),
    ];

    let response = client
        .post(TOKEN_ENDPOINT)
        .form(&params)
        .send()
        .await
        .map_err(|e| format!("Refresh token request failed: {}", e))?;

    if !response.status().is_success() {
        let body = response.text().await.unwrap_or_default();
        return Err(format!("Refresh token failed: {}", body));
    }

    let token: TokenResponse = response
        .json()
        .await
        .map_err(|e| format!("Failed to parse token response: {}", e))?;

    // 更新 auth info
    let now = chrono::Utc::now();
    let expires_at = now.timestamp() as u64 + token.expires_in;

    let new_auth_info = OplAuthInfo {
        user_id: auth_info.user_id.clone(),
        access_token: token.access_token.clone(),
        refresh_token: token.refresh_token.clone().or(Some(refresh_token.clone())),
        expires_at,
        llm_api_key: auth_info.llm_api_key.clone(),
        provider_base_url: auth_info.provider_base_url.clone(),
        created_at: auth_info.created_at.clone(),
        updated_at: now.to_rfc3339(),
    };

    save_auth_info(workspace_root, &new_auth_info)?;

    Ok(new_auth_info)
}