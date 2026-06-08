//! Web OAuth API
//!
//! 处理 Web OAuth 认证流程：
//! 1. GET /auth/callback?code=xxx - 接收 OAuth callback
//! 2. GET /api/oauth/status - 获取认证状态
//! 3. DELETE /api/oauth/logout - 注销登录
//! 4. 用 code 换取 token
//! 5. 获取用户信息 (custom_data 包含 api_key)
//! 6. 保存到 .at/opl.chat.auth.json
//! 7. 更新 settings.json 中的 oplprovider

use actix_web::{web, HttpRequest, HttpResponse};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

/// OPL OAuth 配置
const CLIENT_ID: &str = "7wf1j4lyz6kboz7vrac4m";
const CLIENT_SECRET: &str = "sf47VE8gyCkBxHkwv4vWHtXOvybcjBzo";
const TOKEN_ENDPOINT: &str = "https://account.opl.chat/oidc/token";
const USERINFO_ENDPOINT: &str = "https://account.opl.chat/oidc/me";
const LLM_PROVIDER_BASE_URL: &str = "http://8.130.212.230:21062/v1/";
const REDIRECT_URI: &str = "http://localhost:8868/auth/callback";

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
    /// 用户邮箱
    pub email: Option<String>,
    /// 用户名
    pub name: Option<String>,
    /// 用户昵称
    pub username: Option<String>,
    /// LLM API Key
    pub llm_api_key: String,
    /// LLM Provider Base URL
    pub provider_base_url: String,
    /// 创建时间
    pub created_at: String,
    /// 最后更新时间
    pub updated_at: String,
}

