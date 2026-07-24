//! Settings 相关方法实现

use crate::config::{get_settings, get_workspace_root, reload_settings};

use crate::ws::message::*;
use artifacttrace_core::{FileMemoryProfile, Settings};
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
    #[serde(rename = "fileMemory")]
    file_memory: Option<FileMemoryConfigUpdate>,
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

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FileMemoryConfigUpdate {
    enabled: Option<bool>,
    facets: Option<bool>,
    profile: Option<FileMemoryProfile>,
    model: Option<String>,
    max_facets: Option<usize>,
    max_recent: Option<usize>,
}

// ============================================================================
// 方法处理
// ============================================================================

/// 处理 settings.xxx 方法
pub async fn handle_settings(msg: &ClientMessage) -> ServerMessage {
    match msg.msg_type.as_str() {
        MSG_SETTINGS_GET => handle_settings_get(msg),
        MSG_SETTINGS_UPDATE => handle_settings_update(msg),
        _ => ServerMessage::error_str(
            &msg.msg_type,
            msg.id.clone(),
            ErrorCode::MethodNotFound.as_str(),
            "Unknown settings method",
        ),
    }
}

/// settings.get - 获取当前配置（从文件读取）
fn handle_settings_get(msg: &ClientMessage) -> ServerMessage {
    tracing::info!("=== settings.get START === id={:?}", msg.id);

    // 从文件读取最新的 settings
    let workspace_root = get_workspace_root();
    let settings_path = workspace_root.join(".at").join("settings.json");

    match Settings::from_file(&settings_path) {
        Ok(settings) => {
            tracing::info!("settings.get: settings loaded from file, building MCP status");

            // 同步更新内存中的全局配置
            if let Err(e) = reload_settings() {
                tracing::warn!("settings.get: failed to reload global settings: {}", e);
            }

            // 构建 MCP server 状态
            let mcp_status = get_mcp_status();

            tracing::info!("settings.get: sending success response");
            ServerMessage::success(
                &msg.msg_type,
                msg.id.clone(),
                serde_json::json!({
                "settings": settings_to_json(&settings),
                    "mcp_status": mcp_status,
                    "fileMemoryRestartRequiredOnUpdate": true
                }),
            )
        }
        Err(e) => {
            tracing::error!("settings.get: failed to load settings from file: {}", e);
            ServerMessage::error(
                &msg.msg_type,
                msg.id.clone(),
                ErrorCode::WorkspaceError,
                &format!("Failed to load settings: {}", e),
            )
        }
    }
}

/// settings.update - 更新配置（部分更新）
fn handle_settings_update(msg: &ClientMessage) -> ServerMessage {
    let params: Result<SettingsUpdateParams, _> = msg.parse_payload();

    match params {
        Ok(p) => {
            let restart_required = restart_required(&p);
            // 获取当前 settings
            let mut settings = match get_settings() {
                Some(s) => s,
                None => {
                    return ServerMessage::error(
                        &msg.msg_type,
                        msg.id.clone(),
                        ErrorCode::WorkspaceNotInitialized,
                        "Settings not initialized",
                    )
                }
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

            if let Some(file_memory) = p.file_memory {
                apply_file_memory_update(&mut settings.file_memory, file_memory);
                if let Err(error) = validate_file_memory_config(&settings.file_memory) {
                    return ServerMessage::error(
                        &msg.msg_type,
                        msg.id.clone(),
                        ErrorCode::InvalidParams,
                        &error,
                    );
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
                            &format!("Failed to save settings: {}", e),
                        );
                    }
                }
                Err(e) => {
                    return ServerMessage::error(
                        &msg.msg_type,
                        msg.id.clone(),
                        ErrorCode::InternalError,
                        &format!("Failed to serialize settings: {}", e),
                    );
                }
            }

            // Reload settings used by components that support it. The existing
            // file-memory service intentionally keeps its startup snapshot.
            if let Err(e) = reload_settings() {
                tracing::error!("Failed to reload settings after update: {}", e);
                // 不返回错误，因为文件已保存成功
            }
            if restart_required {
                tracing::warn!(
                    "fileMemory or modelProviders settings were saved but require a service restart to take effect"
                );
            }

            ServerMessage::success(
                &msg.msg_type,
                msg.id.clone(),
                settings_update_payload(&settings, restart_required),
            )
        }
        Err(_) => ServerMessage::error(
            &msg.msg_type,
            msg.id.clone(),
            ErrorCode::InvalidParams,
            "Invalid parameters",
        ),
    }
}

// ============================================================================
// 辅助函数
// ============================================================================

fn restart_required(update: &SettingsUpdateParams) -> bool {
    update.file_memory.is_some() || update.model_providers.is_some()
}

