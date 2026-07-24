//! API 路由定义
//!
//! HTTP 接口：健康检查 + Chrome 管理 + 前端静态文件服务 + History API
//! 业务操作通过 WebSocket 实现

use crate::callagent_handler::init_call_agent_handler;
use crate::config::{get_settings, get_workspace_root};
use crate::file_watcher::{start_file_watcher, EventDispatcher};
use crate::history::init_history_manager;
use crate::run_registry::init_run_registry;
use crate::ws;
use crate::ws::methods::init_scheduler;
use actix_files::NamedFile;
use actix_web::{get, web, App, HttpRequest, HttpResponse, HttpServer, Responder};
use artifacttrace_core::TraceEvent;
use artifacttrace_executor::mcp::manager::get_mcp_manager;
use artifacttrace_executor::{get_tool_context_registry, init_tool_context_registry};
use artifacttrace_file_memory::{FileMemoryService, LlmSummaryGenerator};
use std::io;
use std::path::PathBuf;
use std::sync::Arc;

/// 前端静态文件目录（相对于可执行文件）
const FRONTEND_DIST: &str = "frontend/dist";

/// 健康检查
#[get("/health")]
pub async fn health_check() -> impl Responder {
    tracing::info!("health_check handler called");
    HttpResponse::Ok().json(serde_json::json!({
        "status": "ok",
        "service": "artifacttrace-api",
        "version": env!("CARGO_PKG_VERSION")
    }))
}

/// SPA 路由处理 - 返回 index.html
async fn serve_spa(req: HttpRequest, frontend_dir: web::Data<Arc<PathBuf>>) -> impl Responder {
    let path_str = req.path();
    tracing::warn!("serve_spa called for path: {}", path_str);

    // 尝试查找静态文件（有扩展名）
    if path_str.contains('.') && !path_str.ends_with('/') {
        // 去掉前导斜杠，查找文件
        let file_name = path_str.trim_start_matches('/');
        let file_path = frontend_dir.join(file_name);

        if file_path.exists() && file_path.is_file() {
            if let Ok(file) = NamedFile::open(&file_path) {
                return file.into_response(&req);
            }
        }
    }

    // 返回 index.html（SPA 路由）
    let index_path = frontend_dir.join("index.html");
    if index_path.exists() {
        match NamedFile::open(&index_path) {
            Ok(file) => file.into_response(&req),
            Err(_) => HttpResponse::InternalServerError().body("Failed to serve index.html"),
        }
    } else {
        HttpResponse::NotFound().body("Frontend not found. Run 'pnpm build' in frontend directory.")
    }
}

/// 创建 Actix-web App
pub fn create_app(
    frontend_path: Option<PathBuf>,
) -> App<
    impl actix_web::dev::ServiceFactory<
        actix_web::dev::ServiceRequest,
        Config = (),
        Response = actix_web::dev::ServiceResponse,
        Error = actix_web::Error,
        InitError = (),
    >,
