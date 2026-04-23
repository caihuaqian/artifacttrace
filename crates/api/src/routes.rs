//! API 路由定义
//!
//! HTTP 接口：健康检查 + Chrome 管理 + 前端静态文件服务 + History API
//! 业务操作通过 WebSocket 实现

use actix_web::{App, HttpServer, get, web, HttpRequest, HttpResponse, Responder};
use actix_files::NamedFile;
use std::path::PathBuf;
use std::sync::Arc;
use crate::ws;
use crate::file_watcher::{start_file_watcher, EventDispatcher};
use crate::config::get_workspace_root;
use crate::run_registry::init_run_registry;
use crate::ws::methods::init_scheduler;
use crate::callagent_handler::init_call_agent_handler;
use crate::history::init_history_manager;
use artifacttrace_executor::runner::mcp::manager::get_mcp_manager;
use artifacttrace_executor::runner::{init_background_tool_registry, BackgroundToolEventType};
use artifacttrace_indexer::Indexer;
use artifacttrace_core::TraceEvent;
use artifacttrace_core::{DpmlTail, DpmlHead, DpmlDataRef};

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
pub fn create_app(frontend_path: Option<PathBuf>) -> App<impl actix_web::dev::ServiceFactory<
    actix_web::dev::ServiceRequest,
    Config = (),
    Response = actix_web::dev::ServiceResponse,
    Error = actix_web::Error,
    InitError = (),
>> {
    tracing::info!("Creating app with frontend_path: {:?}", frontend_path);

    // 文件上传大小限制 (100MB)
    let payload_config = web::PayloadConfig::default()
        .limit(100 * 1024 * 1024);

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
        .route("/api/files/{task_id}/{path:.*}", web::get().to(crate::http::read_file))
        .route("/api/files/{task_id}/{path:.*}", web::put().to(crate::http::write_file))
        .route("/api/files/{task_id}/{path:.*}", web::delete().to(crate::http::delete_file))
        .route("/api/files/{task_id}/{path:.*}", web::head().to(crate::http::head_file))
        // Models API - 代理获取 LLM 模型列表
        .route("/api/models/fetch", web::post().to(crate::http::fetch_models))
        // Docs API - 用户手册
        .route("/api/docs/user-guide", web::get().to(crate::http::get_user_guide))
        .route("/api/docs/user-guide/images/{filename}", web::get().to(crate::http::get_user_guide_image))
        // Version API - 文件版本管理
        .route("/api/tasks/{task_id}/files/{path}/versions", web::get().to(crate::http::list_versions))
        .route("/api/tasks/{task_id}/files/{path}/versions/{blob_id}", web::get().to(crate::http::get_version_content))
        .route("/api/tasks/{task_id}/files/{path}/restore/{blob_id}", web::post().to(crate::http::restore_version))
        .route("/api/tasks/{task_id}/files/{path}/versions/{blob_id}", web::delete().to(crate::http::delete_version))
        // Templates API - 模板列表
        .route("/api/templates", web::get().to(crate::http::list_templates))
        // WebSocket 入口
        .route("/ws", actix_web::web::get().to(ws::ws_index));

    tracing::info!("Chrome and MCP API services registered");

    // 如果有前端目录，添加静态文件服务
    if let Some(frontend_dir) = frontend_path {
        let assets_path = frontend_dir.join("assets");

        app
            .app_data(web::Data::new(Arc::new(frontend_dir)))
            // 静态资源目录 /assets
            .service(
                actix_files::Files::new("/assets", assets_path)
                    .show_files_listing()
            )
            // SPA 路由处理 - 所有其他路径（包括根目录静态文件和 SPA 路由）
            .default_service(web::get().to(serve_spa))
    } else {
        // 没有前端目录，只提供 API
        app.default_service(web::get().to(|| async {
            HttpResponse::NotFound().body("Frontend not bundled. Use /ws for WebSocket API.")
        }))
    }
}

