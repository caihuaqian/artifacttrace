//! Settings 相关方法实现

use crate::ws::message::*;
use crate::config::{get_settings, reload_settings, get_workspace_root};
use artifacttrace_core::Settings;
use serde::Deserialize;

// ============================================================================
// 参数结构
// ============================================================================

/// settings.update 参数
#[derive(Debug, Deserialize)]
struct SettingsUpdateParams {
    #[serde(rename = "defaultModel")]
    default_model: Option<String>,
    api: Option<ApiConfigUpdate>,
    #[serde(rename = "modelProviders")]
    model_providers: Option<serde_json::Value>,
    #[serde(rename = "mcpServers")]
    mcp_servers: Option<serde_json::Value>,
    trace: Option<TraceConfigUpdate>,
    #[serde(rename = "compactKeepRecent")]
    compact_keep_recent: Option<usize>,
    // 多智能体调度配置
    #[serde(rename = "maxAgentDepth")]
    max_agent_depth: Option<u32>,
    #[serde(rename = "maxCallagentPerRun")]
    max_callagent_per_run: Option<u32>,
    #[serde(rename = "runTimeoutSeconds")]
    run_timeout_seconds: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct ApiConfigUpdate {
    host: Option<String>,
    port: Option<u16>,
}

#[derive(Debug, Deserialize)]
struct TraceConfigUpdate {
    #[serde(rename = "textTrunc")]
    text_trunc: Option<usize>,
    #[serde(rename = "toolTrunc")]
    tool_trunc: Option<usize>,
}

// ============================================================================
// 方法处理
// ============================================================================

/// 处理 settings.xxx 方法
pub async fn handle_settings(msg: &ClientMessage) -> ServerMessage {
    match msg.msg_type.as_str() {
        MSG_SETTINGS_GET => handle_settings_get(msg),
        MSG_SETTINGS_UPDATE => handle_settings_update(msg),
        _ => ServerMessage::error_str(&msg.msg_type, msg.id.clone(), ErrorCode::MethodNotFound.as_str(), "Unknown settings method"),
    }
}

/// settings.get - 获取当前配置
fn handle_settings_get(msg: &ClientMessage) -> ServerMessage {
    tracing::info!("=== settings.get START === id={:?}", msg.id);

    match get_settings() {
        Some(settings) => {
            tracing::info!("settings.get: settings found, building MCP status");
            // 构建 MCP server 状态
            let mcp_status = get_mcp_status();

            tracing::info!("settings.get: sending success response");
            ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                "settings": settings_to_json(&settings),
                "mcp_status": mcp_status
            }))
        }
        None => {
            tracing::error!("settings.get: settings not initialized");
            ServerMessage::error(
                &msg.msg_type,
                msg.id.clone(),
                ErrorCode::WorkspaceNotInitialized,
                "Settings not initialized"
            )
        },
    }
}

