//! 常驻服务配置管理
//!
//! 提供 persistent_services.json 的读写和 API handlers
//! 调度启动/停止逻辑到下游模块: chrome.rs, manager.rs, daemon.rs

use actix_web::{web, HttpResponse};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::{OnceLock, RwLock};

use artifacttrace_core::config::{
    PersistentServiceConfig, PersistentServiceType, PersistentServicesConfig,
};

/// 全局配置实例
static PERSISTENT_SERVICES: OnceLock<RwLock<(PersistentServicesConfig, PathBuf)>> = OnceLock::new();

// ============================================================================
// 配置文件读写
// ============================================================================

/// 获取配置文件路径: {workspace_root}/.at/persistent_services.json
pub fn get_persistent_services_path() -> PathBuf {
    let workspace_root = crate::config::get_workspace_root();
    workspace_root.join(".at").join("persistent_services.json")
}

/// 加载配置（不存在则返回默认空配置）
pub fn load_persistent_services() -> Result<PersistentServicesConfig, String> {
    let path = get_persistent_services_path();

    if !path.exists() {
        tracing::info!("persistent_services.json not found, using default empty config");
        return Ok(PersistentServicesConfig::default());
    }

    let content = std::fs::read_to_string(&path)
        .map_err(|e| format!("Failed to read persistent_services.json: {}", e))?;

    let config: PersistentServicesConfig = serde_json::from_str(&content)
        .map_err(|e| format!("Failed to parse persistent_services.json: {}", e))?;

    // 缓存到全局
    if PERSISTENT_SERVICES.get().is_none() {
        PERSISTENT_SERVICES
            .set(RwLock::new((config.clone(), path)))
            .ok();
    }

    Ok(config)
}

/// 保存配置
pub fn save_persistent_services(config: &PersistentServicesConfig) -> Result<(), String> {
    let path = get_persistent_services_path();

    // 确保 .at 目录存在
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create .at directory: {}", e))?;
    }

    let content = serde_json::to_string_pretty(config)
        .map_err(|e| format!("Failed to serialize persistent_services.json: {}", e))?;

    std::fs::write(&path, content)
        .map_err(|e| format!("Failed to write persistent_services.json: {}", e))?;

    tracing::info!(
        "Saved persistent_services.json with {} services",
        config.services.len()
    );

    // 更新缓存
    if let Some(guard) = PERSISTENT_SERVICES.get() {
        if let Ok(mut write_guard) = guard.write() {
            write_guard.0 = config.clone();
        }
    }

    Ok(())
}

/// 获取缓存的配置
pub fn get_cached_config() -> Option<PersistentServicesConfig> {
    PERSISTENT_SERVICES.get()?.read().ok().map(|g| g.0.clone())
}

/// 获取单个服务配置
pub fn get_service(name: &str) -> Option<PersistentServiceConfig> {
    let config = get_cached_config()?;
    config.services.iter().find(|s| s.name == name).cloned()
}

/// 添加服务配置
pub fn add_service(service: PersistentServiceConfig) -> Result<(), String> {
    let mut config = load_persistent_services()?;

    // 检查名称是否已存在
    if config.services.iter().any(|s| s.name == service.name) {
        return Err(format!("Service '{}' already exists", service.name));
    }

    config.services.push(service);
    save_persistent_services(&config)?;

    Ok(())
}

/// 更新服务配置
pub fn update_service(name: &str, service: PersistentServiceConfig) -> Result<(), String> {
    let mut config = load_persistent_services()?;

    let idx = config
        .services
        .iter()
        .position(|s| s.name == name)
        .ok_or_else(|| format!("Service '{}' not found", name))?;

    config.services[idx] = service;
    save_persistent_services(&config)?;

    Ok(())
}

/// 删除服务配置
pub fn delete_service(name: &str) -> Result<(), String> {
    let mut config = load_persistent_services()?;

    let idx = config
        .services
        .iter()
        .position(|s| s.name == name)
        .ok_or_else(|| format!("Service '{}' not found", name))?;

    config.services.remove(idx);
    save_persistent_services(&config)?;

    Ok(())
}

