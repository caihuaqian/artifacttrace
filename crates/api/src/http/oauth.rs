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
const LOGOUT_ENDPOINT: &str = "https://account.opl.chat/oidc/logout";
const LLM_PROVIDER_BASE_URL: &str = "http://8.130.212.230:21062/v1/";
const REDIRECT_URI: &str = "http://localhost:8868/auth/callback";

/// OPL 认证信息存储结构
#[derive(Debug, Serialize, Deserialize)]
pub struct OplAuthInfo {
    /// 用户唯一标识
    pub user_id: String,
    /// Access token (OIDC token，用于 LLM provider)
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
    /// Web Token (来自 lds.opl.chat，用于知识库 API)
    pub web_token: Option<String>,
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

/// DELETE /api/oauth/logout - 注销登录（调用 OPL logout + 删除 auth 文件）
pub async fn oauth_logout() -> HttpResponse {
    tracing::info!("=== OAuth Logout ===");
    let workspace_root = crate::config::get_workspace_root();
    let auth_file = workspace_root.join(".at").join("opl.chat.auth.json");

    if !auth_file.exists() {
        tracing::info!("No auth file found, already logged out");
        return HttpResponse::Ok().json(serde_json::json!({
            "success": true,
            "message": "Already logged out"
        }));
    }

    // 读取 auth 文件获取 access_token
    let auth_content = std::fs::read_to_string(&auth_file);
    let access_token = match auth_content {
        Ok(content) => {
            match serde_json::from_str::<OplAuthInfo>(&content) {
                Ok(auth_info) => {
                    tracing::info!("Found auth info for user: {}", auth_info.user_id);
                    Some(auth_info.access_token)
                }
                Err(e) => {
                    tracing::warn!("Failed to parse auth file: {}", e);
                    None
                }
            }
        }
        Err(e) => {
            tracing::warn!("Failed to read auth file: {}", e);
            None
        }
    };

    // 调用 OPL logout API 来 invalidate token
    if let Some(token) = access_token {
        tracing::info!("Calling OPL logout endpoint to invalidate token...");

        let client = reqwest::Client::new();
        let logout_response = client
            .post(LOGOUT_ENDPOINT)
            .header("Authorization", format!("Bearer {}", token))
            .send()
            .await;

        match logout_response {
            Ok(resp) => {
                tracing::info!("OPL logout response status: {}", resp.status());
                if !resp.status().is_success() {
                    let body = resp.text().await.unwrap_or_default();
                    tracing::warn!("OPL logout failed: {}", body);
                }
            }
            Err(e) => {
                tracing::warn!("Failed to call OPL logout endpoint: {}", e);
            }
        }
    }

    // 删除本地 auth 文件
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

/// POST /api/oauth/web_token - 设置 web_token（用于知识库 API）
pub async fn set_web_token(body: web::Json<WebTokenRequest>) -> HttpResponse {
    tracing::info!("=== Set Web Token ===");
    let workspace_root = crate::config::get_workspace_root();
    let auth_file = workspace_root.join(".at").join("opl.chat.auth.json");

    if !auth_file.exists() {
        tracing::error!("Auth file not found, please login first");
        return HttpResponse::BadRequest().json(serde_json::json!({
            "success": false,
            "error": "Please login first via OAuth"
        }));
    }

    // 读取现有 auth 文件
    let content = std::fs::read_to_string(&auth_file).unwrap_or_default();
    let mut auth_info: OplAuthInfo = serde_json::from_str(&content).unwrap_or_else(|_| {
        tracing::error!("Failed to parse auth file");
        OplAuthInfo {
            user_id: "".to_string(),
            access_token: "".to_string(),
            refresh_token: None,
            expires_at: 0,
            email: None,
            name: None,
            username: None,
            llm_api_key: "".to_string(),
            provider_base_url: "".to_string(),
            web_token: None,
            created_at: "".to_string(),
            updated_at: "".to_string(),
        }
    });

    // 更新 web_token
    auth_info.web_token = Some(body.web_token.clone());
    auth_info.updated_at = chrono::Utc::now().to_rfc3339();

    // 保存更新后的 auth 文件
    let new_content = serde_json::to_string_pretty(&auth_info)
        .unwrap_or_else(|_| "{}".to_string());

    match std::fs::write(&auth_file, new_content) {
        Ok(_) => {
            tracing::info!("Web token saved successfully");
            HttpResponse::Ok().json(serde_json::json!({
                "success": true,
                "message": "Web token saved successfully"
            }))
        }
        Err(e) => {
            tracing::error!("Failed to save auth file: {}", e);
            HttpResponse::InternalServerError().json(serde_json::json!({
                "success": false,
                "error": format!("Failed to save: {}", e)
            }))
        }
    }
}

/// Web Token 请求结构
#[derive(Debug, Deserialize)]
pub struct WebTokenRequest {
    pub web_token: String,
}

/// GET /auth/callback - OAuth callback handler
pub async fn oauth_callback(req: HttpRequest) -> HttpResponse {
    tracing::info!("=== OAuth Callback Handler ===");
    tracing::info!("Full query string: {}", req.query_string());
    tracing::info!("Request URI: {:?}", req.uri());

    // 获取 code 参数
    let query_string = req.query_string();
    let code = extract_query_param(query_string, "code");

    if code.is_none() {
        tracing::error!("OAuth callback missing code parameter");
        tracing::error!("Query string was: {}", query_string);
        return HttpResponse::BadRequest().json(serde_json::json!({
            "success": false,
            "error": "Missing code parameter"
        }));
    }

    let code = code.unwrap();
    tracing::info!("OAuth callback received with code: {}", code);
    tracing::info!("Using REDIRECT_URI: {}", REDIRECT_URI);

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
                        web_token: None,  // 用户需要手动从 lds.opl.chat 获取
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

                    // 重定向到 settings 页面
                    HttpResponse::Found()
                        .insert_header(("Location", "/settings"))
                        .finish()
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

    tracing::info!("=== Exchange Code for Token ===");
    tracing::info!("Token endpoint URL: {}", TOKEN_ENDPOINT);
    tracing::info!("Code: {}", code);
    tracing::info!("Redirect URI: {}", REDIRECT_URI);
    tracing::info!("Client ID: {}", CLIENT_ID);
    tracing::info!("Client Secret: {}", CLIENT_SECRET);

    // 手动构建请求体（模拟 curl 的行为，不自动 URL 编码）
    // 注意：redirect_uri 中的 :// 不应该被编码
    let request_body = format!(
        "grant_type=authorization_code&code={}&redirect_uri={}&client_id={}&client_secret={}",
        code, REDIRECT_URI, CLIENT_ID, CLIENT_SECRET
    );
    tracing::info!("Full request body: {}", request_body);
    tracing::info!("Full request URL: {} (POST)", TOKEN_ENDPOINT);

    tracing::info!("Sending POST request with manually constructed body...");

    // 使用 .body() 而不是 .form()，避免自动 URL 编码
    let response = client
        .post(TOKEN_ENDPOINT)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(request_body.clone())
        .send()
        .await
        .map_err(|e| {
            tracing::error!("Token request network error: {}", e);
            format!("Token request failed: {}", e)
        })?;

    let status = response.status();
    tracing::info!("Token endpoint response status: {}", status);

    if !status.is_success() {
        let body = response.text().await.unwrap_or_default();
        tracing::error!("Token exchange FAILED!");
        tracing::error!("Status: {}", status);
        tracing::error!("Response body: {}", body);
        tracing::error!("Request that failed: POST {} with body: {}", TOKEN_ENDPOINT, request_body);
        return Err(format!("Token exchange failed ({}): {}", status, body));
    }

    tracing::info!("Token exchange successful, parsing response...");

    let token: TokenResponse = response
        .json()
        .await
        .map_err(|e| {
            tracing::error!("Failed to parse token response: {}", e);
            format!("Failed to parse token response: {}", e)
        })?;

    tracing::info!("Got token: access_token length={}, expires_in={}s", token.access_token.len(), token.expires_in);
    Ok(token)
}

/// 用 access token 获取用户信息
async fn get_user_info(access_token: &str) -> Result<UserInfoResponse, String> {
    let client = reqwest::Client::new();

    tracing::info!("=== Get User Info ===");
    tracing::info!("Userinfo endpoint: {}", USERINFO_ENDPOINT);
    tracing::info!("Access token length: {}", access_token.len());

    let response = client
        .get(USERINFO_ENDPOINT)
        .header("Authorization", format!("Bearer {}", access_token))
        .send()
        .await
        .map_err(|e| {
            tracing::error!("UserInfo request network error: {}", e);
            format!("UserInfo request failed: {}", e)
        })?;

    let status = response.status();
    tracing::info!("Userinfo endpoint response status: {}", status);

    if !status.is_success() {
        let body = response.text().await.unwrap_or_default();
        tracing::error!("UserInfo request failed with status {}: {}", status, body);
        return Err(format!("UserInfo request failed ({}): {}", status, body));
    }

    tracing::info!("UserInfo request successful, parsing response...");

    let userinfo: UserInfoResponse = response
        .json()
        .await
        .map_err(|e| {
            tracing::error!("Failed to parse userinfo response: {}", e);
            format!("Failed to parse userinfo response: {}", e)
        })?;

    tracing::info!("Got userinfo: sub={}, name={}, email={}", userinfo.sub, userinfo.name.as_deref().unwrap_or(""), userinfo.email.as_deref().unwrap_or(""));
    tracing::info!("Custom data present: {}", userinfo.custom_data.is_some());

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

/// 检查 JWT token 是否有效（未过期）
///
/// JWT 格式: header.payload.signature
/// Payload 是 base64url 编码的 JSON，包含 exp 字段
fn is_jwt_valid(token: &str) -> bool {
    use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};

    // JWT 分为三部分，用 . 分隔
    let parts: Vec<&str> = token.split('.').collect();
    if parts.len() != 3 {
        tracing::warn!("Invalid JWT format");
        return false;
    }

    // 解码 payload（第二部分）
    let payload = parts[1];

    // Base64url 解码（JWT 使用 URL_SAFE_NO_PAD）
    let decoded = URL_SAFE_NO_PAD.decode(payload);

    let decoded_bytes = match decoded {
        Ok(bytes) => bytes,
        Err(e) => {
            tracing::warn!("Failed to decode JWT payload: {}", e);
            return false;
        }
    };

    // 解析 JSON 获取 exp
    let payload_json: serde_json::Value = serde_json::from_slice(&decoded_bytes)
        .unwrap_or_else(|e| {
            tracing::warn!("Failed to parse JWT payload JSON: {}", e);
            serde_json::json!({})
        });

    let exp = payload_json.get("exp").and_then(|v| v.as_u64());

    if let Some(exp_timestamp) = exp {
        let now = chrono::Utc::now().timestamp() as u64;
        // 给 60 秒的缓冲时间
        let valid = exp_timestamp > now + 60;
        tracing::info!(
            "JWT exp: {}, now: {}, valid: {}",
            exp_timestamp, now, valid
        );
        valid
    } else {
        tracing::warn!("JWT payload missing exp field");
        false
    }
}

/// POST /api/oauth/refresh_web_token - 刷新 web_token（通过 CDP 获取）
///
/// 先检查已有 web_token 是否有效，有效则直接返回，否则调用 skill 获取新 token
pub async fn refresh_web_token() -> HttpResponse {
    tracing::info!("=== Refresh Web Token ===");

    let workspace_root = crate::config::get_workspace_root();
    let auth_file = workspace_root.join(".at").join("opl.chat.auth.json");

    // 检查 auth 文件是否存在
    if !auth_file.exists() {
        tracing::error!("Auth file not found, please login first");
        return HttpResponse::BadRequest().json(serde_json::json!({
            "success": false,
            "error": "Please login first via OAuth"
        }));
    }

    // 读取现有 auth 文件，检查 web_token 是否有效
    let content = std::fs::read_to_string(&auth_file).unwrap_or_default();
    let auth_info: OplAuthInfo = serde_json::from_str(&content).unwrap_or_else(|_| {
        tracing::error!("Failed to parse auth file");
        OplAuthInfo {
            user_id: "".to_string(),
            access_token: "".to_string(),
            refresh_token: None,
            expires_at: 0,
            email: None,
            name: None,
            username: None,
            llm_api_key: "".to_string(),
            provider_base_url: "".to_string(),
            web_token: None,
            created_at: "".to_string(),
            updated_at: "".to_string(),
        }
    });

    // 检查现有的 web_token 是否有效
    if let Some(existing_token) = &auth_info.web_token {
        if is_jwt_valid(existing_token) {
            tracing::info!("Existing web_token is still valid, skipping refresh");
            return HttpResponse::Ok().json(serde_json::json!({
                "success": true,
                "web_token": existing_token,
                "message": "Token is still valid, no refresh needed"
            }));
        } else {
            tracing::info!("Existing web_token is expired, will refresh");
        }
    }

    // 获取 skill 脚本路径
    // skill 位于 {workspace}/skills/OplToken/get_opl_web_token.py
    let skill_path = workspace_root.join("skills").join("OplToken").join("get_opl_web_token.py");

    if !skill_path.exists() {
        tracing::error!("Skill script not found at {}", skill_path.display());
        return HttpResponse::BadRequest().json(serde_json::json!({
            "success": false,
            "error": "Skill script not found. Please ensure OplToken skill is installed."
        }));
    }

    // 执行 Python 脚本
    tracing::info!("Executing skill: {}", skill_path.display());

    let output = std::process::Command::new("python3")
        .arg(&skill_path)
        .arg("--cdp-endpoint")
        .arg("http://127.0.0.1:9222")
        .output();

    match output {
        Ok(result) => {
            let stdout = String::from_utf8_lossy(&result.stdout);
            let stderr = String::from_utf8_lossy(&result.stderr);

            tracing::info!("Skill stdout: {}", stdout);
            if !stderr.is_empty() {
                tracing::warn!("Skill stderr: {}", stderr);
            }

            if !result.status.success() {
                tracing::error!("Skill failed with status: {}", result.status);
                return HttpResponse::InternalServerError().json(serde_json::json!({
                    "success": false,
                    "error": format!("Skill execution failed: {}", stderr)
                }));
            }

            // 解析输出获取 web_token
            // 输出格式最后一行: {"success": true, "web_token": "xxx"}
            // 其他行是调试信息，需要找到最后一行的 JSON
            let last_line = stdout.lines().last().unwrap_or("");
            tracing::info!("Parsing last line: {}", last_line);

            let web_token_result: serde_json::Value = serde_json::from_str(last_line)
                .unwrap_or_else(|e| {
                    tracing::error!("Failed to parse JSON from last line: {}", e);
                    serde_json::json!({"success": false, "error": "Invalid JSON output"})
                });

            if !web_token_result["success"].as_bool().unwrap_or(false) {
                let error = web_token_result["error"].as_str().unwrap_or("Unknown error");
                tracing::error!("Skill returned error: {}", error);
                return HttpResponse::InternalServerError().json(serde_json::json!({
                    "success": false,
                    "error": error
                }));
            }

            let web_token = web_token_result["web_token"].as_str().unwrap_or("");
            if web_token.is_empty() {
                tracing::error!("Skill returned empty web_token");
                return HttpResponse::InternalServerError().json(serde_json::json!({
                    "success": false,
                    "error": "Empty web_token returned"
                }));
            }

            tracing::info!("Got web_token: {}...", &web_token[..20.min(web_token.len())]);

            // 更新 auth 文件
            let content = std::fs::read_to_string(&auth_file).unwrap_or_default();
            let mut auth_info: OplAuthInfo = serde_json::from_str(&content).unwrap_or_else(|_| {
                tracing::error!("Failed to parse auth file");
                OplAuthInfo {
                    user_id: "".to_string(),
                    access_token: "".to_string(),
                    refresh_token: None,
                    expires_at: 0,
                    email: None,
                    name: None,
                    username: None,
                    llm_api_key: "".to_string(),
                    provider_base_url: "".to_string(),
                    web_token: None,
                    created_at: "".to_string(),
                    updated_at: "".to_string(),
                }
            });

            auth_info.web_token = Some(web_token.to_string());
            auth_info.updated_at = chrono::Utc::now().to_rfc3339();

            let new_content = serde_json::to_string_pretty(&auth_info)
                .unwrap_or_else(|_| "{}".to_string());

            match std::fs::write(&auth_file, new_content) {
                Ok(_) => {
                    tracing::info!("Web token saved to {}", auth_file.display());
                    HttpResponse::Ok().json(serde_json::json!({
                        "success": true,
                        "message": "Web token refreshed successfully",
                        "web_token": web_token
                    }))
                }
                Err(e) => {
                    tracing::error!("Failed to save auth file: {}", e);
                    HttpResponse::InternalServerError().json(serde_json::json!({
                        "success": false,
                        "error": format!("Failed to save: {}", e)
                    }))
                }
            }
        }
        Err(e) => {
            tracing::error!("Failed to execute skill: {}", e);
            HttpResponse::InternalServerError().json(serde_json::json!({
                "success": false,
                "error": format!("Failed to execute skill: {}", e)
            }))
        }
    }
}