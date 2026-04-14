//! Models API - 代理获取 LLM Provider 的模型列表
//!
//! 前端不直接调用 LLM API（有跨域限制），通过后端代理

use actix_web::{web, HttpResponse};
use serde::{Deserialize, Serialize};
use reqwest::Client;
use std::error::Error;

/// 获取模型列表请求参数
#[derive(Debug, Deserialize)]
pub struct FetchModelsRequest {
    /// API Base URL (例如: https://api.openai.com/v1)
    base_url: String,
    /// API Key
    api_key: String,
}

/// 模型信息
#[derive(Debug, Serialize)]
pub struct ModelInfo {
    id: String,
    name: String,
    /// 是否支持推理模式
    reasoning: bool,
}

/// 获取模型列表响应
#[derive(Debug, Serialize)]
pub struct FetchModelsResponse {
    models: Vec<ModelInfo>,
}

/// 获取模型列表响应（带错误信息）
#[derive(Debug, Serialize)]
pub struct FetchModelsResult {
    success: bool,
    models: Option<Vec<ModelInfo>>,
    error: Option<String>,
}

/// 代理获取 LLM Provider 的模型列表
///
/// POST /api/models/fetch
pub async fn fetch_models(
    req: web::Json<FetchModelsRequest>,
) -> HttpResponse {
    // 构建请求 URL
    let url = if req.base_url.ends_with('/') {
        format!("{}models", req.base_url)
    } else {
        format!("{}/models", req.base_url)
    };

    tracing::info!("Fetching models from: {}", url);
    tracing::info!("Using Authorization: Bearer {}...{} (length: {})",
        &req.api_key[..8.min(req.api_key.len())],
        if req.api_key.len() > 16 { &req.api_key[req.api_key.len()-8..] } else { "" },
        req.api_key.len());

    // 创建 HTTP client (添加 User-Agent, 跳过 TLS 证书验证以防某些服务器配置问题)
    let client = Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .user_agent("ArtifactTrace/0.3.0")
        .danger_accept_invalid_certs(true)  // 某些 API 服务器证书配置可能有问题
        .build();

    let client = match client {
        Ok(c) => c,
        Err(e) => {
            tracing::error!("Failed to create HTTP client: {}", e);
            return HttpResponse::InternalServerError().json(FetchModelsResult {
                success: false,
                models: None,
                error: Some(format!("Failed to create HTTP client: {}", e)),
            });
        }
    };

    // 发送请求
    let response = client
        .get(&url)
        .header("Authorization", format!("Bearer {}", req.api_key))
        .send()
        .await;

    match response {
        Ok(resp) => {
            let status = resp.status();
            tracing::info!("Models API response status: {}", status.as_u16());

            if !status.is_success() {
                let status_code = status.as_u16();
                let error_text = resp.text().await.unwrap_or_else(|_| "Unknown error".to_string());
                tracing::warn!("Models API returned error {}: {}", status_code, error_text);
                return HttpResponse::Ok().json(FetchModelsResult {
                    success: false,
                    models: None,
                    error: Some(format!("API returned {}: {}", status_code, error_text)),
                });
            }

            // 解析响应
            let body = resp.text().await;
            match body {
                Ok(text) => {
                    tracing::info!("Models API response body (first 500 chars): {}", &text[..text.len().min(500)]);
                    // 尝试解析 OpenAI 格式的响应
                    match serde_json::from_str::<OpenAiModelsResponse>(&text) {
                        Ok(data) => {
                            let models: Vec<ModelInfo> = data.data
                                .into_iter()
                                .map(|m| ModelInfo {
                                    id: m.id.clone(),
                                    name: m.id, // OpenAI 格式使用 id 作为 name
                                    reasoning: false, // 默认不支持推理，用户可以手动选择
                                })
                                .collect();

                            tracing::info!("Successfully fetched {} models", models.len());
                            HttpResponse::Ok().json(FetchModelsResult {
                                success: true,
                                models: Some(models),
                                error: None,
                            })
                        }
                        Err(e) => {
                            tracing::warn!("Failed to parse models response: {} - raw: {}", e, &text[..text.len().min(200)]);
                            HttpResponse::Ok().json(FetchModelsResult {
                                success: false,
                                models: None,
                                error: Some(format!("Failed to parse response: {}", e)),
                            })
                        }
                    }
                }
                Err(e) => {
                    tracing::error!("Failed to read response body: {}", e);
                    HttpResponse::Ok().json(FetchModelsResult {
                        success: false,
                        models: None,
                        error: Some(format!("Failed to read response: {}", e)),
                    })
                }
            }
        }
        Err(e) => {
            // 详细打印错误链
            let error_msg = e.to_string();
            let error_source = e.source().map(|s| s.to_string()).unwrap_or_default();
            tracing::error!("Failed to fetch models: {} (source: {})", error_msg, error_source);

            // 区分错误类型
            if error_msg.contains("timeout") {
                HttpResponse::Ok().json(FetchModelsResult {
                    success: false,
                    models: None,
                    error: Some("请求超时，请检查 URL 是否正确".to_string()),
                })
            } else if error_msg.contains("DNS") || error_msg.contains("connection") {
                HttpResponse::Ok().json(FetchModelsResult {
                    success: false,
                    models: None,
                    error: Some("无法连接到 API，请检查 URL 是否正确".to_string()),
                })
            } else {
                HttpResponse::Ok().json(FetchModelsResult {
                    success: false,
                    models: None,
                    error: Some(format!("请求失败: {}", error_msg)),
                })
            }
        }
    }
}

/// OpenAI 格式的模型列表响应
#[derive(Debug, Deserialize)]
struct OpenAiModelsResponse {
    data: Vec<OpenAiModel>,
}

#[derive(Debug, Deserialize)]
struct OpenAiModel {
    id: String,
    #[allow(dead_code)]
    object: Option<String>,
    #[allow(dead_code)]
    created: Option<i64>,
    #[allow(dead_code)]
    owned_by: Option<String>,
}