/// 从 settings.json 迁移 MCP servers 到 persistent_services.json
///
/// 只在 persistent_services.json 不存在时执行迁移
pub fn migrate_from_settings() -> Result<bool, String> {
    let ps_path = get_persistent_services_path();

    // 如果 persistent_services.json 已存在，不迁移
    if ps_path.exists() {
        tracing::debug!("persistent_services.json exists, skipping migration");
        return Ok(false);
    }

    // 加载 settings.json
    let settings_path = crate::config::get_settings_path();
    if !settings_path.exists() {
        tracing::debug!("settings.json not found, skipping migration");
        return Ok(false);
    }

    let settings_content = std::fs::read_to_string(&settings_path)
        .map_err(|e| format!("Failed to read settings.json: {}", e))?;

    let settings: artifacttrace_core::config::Settings = serde_json::from_str(&settings_content)
        .map_err(|e| format!("Failed to parse settings.json: {}", e))?;

    // 获取 MCP servers
    let mcp_servers = settings.get_enabled_mcp_servers();
    if mcp_servers.is_empty() {
        tracing::debug!("No MCP servers in settings.json, skipping migration");
        return Ok(false);
    }

    tracing::info!(
        "Migrating {} MCP servers from settings.json to persistent_services.json",
        mcp_servers.len()
    );

    // 转换为 PersistentServiceConfig
    let services: Vec<PersistentServiceConfig> = mcp_servers
        .iter()
        .map(|s| {
            let (service_type, command, args, env, url) = match &s.transport {
                artifacttrace_core::config::McpTransportConfig::Stdio { command, args, env } => (
                    PersistentServiceType::McpStdio,
                    Some(command.clone()),
                    args.clone(),
                    env.clone(),
                    None,
                ),
                artifacttrace_core::config::McpTransportConfig::Http { url } => (
                    PersistentServiceType::McpHttp,
                    None,
                    Vec::new(),
                    std::collections::HashMap::new(),
                    Some(url.clone()),
                ),
            };

            PersistentServiceConfig {
                name: s.name.clone(),
                service_type,
                command,
                args,
                env,
                path: None,
                task_id: None,
                port: None,
                url,
                auto_start: s.enabled,
                description: None,
                workdir: None,
                init_timeout_seconds: s.init_timeout_seconds,
                timeout_seconds: s.timeout_seconds,
            }
        })
        .collect();

    // 保存到 persistent_services.json
    let config = PersistentServicesConfig {
        version: 1,
        services,
    };

    save_persistent_services(&config)?;

    tracing::info!(
        "Migration completed: {} MCP servers migrated",
        config.services.len()
    );
    Ok(true)
}

/// 初始化配置（在启动时调用）
pub fn init_persistent_services() -> Result<PersistentServicesConfig, String> {
    // 先尝试迁移
    match migrate_from_settings() {
        Ok(true) => tracing::info!("Migrated MCP servers from settings.json"),
        Ok(false) => tracing::debug!("No migration needed"),
        Err(e) => tracing::warn!("Migration failed: {}", e),
    }

    load_persistent_services()
}

// ============================================================================
// API Response Types
// ============================================================================

/// 服务状态响应
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceStatusResponse {
    pub name: String,
    #[serde(rename = "type")]
    pub service_type: String,
    pub status: String, // "running", "stopped", "configured"
    pub pid: Option<u32>,
    #[serde(rename = "autoStart")]
    pub auto_start: bool,
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_context_id: Option<String>,
}

impl From<PersistentServiceConfig> for ServiceStatusResponse {
    fn from(config: PersistentServiceConfig) -> Self {
        // 查询运行状态
        let (status, pid, tool_context_id) = get_service_runtime_status(&config.name);

        Self {
            name: config.name,
            service_type: config.service_type.to_string(),
            status,
            pid,
            auto_start: config.auto_start,
            description: config.description,
            command: config.command,
            args: config.args,
            path: config.path,
            port: config.port,
            url: config.url,
            tool_context_id,
        }
    }
}