> {
    tracing::info!("Creating app with frontend_path: {:?}", frontend_path);

    // 文件上传大小限制 (100MB)
    let payload_config = web::PayloadConfig::default().limit(100 * 1024 * 1024);

    let app = App::new()
        // 全局 Payload 配置
        .app_data(payload_config)
        // 健康检查
        .service(health_check)
        // Chrome 管理 API
        .service(crate::chrome::chrome_detect)
        .service(crate::chrome::chrome_status)
        .service(crate::chrome::chrome_start)
        .service(crate::chrome::chrome_stop)
        .service(crate::chrome::playwright_status)
        // MCP 管理 API
        .service(crate::mcp::mcp_restart)
        // 文件操作 API
        .route(
            "/api/files/{task_id}/{path:.*}",
            web::get().to(crate::http::read_file),
        )
        .route(
            "/api/files/{task_id}/{path:.*}",
            web::put().to(crate::http::write_file),
        )
        .route(
            "/api/files/{task_id}/{path:.*}",
            web::delete().to(crate::http::delete_file),
        )
        .route(
            "/api/files/{task_id}/{path:.*}",
            web::head().to(crate::http::head_file),
        )
        .route(
            "/api/files/{task_id}/move",
            web::post().to(crate::http::move_file),
        )
        // 复制文件到系统剪贴板（文件引用，可在 Finder/微信粘贴）
        .route(
            "/api/files/{task_id}/copy_to_clipboard",
            web::post().to(crate::http::copy_to_clipboard),
        )
        // 从系统剪贴板粘贴文件到目录
        .route(
            "/api/files/{task_id}/paste_from_clipboard",
            web::post().to(crate::http::paste_from_clipboard),
        )
        // 在系统文件管理器中打开（Reveal in Finder / Explorer）
        .route(
            "/api/files/{task_id}/open_in_file_manager",
            web::post().to(crate::http::open_in_file_manager),
        )
        // Models API - 代理获取 LLM 模型列表
        .route(
            "/api/models/fetch",
            web::post().to(crate::http::fetch_models),
        )
        // Memory Import API - 外部记忆导入
        .route(
            "/api/memory/import-runs",
            web::post().to(crate::http::create_import_run),
        )
        .route(
            "/api/memory/markdown-files",
            web::get().to(crate::http::list_markdown_files),
        )
        .route(
            "/api/memory/markdown-files/{file_id}",
            web::get().to(crate::http::get_markdown_file),
        )
        .route(
            "/api/memory/markdown-files/{file_id}",
            web::patch().to(crate::http::update_markdown_file),
        )
        // Docs API - 用户手册
        .route(
            "/api/docs/user-guide",
            web::get().to(crate::http::get_user_guide),
        )
        .route(
            "/api/docs/user-guide/images/{filename}",
            web::get().to(crate::http::get_user_guide_image),
        )
        // Version API - 文件版本管理
        .route(
            "/api/tasks/{task_id}/files/{path}/versions",
            web::get().to(crate::http::list_versions),
        )
        .route(
            "/api/tasks/{task_id}/files/{path}/versions/{blob_id}",
            web::get().to(crate::http::get_version_content),
        )
        .route(
            "/api/tasks/{task_id}/files/{path}/restore/{blob_id}",
            web::post().to(crate::http::restore_version),
        )
        .route(
            "/api/tasks/{task_id}/files/{path}/versions/{blob_id}",
            web::delete().to(crate::http::delete_version),
        )
        // Templates API - 模板列表
        .route("/api/templates", web::get().to(crate::http::list_templates))
        // OAuth API - 认证状态和注销
        .route(
            "/api/oauth/status",
            web::get().to(crate::http::oauth_status),
        )
        .route(
            "/api/oauth/logout",
            web::delete().to(crate::http::oauth_logout),
        )
        .route(
            "/api/oauth/web_token",
            web::post().to(crate::http::set_web_token),
        )
        .route(
            "/api/oauth/refresh_web_token",
            web::post().to(crate::http::refresh_web_token),
        )
        // OAuth callback - Web OAuth 认证回调
        .route("/auth/callback", web::get().to(crate::http::oauth_callback))
        // Knowledge API - 知识库同步
        .route(
            "/api/knowledge/list",
            web::get().to(crate::http::knowledge_list),
        )
        .route(
            "/api/knowledge/status",
            web::get().to(crate::http::knowledge_status),
        )
        .route(
            "/api/knowledge/sync",
            web::post().to(crate::http::knowledge_sync),
        )
        .route(
            "/api/knowledge/refresh_token",
            web::post().to(crate::http::knowledge_refresh_token),
        )
        // Artifacts API - artifacts 列表和管理 (用 .service() 注册 #[get]/#[post] 宏标注的 handler)
        .service(crate::http::artifacts_list)
        .service(crate::http::artifacts_filters)
        .service(crate::http::artifacts_reindex)
        // Memory Gateway API - Memory Gateway 管理
        .service(crate::memory_gateway::memory_gateway_status)
        .service(crate::memory_gateway::memory_gateway_test)
        .service(crate::memory_gateway::memory_gateway_start)
        .service(crate::memory_gateway::memory_gateway_stop)
        .service(crate::memory_gateway::memory_gateway_restart)
        // Persistent Services API - 常驻服务配置管理
        .service(crate::persistent_services::list_services)
        .service(crate::persistent_services::get_service_handler)
        .service(crate::persistent_services::add_service_handler)
        .service(crate::persistent_services::update_service_handler)
        .service(crate::persistent_services::delete_service_handler)
        .service(crate::persistent_services::start_service_handler)
        .service(crate::persistent_services::stop_service_handler)
        // WebSocket 入口
        .route("/ws", actix_web::web::get().to(ws::ws_index))
        // Terminal WebSocket 入口 (PTY streaming)
        .route(
            "/ws/terminal/{tool_context_id}",
            actix_web::web::get().to(ws::terminal_ws_index),
        );

    tracing::info!("Chrome and MCP API services registered");

    // 如果有前端目录，添加静态文件服务
    if let Some(frontend_dir) = frontend_path {
        let assets_path = frontend_dir.join("assets");

        app.app_data(web::Data::new(Arc::new(frontend_dir)))
            // 静态资源目录 /assets
            .service(actix_files::Files::new("/assets", assets_path).show_files_listing())
            // SPA 路由处理 - 所有其他路径（包括根目录静态文件和 SPA 路由）
            .default_service(web::get().to(serve_spa))
    } else {
        // 没有前端目录，只提供 API
        app.default_service(web::get().to(|| async {
            HttpResponse::NotFound().body("Frontend not bundled. Use /ws for WebSocket API.")
        }))
    }
}