/// 启动 API 服务器（带优雅关闭）
pub async fn run_server(host: &str, port: u16) -> std::io::Result<()> {
    tracing::info!("Starting ArtifactTrace WebSocket API server at {}:{}/ws", host, port);

    // Get workspace root
    let workspace_root = get_workspace_root();
    tracing::info!("Workspace root: {:?}", workspace_root);

    // Initialize RunRegistry with workspace_root
    init_run_registry(workspace_root.clone());

    // Initialize BackgroundToolRegistry
    let bg_registry = init_background_tool_registry();

    // Set event callback to publish through RunRegistry
    bg_registry.set_event_callback(Box::new(|event_type, data| {
        // Get task_id from data
        let task_id = data.get("task_id").and_then(|v| v.as_str()).unwrap_or("");

        if task_id.is_empty() {
            return;
        }

        // Convert to TraceEvent based on event type
        let trace_event = match event_type {
            BackgroundToolEventType::Started => {
                // Create background_tool_started event with tail (arguments)
                let tool_name = data.get("tool_name").and_then(|v| v.as_str()).unwrap_or("shell");
                let arguments = data.get("arguments").cloned().unwrap_or(serde_json::json!({}));

                let tail = DpmlTail::tool(tool_name)
                    .add_config("arguments", arguments);

                TraceEvent::new(artifacttrace_core::TraceEventType::BackgroundToolStarted,
                    data.get("run_id").and_then(|v| v.as_str()).unwrap_or(""),
                    data.get("agent_id").and_then(|v| v.as_str()).unwrap_or(""))
                    .with_task_id(task_id)
                    .with_background_tool_id(data.get("background_tool_id").and_then(|v| v.as_str()).unwrap_or(""))
                    .with_tool_call_id(data.get("tool_call_id").and_then(|v| v.as_str()).unwrap_or(""))
                    .with_tail(tail)
            }
            BackgroundToolEventType::OutputChunk => {
                // Convert to tool_output_chunk
                TraceEvent::tool_output_chunk(
                    data.get("run_id").and_then(|v| v.as_str()).unwrap_or(""),
                    data.get("agent_id").and_then(|v| v.as_str()).unwrap_or(""),
                    task_id,
                    data.get("background_tool_id").and_then(|v| v.as_str()).unwrap_or(""),
                    data.get("tool_name").and_then(|v| v.as_str()).unwrap_or("shell"),
                    data.get("stream").and_then(|v| v.as_str()).unwrap_or("stdout"),
                    data.get("data").and_then(|v| v.as_str()).unwrap_or(""))
            }
            BackgroundToolEventType::Progress => {
                // Create background_tool_progress event
                TraceEvent::new(artifacttrace_core::TraceEventType::BackgroundToolProgress,
                    data.get("run_id").and_then(|v| v.as_str()).unwrap_or(""),
                    data.get("agent_id").and_then(|v| v.as_str()).unwrap_or(""))
                    .with_task_id(task_id)
                    .with_background_tool_id(data.get("background_tool_id").and_then(|v| v.as_str()).unwrap_or(""))
            }
            BackgroundToolEventType::Completed => {
                // Create background_tool_completed event with head (output)
                let background_tool_id = data.get("background_tool_id").and_then(|v| v.as_str()).unwrap_or("");
                let duration_ms = data.get("duration_ms").and_then(|v| v.as_u64()).unwrap_or(0);
                let result = data.get("result").cloned().unwrap_or(serde_json::json!({}));

                // Extract output_buffer from result if available
                let output_content = result.get("output_buffer")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");

                let head = DpmlHead::success()
                    .with_duration(duration_ms)
                    .add_output(DpmlDataRef::tool_output(background_tool_id)
                        .with_content(output_content, 64 * 1024));  // 64KB limit

                TraceEvent::new(artifacttrace_core::TraceEventType::BackgroundToolCompleted,
                    data.get("run_id").and_then(|v| v.as_str()).unwrap_or(""),
                    data.get("agent_id").and_then(|v| v.as_str()).unwrap_or(""))
                    .with_task_id(task_id)
                    .with_background_tool_id(background_tool_id)
                    .with_head(head)
            }
            BackgroundToolEventType::Failed => {
                // Create background_tool_failed event with head (error + output)
                let background_tool_id = data.get("background_tool_id").and_then(|v| v.as_str()).unwrap_or("");
                let duration_ms = data.get("duration_ms").and_then(|v| v.as_u64()).unwrap_or(0);
                let error = data.get("error").and_then(|v| v.as_str()).unwrap_or("Unknown error");
                let output_content = data.get("output_buffer")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");

                let head = DpmlHead::failed(error)
                    .with_duration(duration_ms)
                    .add_output(DpmlDataRef::tool_output(background_tool_id)
                        .with_content(output_content, 64 * 1024));  // 64KB limit

                TraceEvent::new(artifacttrace_core::TraceEventType::BackgroundToolFailed,
                    data.get("run_id").and_then(|v| v.as_str()).unwrap_or(""),
                    data.get("agent_id").and_then(|v| v.as_str()).unwrap_or(""))
                    .with_task_id(task_id)
                    .with_background_tool_id(background_tool_id)
                    .with_head(head)
            }
            BackgroundToolEventType::Cancelled => {
                // Create background_tool_cancelled event with head (output)
                let background_tool_id = data.get("background_tool_id").and_then(|v| v.as_str()).unwrap_or("");
                let duration_ms = data.get("duration_ms").and_then(|v| v.as_u64()).unwrap_or(0);
                let output_content = data.get("output_buffer")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");

                let head = DpmlHead::cancelled()
                    .with_duration(duration_ms)
                    .add_output(DpmlDataRef::tool_output(background_tool_id)
                        .with_content(output_content, 64 * 1024));  // 64KB limit

                TraceEvent::new(artifacttrace_core::TraceEventType::BackgroundToolCancelled,
                    data.get("run_id").and_then(|v| v.as_str()).unwrap_or(""),
                    data.get("agent_id").and_then(|v| v.as_str()).unwrap_or(""))
                    .with_task_id(task_id)
                    .with_background_tool_id(background_tool_id)
                    .with_head(head)
            }
        };

        // Publish through RunRegistry using tokio::spawn (not block_on)
        // to avoid "Cannot start a runtime from within a runtime" error
        let registry = crate::run_registry::get_run_registry();
        let task_id = task_id.to_string();
        tokio::spawn(async move {
            registry.publish_to_task(&task_id, &trace_event).await;
        });
    })).await;

    tracing::info!("BackgroundToolRegistry initialized");

    // Initialize HistoryManager for context optimization
    init_history_manager(workspace_root.clone());

    // Initialize Run scheduler
    init_scheduler(workspace_root.clone());

    // Initialize CallAgent handler for multi-agent scheduling
    init_call_agent_handler();

    // Initialize index by scanning all trace.jsonl files
    tracing::info!("Initializing index by scanning trace.jsonl files...");
    match Indexer::new(workspace_root.clone()) {
        Ok(indexer) => {
            match indexer.full_index().await {
                Ok(result) => {
                    tracing::info!(
                        "Index initialized: {} runs, {} relations, took {}ms",
                        result.stats.runs_count,
                        result.stats.relations_count,
                        result.duration_ms
                    );
                }
                Err(e) => {
                    tracing::warn!("Failed to initialize index: {:?}. Token stats may be incomplete.", e);
                }
            }
        }
        Err(e) => {
            tracing::warn!("Failed to create indexer: {:?}. Token stats may be incomplete.", e);
        }
    }

    // Initialize MCP Manager
    if let Some(settings) = crate::config::get_settings() {
        let mcp_manager = get_mcp_manager();
        tracing::info!("Initializing MCP Manager...");
        match mcp_manager.initialize(&settings).await {
            Ok(_) => {
                let server_names = mcp_manager.get_server_names().await;
                tracing::info!("MCP Manager initialized with {} server(s): {:?}", server_names.len(), server_names);
            }
            Err(e) => {
                tracing::warn!("Failed to initialize MCP Manager: {}. MCP tools will not be available.", e);
            }
        }
    } else {
        tracing::warn!("No settings available, skipping MCP Manager initialization");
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
            tracing::warn!("Failed to start file watcher: {:?}. File changes will not be tracked.", e);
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
        tokio::signal::ctrl_c().await.expect("Failed to install Ctrl+C handler");
        tracing::info!("Received Ctrl+C signal, shutting down gracefully...");
    };

    // macOS/Linux 监听 SIGTERM
    #[cfg(unix)]
    let terminate = async {
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("Failed to install signal handler")
            .recv()
            .await;
        tracing::info!("Received SIGTERM signal, shutting down gracefully...");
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