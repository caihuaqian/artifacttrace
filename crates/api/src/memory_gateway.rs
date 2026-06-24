//! Memory Gateway 管理 API
//!
//! 提供 Memory Gateway (TencentDB-Agent-Memory) 的状态检测、启动、停止功能
//! 使用框架的 settings 配置获取 LLM 参数

use actix_web::{get, post, web, HttpResponse};
use serde::{Deserialize, Serialize};
use artifacttrace_executor::{MemoryGatewayConfig, get_memory_gateway};
use crate::config::get_workspace_root;

// ==================== 响应类型 ====================

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MemoryGatewayTestRequest {
    url: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MemoryGatewayTestResponse {
    success: bool,
    health_status: Option<String>,
    error: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MemoryGatewayStatusResponse {
    available: bool,
    is_running: bool,
    port: u16,
    host: String,
    gateway_url: String,
    health_status: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MemoryGatewayStartRequest {
    port: Option<u16>,
    host: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MemoryGatewayStartResponse {
    success: bool,
    gateway_url: Option<String>,
    error: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MemoryGatewayStopResponse {
    success: bool,
    error: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MemoryGatewayRestartResponse {
    success: bool,
    gateway_url: Option<String>,
    error: Option<String>,
}

// ==================== API 端点 ====================

/// POST /api/memory-gateway/test - 测试 Memory Gateway 连接（后端代理请求，避免跨域）
#[post("/api/memory-gateway/test")]
pub async fn memory_gateway_test(
    req: web::Json<MemoryGatewayTestRequest>,
) -> HttpResponse {
    let url = req.url.trim().trim_end_matches('/').to_string();

    // 验证 URL 格式
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return HttpResponse::Ok().json(MemoryGatewayTestResponse {
            success: false,
            health_status: None,
            error: Some("URL must start with http:// or https://".to_string()),
        });
    }

    let health_url = format!("{}/health", url);

    match reqwest::Client::new()
        .get(&health_url)
        .timeout(std::time::Duration::from_secs(5))
        .send()
        .await
    {
        Ok(response) => {
            if response.status().is_success() {
                // Try to parse JSON response for status info
                let health_status = response.text().await
                    .ok()
                    .and_then(|body| {
                        serde_json::from_str::<serde_json::Value>(&body).ok()
                            .and_then(|v| v.get("status").and_then(|s| s.as_str()).map(|s| s.to_string()))
                            .or_else(|| Some("healthy".to_string()))
                    });

                HttpResponse::Ok().json(MemoryGatewayTestResponse {
                    success: true,
                    health_status,
                    error: None,
                })
            } else {
                HttpResponse::Ok().json(MemoryGatewayTestResponse {
                    success: false,
                    health_status: None,
                    error: Some(format!("HTTP {}", response.status())),
                })
            }
        }
        Err(e) => {
            HttpResponse::Ok().json(MemoryGatewayTestResponse {
                success: false,
                health_status: None,
                error: Some(e.to_string()),
            })
        }
    }
}

/// GET /api/memory-gateway/status - 获取 Memory Gateway 状态
#[get("/api/memory-gateway/status")]
pub async fn memory_gateway_status() -> HttpResponse {
    tracing::info!("[memory_gateway_api] status API called");

    // 先检查路径（用于日志输出）
    let workspace_root = get_workspace_root();
    tracing::info!("[memory_gateway_api] workspace_root: {:?}", workspace_root);

    // 调用查找函数来输出路径日志
    let bundled_info = artifacttrace_executor::bundled_node::find_bundled_node_playwright_with_workspace(Some(workspace_root.clone()));
    tracing::info!("[memory_gateway_api] bundled_info.found: {}", bundled_info.found);
    tracing::info!("[memory_gateway_api] memory_gateway_entry: {:?}", bundled_info.memory_gateway_entry);

    let gateway = get_memory_gateway();

    let response = if let Some(g) = gateway {
        tracing::info!("[memory_gateway_api] Gateway exists, checking availability...");
        let is_available = g.is_available();
        tracing::info!("[memory_gateway_api] is_available: {}", is_available);

        let is_running = g.is_running().await;
        let health_status = if is_running {
            check_health(g.get_host(), g.get_port()).await
        } else {
            None
        };

        MemoryGatewayStatusResponse {
            available: is_available,
            is_running,
            port: g.get_port(),
            host: g.get_host().to_string(),
            gateway_url: g.get_gateway_url(),
            health_status,
        }
    } else {
        tracing::info!("[memory_gateway_api] Gateway not initialized, checking bundled_info availability");
        // 使用 bundled_info 的结果来判断是否可用
        MemoryGatewayStatusResponse {
            available: bundled_info.memory_gateway_entry.exists(),
            is_running: false,
            port: 8867,
            host: "127.0.0.1".to_string(),
            gateway_url: "http://127.0.0.1:8867".to_string(),
            health_status: None,
        }
    };

    tracing::info!("[memory_gateway_api] Returning status: available={}, is_running={}", response.available, response.is_running);
    HttpResponse::Ok().json(response)
}

/// POST /api/memory-gateway/start - 启动 Memory Gateway
#[post("/api/memory-gateway/start")]
pub async fn memory_gateway_start(
    req: Option<web::Json<MemoryGatewayStartRequest>>,
) -> HttpResponse {
    let gateway = get_memory_gateway();

    if gateway.is_none() {
        // 创建新的 Gateway，使用 settings 的 LLM 配置
        let config = build_config_from_settings(req);
        let g = artifacttrace_executor::init_memory_gateway(config);

        match g.start().await {
            Ok(_) => {
                HttpResponse::Ok().json(MemoryGatewayStartResponse {
                    success: true,
                    gateway_url: Some(g.get_gateway_url()),
                    error: None,
                })
            }
            Err(e) => {
                HttpResponse::Ok().json(MemoryGatewayStartResponse {
                    success: false,
                    gateway_url: None,
                    error: Some(e),
                })
            }
        }
    } else {
        let g = gateway.unwrap();

        // 如果已经在运行，返回成功
        if g.is_running().await {
            return HttpResponse::Ok().json(MemoryGatewayStartResponse {
                success: true,
                gateway_url: Some(g.get_gateway_url()),
                error: None,
            });
        }

        // 启动
        match g.start().await {
            Ok(_) => {
                HttpResponse::Ok().json(MemoryGatewayStartResponse {
                    success: true,
                    gateway_url: Some(g.get_gateway_url()),
                    error: None,
                })
            }
            Err(e) => {
                HttpResponse::Ok().json(MemoryGatewayStartResponse {
                    success: false,
                    gateway_url: None,
                    error: Some(e),
                })
            }
        }
    }
}

/// POST /api/memory-gateway/stop - 停止 Memory Gateway
#[post("/api/memory-gateway/stop")]
pub async fn memory_gateway_stop() -> HttpResponse {
    let gateway = get_memory_gateway();

    if let Some(g) = gateway {
        match g.stop().await {
            Ok(_) => {
                HttpResponse::Ok().json(MemoryGatewayStopResponse {
                    success: true,
                    error: None,
                })
            }
            Err(e) => {
                HttpResponse::Ok().json(MemoryGatewayStopResponse {
                    success: false,
                    error: Some(e),
                })
            }
        }
    } else {
        HttpResponse::Ok().json(MemoryGatewayStopResponse {
            success: false,
            error: Some("Memory Gateway not initialized".to_string()),
        })
    }
}

/// POST /api/memory-gateway/restart - 重启 Memory Gateway
#[post("/api/memory-gateway/restart")]
pub async fn memory_gateway_restart() -> HttpResponse {
    let gateway = get_memory_gateway();

    if let Some(g) = gateway {
        // 先停止
        if let Err(e) = g.stop().await {
            return HttpResponse::Ok().json(MemoryGatewayRestartResponse {
                success: false,
                gateway_url: None,
                error: Some(format!("Stop failed: {}", e)),
            });
        }

        // 等待一下
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;

        // 再启动
        match g.start().await {
            Ok(_) => {
                HttpResponse::Ok().json(MemoryGatewayRestartResponse {
                    success: true,
                    gateway_url: Some(g.get_gateway_url()),
                    error: None,
                })
            }
            Err(e) => {
                HttpResponse::Ok().json(MemoryGatewayRestartResponse {
                    success: false,
                    gateway_url: None,
                    error: Some(format!("Start failed: {}", e)),
                })
            }
        }
    } else {
        HttpResponse::Ok().json(MemoryGatewayRestartResponse {
            success: false,
            gateway_url: None,
            error: Some("Memory Gateway not initialized".to_string()),
        })
    }
}

// ==================== 辅助函数 ====================

/// 构建配置（从 settings 获取 LLM 配置）
fn build_config_from_settings(req: Option<web::Json<MemoryGatewayStartRequest>>) -> MemoryGatewayConfig {
    let default = MemoryGatewayConfig::default();
    let workspace_root = get_workspace_root();

    // 从请求获取端口和 host
    let port = req.as_ref().and_then(|r| r.port).unwrap_or(default.port);
    let host = req.as_ref().and_then(|r| r.host.clone()).unwrap_or(default.host);

    // 从 settings 获取 LLM 配置
    let (llm_base_url, llm_api_key, llm_model) = get_llm_config_from_settings();

    // 日志目录：{workspace}/logs/memory_gateway/
    let log_dir = workspace_root.join("logs").join("memory_gateway");

    MemoryGatewayConfig {
        port,
        host,
        llm_base_url,
        llm_api_key,
        llm_model,
        data_dir: None,
        workspace_root: Some(workspace_root),
        log_dir: Some(log_dir),
    }
}

/// 从 settings 获取 LLM 配置（使用框架的默认模型）
fn get_llm_config_from_settings() -> (String, String, String) {
    

    let workspace_root = get_workspace_root();
    let settings_path = workspace_root.join(".at").join("settings.json");

    if !settings_path.exists() {
        tracing::warn!("[memory_gateway] settings.json not found at {:?}", settings_path);
        return (String::new(), String::new(), String::new());
    }

    let settings = artifacttrace_core::Settings::from_file(&settings_path)
        .map_err(|e| {
            tracing::warn!("[memory_gateway] Failed to load settings: {}", e);
            e
        })
        .ok();

    if let Some(s) = settings {
        // 使用 default_model（格式：provider/modelId）
        if let Some(model_key) = &s.default_model {
            let parts: Vec<&str> = model_key.splitn(2, '/').collect();
            if parts.len() == 2 {
                let provider_name = parts[0];
                let model_id = parts[1];

                if let Some((provider, _model_def)) = s.get_model(provider_name, model_id) {
                    tracing::info!(
                        "[memory_gateway] Using LLM from settings: {} {} (provider: {})",
                        provider.base_url,
                        model_id,
                        provider_name
                    );
                    return (
                        provider.base_url.clone(),
                        provider.api_key.clone(),
                        model_id.to_string(),
                    );
                }
            }
        }

        // 如果没有 default_model，尝试使用第一个 provider 的第一个模型
        for (provider_name, provider) in &s.model_providers {
            if let Some(model) = provider.models.first() {
                tracing::info!(
                    "[memory_gateway] Using first available model: {} {} (provider: {})",
                    provider.base_url,
                    model.id,
                    provider_name
                );
                return (
                    provider.base_url.clone(),
                    provider.api_key.clone(),
                    model.id.clone(),
                );
            }
        }
    }

    (String::new(), String::new(), String::new())
}

/// 检查健康状态
async fn check_health(host: &str, port: u16) -> Option<String> {
    let url = format!("http://{}:{}/health", host, port);
    reqwest::Client::new()
        .get(&url)
        .timeout(std::time::Duration::from_secs(2))
        .send()
        .await
        .ok()
        .and_then(|r| if r.status().is_success() { Some("ok".to_string()) } else { None })
}