async fn create_file_memory_service(
    workspace_root: &PathBuf,
) -> io::Result<Option<Arc<FileMemoryService>>> {
    let settings = get_settings().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "settings are not initialized")
    })?;
    let config = settings.file_memory.clone();
    if !config.enabled {
        return Ok(None);
    }
    if config.max_recent == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "fileMemory maxRecent must be at least 1",
        ));
    }
    if config.model.trim().is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "fileMemory.model is required when file memory is enabled",
        ));
    }

    // Validate the configured model at startup, then recreate a provider for
    // every generation with the fixed AIGC omitted-default compatibility
    // ceiling. This is not a user-tunable summary/extractor business budget.
    crate::ws::methods::run::utils::create_provider_for_model(
        &settings,
        &config.model,
        Some(artifacttrace_file_memory::AIGC_COMPAT_MAX_TOKENS),
        None,
    )
    .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?;
    let provider_settings = settings.clone();
    let provider_model = config.model.clone();
    let generator = Arc::new(LlmSummaryGenerator::new(
        move || {
            crate::ws::methods::run::utils::create_provider_for_model(
                &provider_settings,
                &provider_model,
                Some(artifacttrace_file_memory::AIGC_COMPAT_MAX_TOKENS),
                None,
            )
            .map_err(artifacttrace_file_memory::FileMemoryError::Llm)
        },
        config.model.clone(),
    ));
    let service = FileMemoryService::new(
        workspace_root,
        workspace_root.join(".at/file-memory.sqlite3"),
        config,
        generator,
    )
    .await
    .map_err(|error| io::Error::other(error.to_string()))?;
    Ok(Some(Arc::new(service)))
}