/// OPL 认证状态（返回给前端，隐藏敏感信息）
#[derive(Debug, Serialize)]
pub struct OplAuthStatus {
    authenticated: bool,
    user_id: Option<String>,
    email: Option<String>,
    name: Option<String>,
    username: Option<String>,
    provider_name: Option<String>,
    created_at: Option<String>,
    updated_at: Option<String>,
    expires_at: Option<u64>,
    api_key_masked: Option<String>,
    base_url: Option<String>,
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
    email: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    username: Option<String>,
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

/// GET /api/oauth/status - 获取 OAuth 认证状态
pub async fn oauth_status() -> HttpResponse {
    let workspace_root = crate::config::get_workspace_root();
    let auth_file = workspace_root.join(".at").join("opl.chat.auth.json");

    if !auth_file.exists() {
        return HttpResponse::Ok().json(OplAuthStatus {
            authenticated: false,
            user_id: None,
            email: None,
            name: None,
            username: None,
            provider_name: None,
            created_at: None,
            updated_at: None,
            expires_at: None,
            api_key_masked: None,
            base_url: None,
        });
    }

    let content = std::fs::read_to_string(&auth_file);
    match content {
        Ok(json) => {
            let auth: Result<OplAuthInfo, _> = serde_json::from_str(&json);
            match auth {
                Ok(auth_info) => {
                    let api_key_masked = if auth_info.llm_api_key.len() > 8 {
                        Some(format!("{}...{} chars", &auth_info.llm_api_key[..8], auth_info.llm_api_key.len()))
                    } else {
                        Some("***".to_string())
                    };
                    HttpResponse::Ok().json(OplAuthStatus {
                        authenticated: true,
                        user_id: Some(auth_info.user_id),
                        email: auth_info.email.clone(),
                        name: auth_info.name.clone(),
                        username: auth_info.username.clone(),
                        provider_name: Some("opl.chat".to_string()),
                        created_at: Some(auth_info.created_at),
                        updated_at: Some(auth_info.updated_at),
                        expires_at: Some(auth_info.expires_at),
                        api_key_masked,
                        base_url: Some(auth_info.provider_base_url),
                    })
                }
                Err(e) => {
                    tracing::error!("Failed to parse auth file: {}", e);
                    HttpResponse::Ok().json(OplAuthStatus {
                        authenticated: false,
                        user_id: None,
                        email: None,
                        name: None,
                        username: None,
                        provider_name: None,
                        created_at: None,
                        updated_at: None,
                        expires_at: None,
                        api_key_masked: None,
                        base_url: None,
                    })
                }
            }
        }
        Err(e) => {
            tracing::error!("Failed to read auth file: {}", e);
            HttpResponse::Ok().json(OplAuthStatus {
                authenticated: false,
                user_id: None,
                email: None,
                name: None,
                username: None,
                provider_name: None,
                created_at: None,
                updated_at: None,
                expires_at: None,
                api_key_masked: None,
                base_url: None,
            })
        }
    }
}

/// DELETE /api/oauth/logout - 注销登录（删除 auth 文件）
pub async fn oauth_logout() -> HttpResponse {
    let workspace_root = crate::config::get_workspace_root();
    let auth_file = workspace_root.join(".at").join("opl.chat.auth.json");

    if !auth_file.exists() {
        return HttpResponse::Ok().json(serde_json::json!({
            "success": true,
            "message": "Already logged out"
        }));
    }

    match std::fs::remove_file(&auth_file) {
        Ok(_) => {
            tracing::info!("OAuth logout: removed auth file {}", auth_file.display());
            HttpResponse::Ok().json(serde_json::json!({
                "success": true,
                "message": "Logged out successfully"
            }))
        }
        Err(e) => {
            tracing::error!("Failed to remove auth file: {}", e);
            HttpResponse::Ok().json(serde_json::json!({
                "success": false,
                "error": format!("Failed to logout: {}", e)
            }))
        }
    }
}

/// GET /auth/callback - OAuth callback handler
pub async fn oauth_callback(req: HttpRequest) -> HttpResponse {
    // 获取 code 参数
    let query_string = req.query_string();
    let code = extract_query_param(query_string, "code");

    if code.is_none() {
        tracing::error!("OAuth callback missing code parameter");
        return HttpResponse::BadRequest().json(serde_json::json!({
            "success": false,
            "error": "Missing code parameter"
        }));
    }

    let code = code.unwrap();
    tracing::info!("OAuth callback received with code: {}", code);

    // 获取 workspace root
    let workspace_root = crate::config::get_workspace_root();

    // 1. 用 code 换取 token
    let token_result = exchange_code_for_token(&code).await;
    match token_result {
        Ok(token) => {
            tracing::info!("Got access token, expires in {}s", token.expires_in);

            // 2. 用 token 获取用户信息
            let userinfo_result = get_user_info(&token.access_token).await;
            match userinfo_result {
                Ok(userinfo) => {
                    tracing::info!("Got user info: sub={}", userinfo.sub);

                    // 3. 提取 API Key
                    let llm_api_key = userinfo
                        .custom_data
                        .as_ref()
                        .and_then(|cd| cd.api_keys.first())
                        .map(|ak| ak.value.clone());

                    if llm_api_key.is_none() {
                        tracing::warn!("No API key found in custom_data");
                    }

                    // 4. 构建认证信息
                    let now = chrono::Utc::now();
                    let expires_at = now.timestamp() as u64 + token.expires_in;

                    let auth_info = OplAuthInfo {
                        user_id: userinfo.sub.clone(),
                        access_token: token.access_token.clone(),
                        refresh_token: token.refresh_token.clone(),
                        expires_at,
                        email: userinfo.email.clone(),
                        name: userinfo.name.clone(),
                        username: userinfo.username.clone(),
                        llm_api_key: llm_api_key.unwrap_or_default(),
                        provider_base_url: LLM_PROVIDER_BASE_URL.to_string(),
                        created_at: now.to_rfc3339(),
                        updated_at: now.to_rfc3339(),
                    };

                    // 5. 保存到文件
                    if let Err(e) = save_auth_info(&workspace_root, &auth_info) {
                        tracing::error!("Failed to save auth info: {}", e);
                        return HttpResponse::InternalServerError().json(serde_json::json!({
                            "success": false,
                            "error": format!("Failed to save auth info: {}", e)
                        }));
                    }

                    // 6. 更新 settings.json
                    if let Err(e) = update_settings_with_oplprovider(&workspace_root, &auth_info) {
                        tracing::warn!("Failed to update settings.json: {}", e);
                    }

                    tracing::info!("OAuth authentication successful for user: {}", auth_info.user_id);

                    // 返回成功页面
                    let html = format!(r#"
<!DOCTYPE html>
<html>
<head>
    <title>OAuth Success</title>
    <style>
        body {{ font-family: sans-serif; text-align: center; padding: 50px; }}
        .success {{ color: #52c41a; }}
        .info {{ color: #666; margin-top: 10px; }}
    </style>
</head>
<body>
    <h1 class="success">登录成功!</h1>
    <p class="info">用户: {}</p>
    <p class="info">API Key 已获取</p>
    <p class="info">请关闭此页面并返回应用设置页</p>
</body>
</html>
"#, auth_info.user_id);

                    HttpResponse::Ok()
                        .content_type("text/html")
                        .body(html)
                }
                Err(e) => {
                    tracing::error!("Failed to get user info: {}", e);
                    HttpResponse::InternalServerError().json(serde_json::json!({
                        "success": false,
                        "error": format!("Failed to get user info: {}", e)
                    }))
                }
            }
        }
        Err(e) => {
            tracing::error!("Failed to exchange code for token: {}", e);
            HttpResponse::InternalServerError().json(serde_json::json!({
                "success": false,
                "error": format!("Token exchange failed: {}", e)
            }))
        }
    }
}

/// 用 code 换取 token
async fn exchange_code_for_token(code: &str) -> Result<TokenResponse, String> {
    let client = reqwest::Client::new();

    let params = [
        ("grant_type", "authorization_code"),
        ("code", code),
        ("redirect_uri", REDIRECT_URI),
        ("client_id", CLIENT_ID),
        ("client_secret", CLIENT_SECRET),
    ];

    tracing::info!("Sending token request to {}", TOKEN_ENDPOINT);

    let response = client
        .post(TOKEN_ENDPOINT)
        .form(&params)
        .send()
        .await
        .map_err(|e| format!("Token request failed: {}", e))?;

    let status = response.status();
    if !status.is_success() {
        let body = response.text().await.unwrap_or_default();
        return Err(format!("Token exchange failed ({}): {}", status, body));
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

    tracing::info!("Sending userinfo request to {}", USERINFO_ENDPOINT);

    let response = client
        .get(USERINFO_ENDPOINT)
        .header("Authorization", format!("Bearer {}", access_token))
        .send()
        .await
        .map_err(|e| format!("UserInfo request failed: {}", e))?;

    let status = response.status();
    if !status.is_success() {
        let body = response.text().await.unwrap_or_default();
        return Err(format!("UserInfo request failed ({}): {}", status, body));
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
    Ok(())
}

/// 更新 settings.json，添加/覆盖 oplprovider
fn update_settings_with_oplprovider(workspace_root: &PathBuf, auth_info: &OplAuthInfo) -> Result<(), String> {
    let settings_path = workspace_root.join(".at").join("settings.json");

    // 读取 settings.json
    let content = fs::read_to_string(&settings_path)
        .map_err(|e| format!("Failed to read settings.json: {}", e))?;

    // 解析为 Settings 结构
    let mut settings: artifacttrace_core::Settings = serde_json::from_str(&content)
        .map_err(|e| format!("Failed to parse settings.json: {}", e))?;

    // 创建 oplprovider
    let opl_provider = artifacttrace_core::ModelProvider {
        base_url: auth_info.provider_base_url.clone(),
        api_key: auth_info.llm_api_key.clone(),
        api: "openai-completions".to_string(),
        models: vec![],
    };

    // 添加/覆盖 oplprovider
    settings.model_providers.insert("oplprovider".to_string(), opl_provider);

    // 保存回 settings.json
    let new_content = serde_json::to_string_pretty(&settings)
        .map_err(|e| format!("Failed to serialize settings.json: {}", e))?;

    fs::write(&settings_path, new_content)
        .map_err(|e| format!("Failed to write settings.json: {}", e))?;

    // 重新加载全局配置
    if let Err(e) = artifacttrace_core::reload_settings(settings) {
        tracing::warn!("Failed to reload core settings: {}", e);
    }
    if let Err(e) = crate::config::reload_settings() {
        tracing::warn!("Failed to reload API settings: {}", e);
    }

    tracing::info!("Settings.json updated with oplprovider");
    Ok(())
}

/// 从 query string 提取参数
fn extract_query_param(query: &str, param: &str) -> Option<String> {
    for pair in query.split('&') {
        let parts: Vec<&str> = pair.splitn(2, '=').collect();
        if parts.len() == 2 && parts[0] == param {
            return Some(parts[1].to_string());
        }
    }
    None
}