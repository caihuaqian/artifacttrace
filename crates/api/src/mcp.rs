//! MCP Server 管理 API
//!
//! 提供 MCP Server 子进程重启功能

use actix_web::{post, web, HttpResponse};
use serde::Serialize;
use artifacttrace_core::config::McpTransportConfig;
use artifacttrace_executor::runner::mcp::manager::get_mcp_manager;
use crate::config::get_settings;

// ==================== 响应类型 ====================

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct McpRestartResponse {
    success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    server_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tools_count: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

// ==================== API 端点 ====================

/// POST /api/mcp/{name}/restart - 重启 stdio 子进程
#[post("/api/mcp/{name}/restart")]
pub async fn mcp_restart(path: web::Path<String>) -> HttpResponse {
    let server_name = path.into_inner();
    tracing::info!("mcp_restart called for server: {}", server_name);

    // 获取配置
    let settings = match get_settings() {
        Some(s) => s,
        None => {
            tracing::warn!("Settings not initialized");
            return HttpResponse::Ok().json(McpRestartResponse {
                success: false,
                server_name: None,
                tools_count: None,
                error: Some("Settings not initialized".to_string()),
            });
        }
    };

    // 查找 server 配置
    let server_config = match settings.get_mcp_server(&server_name) {
        Some(c) => c,
        None => {
            tracing::warn!("Server '{}' not found", server_name);
            return HttpResponse::Ok().json(McpRestartResponse {
                success: false,
                server_name: None,
                tools_count: None,
                error: Some(format!("Server '{}' not found", server_name)),
            });
        }
    };

    // 检查是否是 stdio 类型
    if !matches!(server_config.transport, McpTransportConfig::Stdio { .. }) {
        tracing::warn!("Server '{}' is not stdio type", server_name);
        return HttpResponse::Ok().json(McpRestartResponse {
            success: false,
            server_name: None,
            tools_count: None,
            error: Some("Only stdio servers can be restarted".to_string()),
        });
    }

    // 重启子进程
    let manager = get_mcp_manager();
    match manager.reinitialize_server(&server_name, &settings).await {
        Ok(_) => {
            let tools = manager.get_cached_tools(&server_name).await.unwrap_or_default();
            tracing::info!("Server '{}' restarted with {} tools", server_name, tools.len());
            HttpResponse::Ok().json(McpRestartResponse {
                success: true,
                server_name: Some(server_name),
                tools_count: Some(tools.len()),
                error: None,
            })
        }
        Err(e) => {
            tracing::error!("Failed to restart server '{}': {}", server_name, e);
            HttpResponse::Ok().json(McpRestartResponse {
                success: false,
                server_name: Some(server_name),
                tools_count: None,
                error: Some(e),
            })
        }
    }
}