/// 启动 API 服务器（带优雅关闭）
pub async fn run_server(host: &str, port: u16) -> std::io::Result<()> {
    tracing::info!(
        "Starting ArtifactTrace WebSocket API server at {}:{}/ws",
        host,
        port
    );

    // Get workspace root
    let workspace_root = get_workspace_root();
    tracing::info!("Workspace root: {:?}", workspace_root);

    // Initialize RunRegistry with workspace_root
    init_run_registry(workspace_root.clone());

    // Initialize ToolContextRegistry (max 10 concurrent background tools)
    init_tool_context_registry(10);
    tracing::info!("ToolContextRegistry initialized");

    // Set background_event_callback for trace.background.jsonl
    let registry = get_tool_context_registry();
    if let Some(reg) = registry {
        reg.set_background_event_callback(Box::new(|event: &TraceEvent| {
            use crate::run_registry::get_run_registry;

            // Extract task_id from event for publishing
            if let Some(task_id) = &event.task_id {
                let task_id = task_id.clone();
                let event = event.clone();
                // Spawn async task to write trace.background.jsonl
                tokio::spawn(async move {
                    let run_registry = get_run_registry();
                    run_registry.publish_to_task(&task_id, &event).await;
                });
            }
        }));
        tracing::info!("ToolContextRegistry background_event_callback set");
    }

    // Initialize HistoryManager for context optimization
    init_history_manager(workspace_root.clone());

    // Initialize Agent Registry
    if let Err(e) = crate::agent_registry::init_agent_registry(&workspace_root) {
        tracing::warn!(
            "Failed to initialize Agent Registry: {}. Team Context layer will be unavailable.",
            e
        );
    }

    let file_memory = create_file_memory_service(&workspace_root).await?;

    // Initialize Run scheduler
    init_scheduler(workspace_root.clone(), file_memory);

    // Initialize CallAgent handler for multi-agent scheduling
    init_call_agent_handler();

    // Initialize ExternalAgent event handler
    crate::callagent_handler::init_external_agent_event_handler();

    // Initialize ExternalAgent queue next handler
    crate::callagent_handler::init_external_agent_queue_next_handler();

    // Initialize ArtifactStore (database for relations) - no full scan
    tracing::info!("Initializing ArtifactStore...");
    match artifacttrace_indexer::ArtifactStore::get_or_create(&workspace_root) {
        Ok(_store) => {
            tracing::info!("ArtifactStore initialized successfully");
        }
        Err(e) => {
            tracing::warn!(
                "Failed to initialize ArtifactStore: {:?}. Relation queries will fail.",
                e
            );
        }
    }

    // Initialize MCP Manager
    if let Some(settings) = crate::config::get_settings() {
        let mcp_manager = get_mcp_manager();
        tracing::info!("Initializing MCP Manager...");
        match mcp_manager.initialize(&settings).await {
            Ok(_) => {
                let server_names = mcp_manager.get_server_names().await;
                tracing::info!(
                    "MCP Manager initialized with {} server(s): {:?}",
                    server_names.len(),
                    server_names
                );
            }
            Err(e) => {
                tracing::warn!(
                    "Failed to initialize MCP Manager: {}. MCP tools will not be available.",
                    e
                );
            }
        }
    } else {
        tracing::warn!("No settings available, skipping MCP Manager initialization");
    }

    // Initialize Persistent Services and auto-start
    tracing::info!("Initializing Persistent Services...");
    if let Err(e) = crate::persistent_services::init_persistent_services() {
        tracing::warn!("Failed to initialize persistent services: {}", e);
    } else {
        // Auto-start services with auto_start=true
        crate::persistent_services::auto_start_services().await;
    }

    // Initialize file watcher
    let file_watcher_result = start_file_watcher(workspace_root.clone());
    match file_watcher_result {
        Ok(event_rx) => {
            // Start dispatcher in background
            let dispatcher = EventDispatcher::new(event_rx);
            tokio::spawn(async move {
                dispatcher.run().await;
            });
            tracing::info!("File watcher started successfully");
        }
        Err(e) => {
            tracing::warn!(
                "Failed to start file watcher: {:?}. File changes will not be tracked.",
                e
            );
        }
    }

    // 查找前端目录
    let frontend_path = find_frontend_dist();

    if let Some(ref path) = frontend_path {
        tracing::info!("Serving frontend from: {:?}", path);
    } else {
        tracing::info!("No frontend dist found. Running in API-only mode.");
    }

    let server = HttpServer::new(move || create_app(frontend_path.clone()))
        .bind((host, port))?
        .shutdown_timeout(5) // 5秒优雅关闭超时
        .run();

    // 获取 server handle 用于停止
    let handle = server.handle();

    // 监听 Ctrl+C 信号
    let ctrl_c = async {
        tokio::signal::ctrl_c()
            .await
            .expect("Failed to install Ctrl+C handler");
        tracing::info!("Received Ctrl+C signal, shutting down gracefully...");

        // First: shutdown all PTY processes
        tracing::info!("Calling shutdown_all()...");
        if let Some(reg) = get_tool_context_registry() {
            reg.shutdown_all();
        }
        tracing::info!("shutdown_all() completed");

        // Then: stop HTTP server
        tracing::info!("Stopping HTTP server...");
        handle.stop(true).await;
        tracing::info!("HTTP server stopped");
    };

    // macOS/Linux 监听 SIGTERM
    #[cfg(unix)]
    let terminate = async {
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("Failed to install signal handler")
            .recv()
            .await;
        tracing::info!("Received SIGTERM signal, shutting down gracefully...");

        // First: shutdown all PTY processes
        tracing::info!("Calling shutdown_all()...");
        if let Some(reg) = get_tool_context_registry() {
            reg.shutdown_all();
        }
        tracing::info!("shutdown_all() completed");

        // Then: stop HTTP server
        tracing::info!("Stopping HTTP server...");
        handle.stop(true).await;
        tracing::info!("HTTP server stopped");
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {
            handle.stop(true).await;
            Ok(())
        },
        _ = terminate => {
            handle.stop(true).await;
            Ok(())
        },
        result = server => result,
    }
}

/// 查找前端 dist 目录
///
/// 查找顺序：
/// 1. 可执行文件同目录下的 frontend/dist
/// 2. 当前工作目录下的 frontend/dist
fn find_frontend_dist() -> Option<PathBuf> {
    // 尝试可执行文件所在目录
    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(exe_dir) = exe_path.parent() {
            let dist = exe_dir.join(FRONTEND_DIST);
            if dist.join("index.html").exists() {
                return Some(dist);
            }
        }
    }

    // 尝试当前工作目录
    if let Ok(cwd) = std::env::current_dir() {
        let dist = cwd.join(FRONTEND_DIST);
        if dist.join("index.html").exists() {
            return Some(dist);
        }

        // 尝试上级目录（开发模式）
        if let Some(parent) = cwd.parent() {
            let dist = parent.join(FRONTEND_DIST);
            if dist.join("index.html").exists() {
                return Some(dist);
            }
        }
    }

    None
}