/// 获取服务运行时状态
fn get_service_runtime_status(name: &str) -> (String, Option<u32>, Option<String>) {
    use artifacttrace_executor::get_tool_context_registry;

    let registry = get_tool_context_registry();
    if let Some(reg) = registry {
        // 查找匹配的 ToolContext
        let contexts = reg.list_running();
        for ctx in contexts {
            if ctx.persistent_name.as_ref() == Some(&name.to_string()) {
                return (
                    "running".to_string(),
                    ctx.pid,
                    Some(ctx.tool_context_id.clone()),
                );
            }
        }
    }

    ("stopped".to_string(), None, None)
}

// ============================================================================
// API Handlers
// ============================================================================

/// GET /api/persistent-services - 获取所有服务
#[actix_web::get("/api/persistent-services")]
pub async fn list_services() -> HttpResponse {
    match load_persistent_services() {
        Ok(config) => {
            let services: Vec<ServiceStatusResponse> = config
                .services
                .iter()
                .map(|s| ServiceStatusResponse::from(s.clone()))
                .collect();
            HttpResponse::Ok().json(services)
        }
        Err(e) => HttpResponse::InternalServerError().json(serde_json::json!({
            "error": e
        })),
    }
}

/// GET /api/persistent-services/{name} - 获取单个服务
#[actix_web::get("/api/persistent-services/{name}")]
pub async fn get_service_handler(name: web::Path<String>) -> HttpResponse {
    let name = name.into_inner();

    match get_service(&name) {
        Some(config) => HttpResponse::Ok().json(ServiceStatusResponse::from(config)),
        None => HttpResponse::NotFound().json(serde_json::json!({
            "error": format!("Service '{}' not found", name)
        })),
    }
}

/// POST /api/persistent-services - 添加服务
#[actix_web::post("/api/persistent-services")]
pub async fn add_service_handler(body: web::Json<PersistentServiceConfig>) -> HttpResponse {
    let service = body.into_inner();

    tracing::info!("POST /api/persistent-services: adding service name={}, type={}, auto_start={}, path={:?}, workdir={:?}",
        service.name, service.service_type, service.auto_start, service.path, service.workdir);

    match add_service(service.clone()) {
        Ok(()) => {
            tracing::info!("Service '{}' added successfully to config", service.name);
            HttpResponse::Ok().json(serde_json::json!({
                "success": true,
                "name": service.name
            }))
        }
        Err(e) => {
            tracing::error!("Failed to add service '{}': {}", service.name, e);
            HttpResponse::BadRequest().json(serde_json::json!({
                "error": e
            }))
        }
    }
}

/// PUT /api/persistent-services/{name} - 更新服务
#[actix_web::put("/api/persistent-services/{name}")]
pub async fn update_service_handler(
    name: web::Path<String>,
    body: web::Json<PersistentServiceConfig>,
) -> HttpResponse {
    let name = name.into_inner();
    let service = body.into_inner();

    // 确保名称匹配
    let updated_service = PersistentServiceConfig {
        name: name.clone(),
        ..service
    };

    match update_service(&name, updated_service) {
        Ok(()) => HttpResponse::Ok().json(serde_json::json!({
            "success": true
        })),
        Err(e) => HttpResponse::BadRequest().json(serde_json::json!({
            "error": e
        })),
    }
}

/// DELETE /api/persistent-services/{name} - 删除服务
#[actix_web::delete("/api/persistent-services/{name}")]
pub async fn delete_service_handler(name: web::Path<String>) -> HttpResponse {
    let name = name.into_inner();

    match delete_service(&name) {
        Ok(()) => HttpResponse::Ok().json(serde_json::json!({
            "success": true
        })),
        Err(e) => HttpResponse::BadRequest().json(serde_json::json!({
            "error": e
        })),
    }
}

