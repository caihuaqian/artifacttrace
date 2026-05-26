//! OAuth HTTP API
//!
//! 提供 OAuth 认证状态的 HTTP 接口

use actix_web::{web, HttpResponse};
use serde::{Deserialize, Serialize};

/// OPL 认证信息（返回给前端，隐藏敏感信息）
#[derive(Debug, Serialize)]
pub struct OplAuthStatus {
    /// 是否已认证
    authenticated: bool,
    /// 用户 ID
    user_id: Option<String>,
    /// Provider 名称
    provider_name: Option<String>,
    /// 创建时间
    created_at: Option<String>,
    /// 更新时间
    updated_at: Option<String>,
    /// 过期时间
    expires_at: Option<u64>,
    /// API Key（打码）
    api_key_masked: Option<String>,
    /// Base URL
    base_url: Option<String>,
}

/// OPL 认证信息存储结构（用于读取文件）
#[derive(Debug, Deserialize)]
struct OplAuthFile {
    user_id: String,
    #[serde(default)]
    llm_api_key: Option<String>,
    #[serde(default)]
    provider_base_url: Option<String>,
    #[serde(default)]
    created_at: Option<String>,
    #[serde(default)]
    updated_at: Option<String>,
    #[serde(default)]
    expires_at: Option<u64>,
}

/// 打码 API Key（只显示前8个字符）
fn mask_api_key(key: &str) -> String {
    if key.len() > 8 {
        format!("{}...{} chars", &key[..8], key.len())
    } else {
        "***".to_string()
    }
}

/// GET /api/oauth/status - 获取 OAuth 认证状态
pub async fn oauth_status() -> HttpResponse {
    let workspace_root = crate::config::get_workspace_root();
    let auth_file = workspace_root.join(".at").join("opl.chat.auth.json");

    if !auth_file.exists() {
        // 未认证
        return HttpResponse::Ok().json(OplAuthStatus {
            authenticated: false,
            user_id: None,
            provider_name: None,
            created_at: None,
            updated_at: None,
            expires_at: None,
            api_key_masked: None,
            base_url: None,
        });
    }

    // 读取认证文件
    let content = std::fs::read_to_string(&auth_file);
    match content {
        Ok(json) => {
            let auth: Result<OplAuthFile, _> = serde_json::from_str(&json);
            match auth {
                Ok(auth_file) => {
                    let api_key_masked = auth_file.llm_api_key.as_ref().map(|k| mask_api_key(k));
                    HttpResponse::Ok().json(OplAuthStatus {
                        authenticated: true,
                        user_id: Some(auth_file.user_id),
                        provider_name: Some("opl.chat".to_string()),
                        created_at: auth_file.created_at,
                        updated_at: auth_file.updated_at,
                        expires_at: auth_file.expires_at,
                        api_key_masked,
                        base_url: auth_file.provider_base_url,
                    })
                }
                Err(e) => {
                    tracing::error!("Failed to parse auth file: {}", e);
                    HttpResponse::Ok().json(OplAuthStatus {
                        authenticated: false,
                        user_id: None,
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