/// settings.update - 更新配置（部分更新）
fn handle_settings_update(msg: &ClientMessage) -> ServerMessage {
    let params: Result<SettingsUpdateParams, _> = msg.parse_payload();

    match params {
        Ok(p) => {
            // 获取当前 settings
            let mut settings = match get_settings() {
                Some(s) => s,
                None => return ServerMessage::error(
                    &msg.msg_type,
                    msg.id.clone(),
                    ErrorCode::WorkspaceNotInitialized,
                    "Settings not initialized"
                ),
            };

            // 应用更新
            if let Some(default_model) = p.default_model {
                settings.default_model = Some(default_model);
            }

            if let Some(api_update) = p.api {
                if let Some(host) = api_update.host {
                    settings.api.host = host;
                }
                if let Some(port) = api_update.port {
                    settings.api.port = port;
                }
            }

            if let Some(model_providers) = p.model_providers {
                if let Ok(parsed) = serde_json::from_value(model_providers) {
                    settings.model_providers = parsed;
                }
            }

            if let Some(mcp_servers) = p.mcp_servers {
                if let Ok(parsed) = serde_json::from_value(mcp_servers) {
                    settings.mcp_servers = parsed;
                }
            }

            if let Some(trace_update) = p.trace {
                if let Some(text_trunc) = trace_update.text_trunc {
                    settings.trace.text_trunc = text_trunc;
                }
                if let Some(tool_trunc) = trace_update.tool_trunc {
                    settings.trace.tool_trunc = tool_trunc;
                }
            }

            if let Some(compact_keep_recent) = p.compact_keep_recent {
                settings.compact_keep_recent = compact_keep_recent;
            }

            // 多智能体调度配置
            if let Some(max_agent_depth) = p.max_agent_depth {
                settings.max_agent_depth = max_agent_depth;
            }

            if let Some(max_callagent_per_run) = p.max_callagent_per_run {
                settings.max_callagent_per_run = max_callagent_per_run;
            }

            if let Some(run_timeout_seconds) = p.run_timeout_seconds {
                settings.run_timeout_seconds = run_timeout_seconds;
            }

            // 保存到文件
            let workspace_root = get_workspace_root();
            let settings_path = workspace_root.join(".at").join("settings.json");

            match serde_json::to_string_pretty(&settings) {
                Ok(json) => {
                    if let Err(e) = std::fs::write(&settings_path, json) {
                        return ServerMessage::error(
                            &msg.msg_type,
                            msg.id.clone(),
                            ErrorCode::WorkspaceError,
                            &format!("Failed to save settings: {}", e)
                        );
                    }
                }
                Err(e) => {
                    return ServerMessage::error(
                        &msg.msg_type,
                        msg.id.clone(),
                        ErrorCode::InternalError,
                        &format!("Failed to serialize settings: {}", e)
                    );
                }
            }

            // 触发热更新
            if let Err(e) = reload_settings() {
                tracing::error!("Failed to reload settings after update: {}", e);
                // 不返回错误，因为文件已保存成功
            }

            ServerMessage::success(&msg.msg_type, msg.id.clone(), serde_json::json!({
                "settings": settings_to_json(&settings),
                "success": true
            }))
        }
        Err(_) => ServerMessage::error(
            &msg.msg_type,
            msg.id.clone(),
            ErrorCode::InvalidParams,
            "Invalid parameters"
        ),
    }
}

// ============================================================================
// 辅助函数
// ============================================================================

/// Settings 转 JSON（隐藏敏感信息）
fn settings_to_json(settings: &Settings) -> serde_json::Value {
    // 隐藏 API Key 的中间部分
    let mut model_providers = serde_json::Map::new();
    for (name, provider) in &settings.model_providers {
        let mut provider_json = serde_json::to_value(provider).unwrap_or(serde_json::Value::Null);
        if let Some(obj) = provider_json.as_object_mut() {
            if let Some(api_key) = obj.get("apiKey").and_then(|v| v.as_str()) {
                // 保留前4位和后4位
                let masked = if api_key.len() > 8 {
                    format!("{}****{}", &api_key[..4], &api_key[api_key.len()-4..])
                } else {
                    "****".to_string()
                };
                obj.insert("apiKey".to_string(), serde_json::Value::String(masked));
            }
        }
        model_providers.insert(name.clone(), provider_json);
    }

    serde_json::json!({
        "token": settings.token,
        "workspacePath": settings.workspace_path,
        "defaultModel": settings.default_model,
        "api": settings.api,
        "modelProviders": model_providers,
        "mcpServers": settings.mcp_servers,
        "trace": settings.trace,
        "compactKeepRecent": settings.compact_keep_recent,
        "maxAgentDepth": settings.max_agent_depth,
        "maxCallagentPerRun": settings.max_callagent_per_run,
        "runTimeoutSeconds": settings.run_timeout_seconds
    })
}

/// 获取 MCP servers 状态
fn get_mcp_status() -> serde_json::Value {
    use artifacttrace_executor::mcp::manager::get_mcp_manager;

    // 使用 try_read 避免阻塞
    let _manager = get_mcp_manager();
    let rt = tokio::runtime::Handle::try_current();

    if rt.is_err() {
        return serde_json::Value::Object(Default::default());
    }

    // 在同步上下文中获取 server 列表很困难，这里简化处理
    // 实际使用时应该在前端通过异步方式获取
    serde_json::Value::Object(Default::default())
}