/// POST /api/persistent-services/{name}/start - 启动服务
#[actix_web::post("/api/persistent-services/{name}/start")]
pub async fn start_service_handler(name: web::Path<String>) -> HttpResponse {
    let name = name.into_inner();
    tracing::info!("POST /api/persistent-services/{}/start", name);

    match start_service(&name).await {
        Ok((tool_context_id, pid)) => {
            tracing::info!(
                "Service '{}' started successfully: tool_context_id={}, pid={:?}",
                name,
                tool_context_id,
                pid
            );
            HttpResponse::Ok().json(serde_json::json!({
                "success": true,
                "toolContextId": tool_context_id,
                "pid": pid
            }))
        }
        Err(e) => {
            tracing::error!("Failed to start service '{}': {}", name, e);
            HttpResponse::BadRequest().json(serde_json::json!({
                "error": e
            }))
        }
    }
}

/// POST /api/persistent-services/{name}/stop - 停止服务
#[actix_web::post("/api/persistent-services/{name}/stop")]
pub async fn stop_service_handler(name: web::Path<String>) -> HttpResponse {
    let name = name.into_inner();

    match stop_service(&name).await {
        Ok(()) => HttpResponse::Ok().json(serde_json::json!({
            "success": true
        })),
        Err(e) => HttpResponse::BadRequest().json(serde_json::json!({
            "error": e
        })),
    }
}

// ============================================================================
// Service Start/Stop Logic - 调度到下游模块
// ============================================================================

/// 启动服务 - 调度到下游模块
pub async fn start_service(name: &str) -> Result<(String, Option<u32>), String> {
    let config = get_service(name).ok_or_else(|| format!("Service '{}' not found", name))?;

    tracing::info!("Starting service: {} (type: {})", name, config.service_type);

    match config.service_type {
        PersistentServiceType::McpStdio => start_mcp_stdio(&config).await,
        PersistentServiceType::McpHttp => start_mcp_http(&config).await,
        PersistentServiceType::Chrome => start_chrome(&config).await,
        PersistentServiceType::Daemon => start_daemon(&config).await,
        PersistentServiceType::Script => start_daemon(&config).await, // script 也用 daemon 处理
    }
}