fn validate_file_memory_config(
    config: &artifacttrace_core::FileMemoryConfig,
) -> Result<(), String> {
    if config.max_recent == 0 {
        return Err("fileMemory.maxRecent must be at least 1".to_string());
    }
    Ok(())
}

fn apply_file_memory_update(
    config: &mut artifacttrace_core::FileMemoryConfig,
    update: FileMemoryConfigUpdate,
) {
    if let Some(value) = update.enabled {
        config.enabled = value;
    }
    if let Some(value) = update.facets {
        config.facets = value;
    }
    if let Some(value) = update.profile {
        config.profile = value;
    }
    if let Some(value) = update.model {
        config.model = value;
    }
    if let Some(value) = update.max_facets {
        config.max_facets = value;
    }
    if let Some(value) = update.max_recent {
        config.max_recent = value;
    }
}

fn settings_update_payload(settings: &Settings, restart_required: bool) -> serde_json::Value {
    serde_json::json!({
        "settings": settings_to_json(settings),
        "success": true,
        "restartRequired": restart_required
    })
}

/// Settings 转 JSON（不再隐藏 API Key）
/// 用户自己粘贴的 Key，没必要遮蔽
fn settings_to_json(settings: &Settings) -> serde_json::Value {
    serde_json::json!({
        "token": settings.token,
        "workspacePath": settings.workspace_path,
        "defaultModel": settings.default_model,
        "api": settings.api,
        "modelProviders": settings.model_providers,
        "mcpServers": settings.mcp_servers,
        "trace": settings.trace,
        "fileMemory": settings.file_memory,
        "compactKeepRecent": settings.compact_keep_recent,
        "maxAgentDepth": settings.max_agent_depth,
        "maxCallagentPerRun": settings.max_callagent_per_run,
        "runTimeoutSeconds": settings.run_timeout_seconds
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_memory_update_is_partial() {
        let mut config = artifacttrace_core::FileMemoryConfig::default();
        apply_file_memory_update(
            &mut config,
            FileMemoryConfigUpdate {
                enabled: Some(true),
                facets: None,
                profile: Some(FileMemoryProfile::Literature),
                model: Some("local/summary".into()),
                max_facets: None,
                max_recent: Some(3),
            },
        );
        assert!(config.enabled);
        assert!(config.facets);
        assert_eq!(config.profile, FileMemoryProfile::Literature);
        assert_eq!(config.model, "local/summary");
        assert_eq!(config.max_facets, 8);
        assert_eq!(config.max_recent, 3);
    }

    #[test]
    fn file_memory_update_rejects_zero_recent_window() {
        let update: FileMemoryConfigUpdate =
            serde_json::from_value(serde_json::json!({ "maxRecent": 0 })).unwrap();
        let mut config = artifacttrace_core::FileMemoryConfig::default();
        apply_file_memory_update(&mut config, update);
        assert!(validate_file_memory_config(&config).is_err());
    }

    #[test]
    fn manual_settings_json_contains_file_memory_contract() {
        let mut settings = Settings::default();
        settings.file_memory.enabled = true;
        settings.file_memory.profile = FileMemoryProfile::Literature;
        settings.file_memory.model = "local/summary".into();
        let json = settings_to_json(&settings);
        assert_eq!(json["fileMemory"]["enabled"], true);
        assert_eq!(json["fileMemory"]["profile"], "literature");
        assert_eq!(json["fileMemory"]["model"], "local/summary");
        assert!(json["fileMemory"].get("reasoningEffort").is_none());
        assert_eq!(json["fileMemory"]["maxRecent"], 16);
        assert!(json["fileMemory"].get("summaryMaxTokens").is_none());
    }

    #[test]
    fn startup_snapshot_updates_require_restart() {
        let file_memory: SettingsUpdateParams = serde_json::from_value(serde_json::json!({
            "fileMemory": { "maxFacets": 2 }
        }))
        .unwrap();
        let model_providers: SettingsUpdateParams = serde_json::from_value(serde_json::json!({
            "modelProviders": {}
        }))
        .unwrap();
        let live_update: SettingsUpdateParams = serde_json::from_value(serde_json::json!({
            "compactKeepRecent": 3
        }))
        .unwrap();

        assert!(restart_required(&file_memory));
        assert!(restart_required(&model_providers));
        assert!(!restart_required(&live_update));
    }

    #[test]
    fn settings_update_payload_reports_restart_requirement() {
        let settings = Settings::default();
        assert_eq!(
            settings_update_payload(&settings, true)["restartRequired"],
            true
        );
        assert_eq!(
            settings_update_payload(&settings, false)["restartRequired"],
            false
        );
    }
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