/// 启动 Daemon/Script 服务 - 使用 PTY 执行，关联 taskId
async fn start_daemon(config: &PersistentServiceConfig) -> Result<(String, Option<u32>), String> {
    tracing::info!(
        "start_daemon: name={}, command={:?}, path={:?}, workdir={:?}, task_id={:?}",
        config.name,
        config.command,
        config.path,
        config.workdir,
        config.task_id
    );

    let workspace_root = crate::config::get_workspace_root();

    // 确定 command：优先使用 command 字段，否则用 path
    let command = config
        .command
        .clone()
        .or(config.path.clone())
        .ok_or_else(|| "Daemon service requires 'command' or 'path' field".to_string())?;

    // 解析工作目录
    let working_dir = if let Some(wd) = &config.workdir {
        workspace_root.join(wd)
    } else {
        workspace_root.clone()
    };

    // taskId: 优先使用显式 taskId，否则从 workdir 提取
    let task_id = config
        .task_id
        .clone()
        .or_else(|| extract_task_id_from_workdir(&config.workdir));

    // 构建完整命令路径（如果 command 是相对路径）
    let full_command = if command.contains('/') || command.contains('\\') {
        // 相对路径，相对于 workdir
        working_dir.join(&command).to_string_lossy().to_string()
    } else {
        // 可能是脚本名或系统命令
        if working_dir.join(&command).exists() {
            working_dir.join(&command).to_string_lossy().to_string()
        } else {
            command.clone()
        }
    };

    // 构建 shell 命令
    let args_str = config
        .args
        .iter()
        .map(|a| {
            if a.contains(' ') || a.contains('"') {
                format!("\"{}\"", a.replace('"', "\\\""))
            } else {
                a.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ");

    let shell_cmd = if args_str.is_empty() {
        full_command.clone()
    } else {
        format!("{} {}", full_command, args_str)
    };

    tracing::info!(
        "start_daemon: shell_cmd={}, working_dir={}, task_id={:?}",
        shell_cmd,
        working_dir.display(),
        task_id
    );

    // 使用 PTY 执行（像 ShellTool）
    use artifacttrace_executor::external_loop::execute_with_pty;
    use artifacttrace_executor::get_tool_context_registry;
    use artifacttrace_executor::tool_context::{ProcessSourceType, ToolContext};
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;

    let tool_context_id = format!("daemon_{}", uuid::Uuid::new_v4());
    let cancel_flag = Arc::new(AtomicBool::new(false));

    // 启动 PTY 进程
    let result = execute_with_pty(
        &shell_cmd,
        &working_dir,
        Some(workspace_root.as_path()),
        config.timeout_seconds,
        "", // run_id
        "", // agent_id
        task_id.as_deref().unwrap_or(""),
        &tool_context_id,
        None, // output_callback
        Arc::clone(&cancel_flag),
    )
    .await;

    match result {
        Ok(Some(_status)) => {
            tracing::info!("start_daemon: PTY process started, task_id={:?}", task_id);

            // 注册到 ToolContextRegistry
            if let Some(reg) = get_tool_context_registry() {
                // 创建 cancel_callback - 需要移动 name 到闭包中
                let name_for_cb = config.name.clone();
                let cancel_cb = Arc::new(move |_p: u32| {
                    tracing::info!("Daemon cancel_callback triggered for {}", name_for_cb);
                });

                let ctx = ToolContext {
                    id: tool_context_id.clone(),
                    source_type: ProcessSourceType::Daemon,
                    pid: std::sync::Mutex::new(None),
                    workspace_root: workspace_root.clone(),
                    persistent: true,
                    persistent_name: Some(config.name.clone()),
                    tool_call_id: format!("daemon_{}", config.name),
                    tool_name: config.name.clone(),
                    status: std::sync::Mutex::new(artifacttrace_core::ToolCallStatus::Running),
                    start_time: std::time::Instant::now(),
                    start_timestamp_ms: std::time::SystemTime::now()
                        .duration_since(std::time::SystemTime::UNIX_EPOCH)
                        .unwrap()
                        .as_millis() as u64,
                    cancel_flag: Arc::clone(&cancel_flag),
                    switch_to_background_flag: Arc::new(std::sync::atomic::AtomicBool::new(true)),
                    cancel_callback: Some(Arc::clone(&cancel_cb) as Arc<dyn Fn(u32) + Send + Sync>),
                    output_head: std::sync::Mutex::new(String::new()),
                    output_tail: std::sync::Mutex::new(std::collections::VecDeque::new()),
                    total_output_bytes: std::sync::Mutex::new(0),
                    error: std::sync::Mutex::new(None),
                    result: std::sync::Mutex::new(None),
                    input_file_refs: std::sync::Mutex::new(Vec::new()),
                    output_file_refs: std::sync::Mutex::new(Vec::new()),
                    modified_file_refs: std::sync::Mutex::new(Vec::new()),
                    command: Some(shell_cmd.clone()),
                    arguments: Some(serde_json::json!({"args": config.args})),
                    permit: None,
                    run_id: String::new(),
                    agent_id: String::new(),
                    task_id: task_id.clone(),
                    task_dir: Some(working_dir.clone()),
                    depth: 0,
                    max_agent_depth: 4,
                    root_run_id: None,
                    history_mode: None,
                    ui_context: None,
                    mode: None,
                    injection_plan: None,
                    event_callback: None,
                };
                let ctx_arc = reg.register_sync(ctx);
                tracing::info!(
                    "start_daemon: registered to ToolContextRegistry: id={}, task_id={:?}",
                    ctx_arc.id,
                    task_id
                );
            }
            Ok((tool_context_id, None))
        }
        Ok(None) => {
            tracing::warn!("start_daemon: PTY process exited immediately");
            Err("Daemon exited immediately".to_string())
        }
        Err(e) => {
            tracing::error!("start_daemon: PTY execution failed: {}", e);
            Err(format!("Daemon execution failed: {}", e))
        }
    }
}

/// 从 workdir 提取 task_id: tasks/{taskId}/xxx → taskId
fn extract_task_id_from_workdir(workdir: &Option<String>) -> Option<String> {
    if let Some(wd) = workdir {
        let parts: Vec<&str> = wd.split('/').collect();
        if parts.len() >= 2 && parts[0] == "tasks" {
            Some(parts[1].to_string())
        } else {
            None
        }
    } else {
        None
    }
}

/// 启动 MCP stdio 服务 - 调用 McpManager
async fn start_mcp_stdio(
    config: &PersistentServiceConfig,
) -> Result<(String, Option<u32>), String> {
    use artifacttrace_core::config::{McpServerConfig, McpTransportConfig};
    use artifacttrace_executor::mcp::get_mcp_manager;

    let mcp_config = McpServerConfig {
        name: config.name.clone(),
        transport: McpTransportConfig::Stdio {
            command: config.command.clone().unwrap_or_default(),
            args: config.args.clone(),
            env: config.env.clone(),
        },
        enabled: true,
        init_timeout_seconds: config.init_timeout_seconds,
        timeout_seconds: config.timeout_seconds,
    };

    let manager = get_mcp_manager();

    let workspace_root = Some(
        crate::config::get_workspace_root()
            .to_string_lossy()
            .to_string(),
    );

    // 使用 add_server 方法添加服务器
    manager
        .add_server(&mcp_config, workspace_root)
        .await
        .map_err(|e| format!("Failed to start MCP stdio server: {}", e))?;

    // 获取运行状态
    let (_status, pid, tool_context_id) = get_service_runtime_status(&config.name);

    Ok((
        tool_context_id.unwrap_or_else(|| format!("mcp_stdio_{}", uuid::Uuid::new_v4())),
        pid,
    ))
}

/// 启动 MCP HTTP 服务（无进程）- 调用 McpManager
async fn start_mcp_http(config: &PersistentServiceConfig) -> Result<(String, Option<u32>), String> {
    use artifacttrace_core::config::{McpServerConfig, McpTransportConfig};
    use artifacttrace_executor::mcp::get_mcp_manager;

    let mcp_config = McpServerConfig {
        name: config.name.clone(),
        transport: McpTransportConfig::Http {
            url: config.url.clone().unwrap_or_default(),
        },
        enabled: true,
        init_timeout_seconds: config.init_timeout_seconds,
        timeout_seconds: config.timeout_seconds,
    };

    let manager = get_mcp_manager();

    // HTTP 无进程，workspace_root 不需要
    manager
        .add_server(&mcp_config, None)
        .await
        .map_err(|e| format!("Failed to start MCP HTTP server: {}", e))?;

    let tool_context_id = format!("mcp_http_{}", config.name);

    Ok((tool_context_id, None))
}

/// 启动 Chrome 服务 - 调用 chrome.rs
async fn start_chrome(config: &PersistentServiceConfig) -> Result<(String, Option<u32>), String> {
    let port = config.port.unwrap_or(9222);
    let workspace_root = crate::config::get_workspace_root();

    // 获取配置中的 Chrome 路径（如果有）
    let chrome_path_override = config.command.as_deref();

    // 调用 chrome 模块的启动逻辑
    let (tool_context_id, _initial_pid) =
        crate::chrome::start_chrome_process(port, &workspace_root, chrome_path_override)?;

    // 等待 Chrome 启动并检测端口 (最多等待 3 秒)
    let mut is_running = false;
    for i in 1..=6 {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        let (running, _) = crate::chrome::check_chrome_port(port).await;
        if running {
            is_running = true;
            tracing::info!("Chrome detected on port {} after {}ms", port, i * 500);
            break;
        }
    }

    if is_running {
        // 通过端口检测 PID
        let detected_pid = crate::chrome::get_chrome_pid(port).await;

        // 注册到 ToolContextRegistry
        use artifacttrace_executor::get_tool_context_registry;
        use artifacttrace_executor::tool_context::{ProcessSourceType, ToolContext};
        use std::sync::{Arc, Mutex};

        let registry = get_tool_context_registry();
        if let Some(reg) = registry {
            // 创建 cancel_callback 来 kill 进程
            let cancel_cb = Arc::new(|pid: u32| {
                tracing::info!("Chrome cancel_callback: killing PID {}", pid);
                #[cfg(unix)]
                {
                    let _ = std::process::Command::new("kill")
                        .arg("-9")
                        .arg(pid.to_string())
                        .output();
                }
                #[cfg(not(unix))]
                {
                    let _ = std::process::Command::new("taskkill")
                        .args(["/F", "/PID", &pid.to_string()])
                        .output();
                }
            });

            let ctx = ToolContext {
                id: tool_context_id.clone(),
                source_type: ProcessSourceType::Chrome,
                pid: Mutex::new(detected_pid),
                workspace_root: workspace_root.clone(),
                persistent: true,
                persistent_name: Some(config.name.clone()),
                // 其他必要字段
                tool_call_id: format!("chrome_{}", config.name),
                tool_name: "chrome".to_string(),
                status: Mutex::new(artifacttrace_core::ToolCallStatus::Running),
                start_time: std::time::Instant::now(),
                start_timestamp_ms: std::time::SystemTime::now()
                    .duration_since(std::time::SystemTime::UNIX_EPOCH)
                    .unwrap()
                    .as_millis() as u64,
                cancel_flag: Arc::new(std::sync::atomic::AtomicBool::new(false)),
                switch_to_background_flag: Arc::new(std::sync::atomic::AtomicBool::new(false)),
                cancel_callback: detected_pid
                    .map(|_p| Arc::clone(&cancel_cb) as Arc<dyn Fn(u32) + Send + Sync>),
                output_head: Mutex::new(String::new()),
                output_tail: Mutex::new(std::collections::VecDeque::new()),
                total_output_bytes: Mutex::new(0),
                error: Mutex::new(None),
                result: Mutex::new(None),
                input_file_refs: Mutex::new(Vec::new()),
                output_file_refs: Mutex::new(Vec::new()),
                modified_file_refs: Mutex::new(Vec::new()),
                command: None,
                arguments: None,
                permit: None,
                run_id: String::new(),
                agent_id: String::new(),
                task_id: None,
                task_dir: None,
                depth: 0,
                max_agent_depth: 4,
                root_run_id: None,
                history_mode: None,
                ui_context: None,
                mode: None,
                injection_plan: None,
                event_callback: None,
            };
            let ctx_arc = reg.register_sync(ctx);
            tracing::info!(
                "Registered Chrome '{}' to ToolContextRegistry: id={}",
                config.name,
                ctx_arc.id
            );
        }

        Ok((tool_context_id, detected_pid))
    } else {
        Err("Chrome 启动失败 - 端口未响应".to_string())
    }
}

/// 停止服务 - 查找 ToolContext 并调用取消
pub async fn stop_service(name: &str) -> Result<(), String> {
    use artifacttrace_executor::get_tool_context_registry;

    let registry = get_tool_context_registry()
        .ok_or_else(|| "ToolContextRegistry not initialized".to_string())?;

    // 查找匹配的 ToolContext
    let contexts = registry.list_running();
    for ctx in contexts {
        if ctx.persistent_name.as_ref() == Some(&name.to_string()) {
            // 统一使用 registry.cancel_async() - 设置 cancel_flag 并触发 cancel_callback
            // 这与 WebSocket tools.cancel 走相同的路径，确保一致性
            registry.cancel_async(&ctx.tool_context_id)?;
            return Ok(());
        }
    }

    Err(format!("Service '{}' not running", name))
}

// ============================================================================
// 自动启动逻辑
// ============================================================================

/// 启动所有 auto_start 服务
pub async fn auto_start_services() {
    let config = match load_persistent_services() {
        Ok(c) => c,
        Err(e) => {
            tracing::warn!("Failed to load persistent services for auto-start: {}", e);
            return;
        }
    };

    for service in config.services.iter().filter(|s| s.auto_start) {
        let name = service.name.clone();
        tracing::info!("Auto-starting service: {}", name);

        // 避免阻塞，并行启动
        tokio::spawn(async move {
            let result = start_service(&name).await;
            match result {
                Ok((tool_context_id, pid)) => {
                    tracing::info!(
                        "Auto-started service '{}' (tool_context_id={}, pid={:?})",
                        name,
                        tool_context_id,
                        pid
                    );
                }
                Err(e) => {
                    tracing::error!("Failed to auto-start service '{}': {}", name, e);
                }
            }
        });
    }
}
