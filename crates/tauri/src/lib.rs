// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use tauri::{Emitter, Manager};
use tauri_plugin_deep_link::DeepLinkExt;
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};
use tauri_plugin_log::{Target, TargetKind};
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU16, Ordering};
use clap::{Parser, Subcommand};
use tauri::WebviewWindow;
use serde::Serialize;

/// 全局后端服务状态
static SERVER_STARTED: OnceLock<bool> = OnceLock::new();
/// 服务端口
static SERVER_PORT: AtomicU16 = AtomicU16::new(0);

/// 认证事件（传递给前端）
#[derive(Clone, Serialize)]
struct AuthEvent {
    success: bool,
    code: Option<String>,
    error: Option<String>,
}

/// ArtifactTrace Desktop CLI
#[derive(Parser)]
#[command(name = "ArtifactTrace")]
#[command(about = "ArtifactTrace Desktop App - Trace-native Agent Framework", long_about = None)]
#[command(version)]
struct Cli {
    /// settings.json 路径 (默认: 自动查找 .at/settings.json)
    #[arg(short, long, global = true, env = "AT_SETTINGS")]
    settings: Option<PathBuf>,

    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// 仅启动 WebSocket API 服务器（无 GUI）
    Serve {
        #[arg(short = 'H', long)]
        host: Option<String>,
        #[arg(short, long)]
        port: Option<u16>,
    },
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // 解析命令行参数
    let args: Vec<String> = std::env::args().collect();

    // 检查是否通过 URI scheme 启动
    if args.len() > 1 && args[1].starts_with("at://") {
        println!("App started via deep-link: {}", args[1]);
        // 继续启动应用，deep-link 会在 setup 中处理
    }

    let cli = Cli::parse();

    // serve 命令：仅启动服务器（无 GUI）
    if let Some(Commands::Serve { host, port }) = cli.command {
        run_server_only(cli.settings, host, port);
        return;
    }

    // 默认：启动 Tauri GUI 应用
    run_tauri_app(cli.settings);
}

/// 仅运行服务器（无 GUI）
fn run_server_only(settings_path: Option<PathBuf>, host: Option<String>, port: Option<u16>) {
    use tracing_subscriber::EnvFilter;

    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::builder()
            .with_default_directive(tracing::Level::INFO.into())
            .from_env_lossy())
        .init();

    let exe_path = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("."));
    let workspace_root = settings_path
        .as_ref()
        .map(|p| p.parent().unwrap().parent().unwrap().to_path_buf())
        .unwrap_or_else(|| find_workspace_root(&exe_path));

    let settings = workspace_root.join(".at").join("settings.json");
    println!("Workspace: {}", workspace_root.display());
    println!("Settings: {}", settings.display());

    if !settings.exists() {
        eprintln!("Error: Settings file not found at {}", settings.display());
        std::process::exit(1);
    }

    if let Err(e) = artifacttrace_api::init_settings_from(&settings) {
        eprintln!("Error: Failed to load settings: {}", e);
        std::process::exit(1);
    }

    let cfg = artifacttrace_core::settings().expect("Settings loaded");
    let host = host.unwrap_or_else(|| cfg.api.host.clone());
    let port = port.unwrap_or(cfg.api.port);

    println!("Starting WebSocket API server at {}:{}/ws", host, port);

    let rt = tokio::runtime::Runtime::new().expect("Failed to create tokio runtime");
    rt.block_on(async {
        if let Err(e) = artifacttrace_api::run_server(&host, port).await {
            eprintln!("Server error: {}", e);
        }
    });
}

/// 启动 Tauri GUI 应用
fn run_tauri_app(settings_path: Option<PathBuf>) {
    // 先找到 workspace root，用于日志配置
    let exe_path = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("."));
    let workspace_root = settings_path
        .as_ref()
        .map(|p| p.parent().unwrap().parent().unwrap().to_path_buf())
        .unwrap_or_else(|| find_workspace_root(&exe_path));
    let log_file_path = workspace_root.join("at.log");

    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_http::init())
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(move |app| {
            // 日志插件 - 写入 workspace/at.log
            let mut log_targets = vec![
                Target::new(TargetKind::Folder {
                    path: log_file_path.parent().unwrap().to_path_buf(),
                    file_name: Some("at.log".into())
                })
            ];
            #[cfg(debug_assertions)]
            {
                log_targets.push(Target::new(TargetKind::Stdout));
            }
            app.handle().plugin(
                tauri_plugin_log::Builder::default()
                    .level(log::LevelFilter::Info)
                    .targets(log_targets)
                    .build(),
            )?;

            log::info!("Workspace root: {}", workspace_root.display());
            log::info!("Log file: {}", log_file_path.display());

            // ========== 全局快捷键：刷新页面 ==========
            #[cfg(desktop)]
            {
                let handle = app.handle().clone();

                // Cmd+R (macOS) 或 Ctrl+R (Windows/Linux)
                #[cfg(target_os = "macos")]
                let cmd_r = Shortcut::new(Some(Modifiers::SUPER), Code::KeyR);
                #[cfg(not(target_os = "macos"))]
                let cmd_r = Shortcut::new(Some(Modifiers::CONTROL), Code::KeyR);

                // 注册 Cmd+R / Ctrl+R
                app.global_shortcut()
                    .on_shortcut(cmd_r, move |_app, _shortcut, event| {
                        if event.state() == ShortcutState::Pressed {
                            log::info!("Cmd+R (or Ctrl+R) shortcut triggered, refreshing window");
                            if let Some(window) = handle.get_webview_window("main") {
                                let _ = window.eval("window.location.reload()");
                            }
                        }
                    })?;

                // 注册 F5
                let f5 = Shortcut::new(Some(Modifiers::empty()), Code::F5);
                let handle_f5 = app.handle().clone();
                app.global_shortcut()
                    .on_shortcut(f5, move |_app, _shortcut, event| {
                        if event.state() == ShortcutState::Pressed {
                            log::info!("F5 shortcut triggered, refreshing window");
                            if let Some(window) = handle_f5.get_webview_window("main") {
                                let _ = window.eval("window.location.reload()");
                            }
                        }
                    })?;

                log::info!("Global shortcuts registered: Cmd+R (or Ctrl+R) and F5 for refresh");
            }

            // macOS 激活策略
            #[cfg(target_os = "macos")]
            {
                app.set_activation_policy(tauri::ActivationPolicy::Regular);
            }

            // ========== Deep Link 处理（核心逻辑）==========
            let handle = app.handle().clone();

            // ========== 创建主窗口，设置 on_navigation 拦截外部导航 ==========
            let window = tauri::WebviewWindowBuilder::new(
                app,
                "main",
                tauri::WebviewUrl::App("index.html".into())
            )
            .title("ArtifactTrace")
            .inner_size(1200.0, 800.0)
            .min_inner_size(800.0, 600.0)
            .resizable(true)
            .decorations(true)
            .on_navigation(|url: &url::Url| {
                // 检查 URL 是否是本地地址 (localhost / 127.0.0.1 / 127.x.x.x)
                let is_local = url.scheme() == "http"
                    && (url.host_str() == Some("localhost")
                        || url.host_str() == Some("127.0.0.1")
                        || url.host_str().unwrap_or("").starts_with("127."));

                if !is_local {
                    log::info!("External navigation detected: {}, opening in system browser", url);
                    // 用外部浏览器打开
                    let _ = open::that(url.as_str());
                    // 返回 false 阻止在应用内导航
                    return false;
                }
                // 返回 true 允许本地导航
                true
            })
            .build()
            .expect("Failed to create main window");

            log::info!("Main window created with on_navigation hook");

            // 监听 deep-link 事件
            log::info!("Registering deep-link listener...");
            app.deep_link().on_open_url(move |event| {
                let urls = event.urls();
                log::info!("=== Deep link event received ===");
                log::info!("URLs count: {}", urls.len());

                for url in urls.iter() {
                    log::info!("Processing URL: {}", url);
                    if url.scheme() == "at" {
                        handle_deep_link(&handle, url.as_str());
                    } else {
                        log::warn!("Ignoring non-at URL: {}", url);
                    }
                }
            });

            // 检查启动时是否通过 deep-link 启动
            log::info!("Checking for startup deep-link...");
            if let Ok(Some(urls)) = app.deep_link().get_current() {
                log::info!("=== App started with deep-link ===");
                log::info!("Startup URLs: {:?}", urls);
                let handle = app.handle().clone();
                for url in urls.iter() {
                    if url.scheme() == "at" {
                        handle_deep_link(&handle, url.as_str());
                    }
                }
            } else {
                log::info!("No startup deep-link found");
            }

            // ========== 启动后端服务 ==========
            let handle = app.handle().clone();
            let settings = settings_path.clone();
            let window = app.get_webview_window("main").expect("main window not found");

            std::thread::spawn(move || {
                start_backend_server(&handle, settings, window);
            });

            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while running tauri application")
        .run(|_, _| {});
}

/// 处理 Deep Link 的核心逻辑
fn handle_deep_link(app: &tauri::AppHandle, url: &str) {
    log::info!("Handling deep link: {}", url);

    // 解析 URL: at://opl.chat/auth/callback?code=xxx
    let parsed = url::Url::parse(url);

    match parsed {
        Ok(parsed_url) => {
            let host = parsed_url.host_str().unwrap_or("");
            let path = parsed_url.path();
            let code = parsed_url.query_pairs()
                .find(|(key, _)| key == "code")
                .map(|(_, value)| value.to_string());

            log::info!("Deep link parsed: host={}, path={}, has_code={}", host, path, code.is_some());

            // OAuth 回调处理: at://auth/callback?code=xxx
            if host == "auth" && path == "/callback" {
                if let Some(code) = code {
                    // 异步处理 OAuth
                    let app_handle = app.clone();
                    tauri::async_runtime::spawn(async move {
                        handle_oauth_callback(&app_handle, code).await;
                    });
                } else {
                    // 缺少 code 参数
                    let _ = app.emit("auth-event", AuthEvent {
                        success: false,
                        code: None,
                        error: Some("OAuth 回调缺少 code 参数".to_string()),
                    });
                }
            } else {
                // 未知的 deep link
                let _ = app.emit("auth-event", AuthEvent {
                    success: false,
                    code: None,
                    error: Some(format!("未知的 deep link: {}", url)),
                });
            }
        }
        Err(e) => {
            log::error!("Failed to parse deep link URL: {}", e);
            let _ = app.emit("auth-event", AuthEvent {
                success: false,
                code: None,
                error: Some(format!("URL 解析失败: {}", e)),
            });
        }
    }
}

/// OAuth 配置
const OPL_CLIENT_ID: &str = "7wf1j4lyz6kboz7vrac4m";
const OPL_CLIENT_SECRET: &str = "sf47VE8gyCkBxHkwv4vWHtXOvybcjBzo";
const OPL_TOKEN_ENDPOINT: &str = "https://account.opl.chat/oidc/token";
const OPL_USERINFO_ENDPOINT: &str = "https://account.opl.chat/oidc/me";
const LLM_PROVIDER_BASE_URL: &str = "http://8.130.212.230:21062/v1/";

/// OPL 认证信息存储结构
#[derive(Debug, serde::Serialize, serde::Deserialize)]
struct OplAuthInfo {
    user_id: String,
    access_token: String,
    refresh_token: Option<String>,
    expires_at: u64,
    llm_api_key: String,
    provider_base_url: String,
    created_at: String,
    updated_at: String,
}

/// Token response from OAuth provider
#[derive(Debug, serde::Deserialize)]
struct TokenResponse {
    access_token: String,
    #[serde(default)]
    refresh_token: Option<String>,
    expires_in: u64,
    token_type: String,
}

/// UserInfo response from OAuth provider
#[derive(Debug, serde::Deserialize)]
struct UserInfoResponse {
    sub: String,
    #[serde(default)]
    custom_data: Option<CustomData>,
}

#[derive(Debug, serde::Deserialize)]
struct CustomData {
    #[serde(rename = "apiKeys")]
    api_keys: Vec<ApiKey>,
}

#[derive(Debug, serde::Deserialize)]
struct ApiKey {
    id: String,
    value: String,
}

/// 异步处理 OAuth 回调
async fn handle_oauth_callback(app: &tauri::AppHandle, code: String) {
    log::info!("=== OAuth callback received ===");
    log::info!("Code: {}", code);

    // 获取 workspace root
    let exe_path = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("."));
    let workspace_root = find_workspace_root(&exe_path);
    let auth_file_path = workspace_root.join(".at").join("opl.chat.auth.json");

    log::info!("Workspace root: {}", workspace_root.display());
    log::info!("Auth file path: {}", auth_file_path.display());

    // 1. 用 code 换取 token
    let token_result = exchange_code_for_token(&code).await;
    match token_result {
        Ok(token) => {
            log::info!("Got access token, expires in {}s", token.expires_in);

            // 2. 用 token 获取用户信息
            let userinfo_result = get_user_info(&token.access_token).await;
            match userinfo_result {
                Ok(userinfo) => {
                    log::info!("Got user info: sub={}", userinfo.sub);

                    // 3. 提取 API Key
                    let llm_api_key = userinfo
                        .custom_data
                        .as_ref()
                        .and_then(|cd| cd.api_keys.first())
                        .map(|ak| ak.value.clone());

                    if llm_api_key.is_none() {
                        log::warn!("No API key found in custom_data");
                    }

                    // 4. 构建认证信息
                    let now = chrono::Utc::now();
                    let expires_at = now.timestamp() as u64 + token.expires_in;

                    let auth_info = OplAuthInfo {
                        user_id: userinfo.sub.clone(),
                        access_token: token.access_token.clone(),
                        refresh_token: token.refresh_token.clone(),
                        expires_at,
                        llm_api_key: llm_api_key.unwrap_or_default(),
                        provider_base_url: LLM_PROVIDER_BASE_URL.to_string(),
                        created_at: now.to_rfc3339(),
                        updated_at: now.to_rfc3339(),
                    };

                    // 5. 保存到文件
                    let auth_json = serde_json::to_string_pretty(&auth_info).unwrap_or_default();
                    if let Err(e) = std::fs::write(&auth_file_path, auth_json) {
                        log::error!("Failed to write auth file: {}", e);
                        let _ = app.emit("auth-event", AuthEvent {
                            success: false,
                            code: Some(code),
                            error: Some(format!("写入 auth.json 失败: {}", e)),
                        });
                        return;
                    }

                    log::info!("Auth file written successfully: {}", auth_file_path.display());
                    log::info!("User: {}, API Key: {} chars", auth_info.user_id, auth_info.llm_api_key.len());

                    // 6. 更新 settings.json，添加/覆盖 oplprovider
                    let settings_path = workspace_root.join(".at").join("settings.json");
                    if let Err(e) = update_settings_with_oplprovider(&settings_path, &auth_info) {
                        log::warn!("Failed to update settings.json with oplprovider: {}", e);
                    } else {
                        log::info!("Settings.json updated with oplprovider");
                    }

                    // 7. 广播 OAuth Provider Ready 事件给所有 WebSocket 连接
                    let provider_ready = artifacttrace_api::OAuthProviderReady {
                        provider_name: "opl.chat".to_string(),
                        api_type: "openai-completions".to_string(),
                        api_key: auth_info.llm_api_key.clone(),
                        base_url: auth_info.provider_base_url.clone(),
                        user_id: auth_info.user_id.clone(),
                    };

                    if let Err(e) = artifacttrace_api::broadcast_oauth_provider_ready(provider_ready) {
                        log::warn!("Failed to broadcast OAuth provider ready: {}", e);
                    }

                    // 通知前端成功
                    let _ = app.emit("auth-event", AuthEvent {
                        success: true,
                        code: Some(code),
                        error: None,
                    });
                }
                Err(e) => {
                    log::error!("Failed to get user info: {}", e);
                    let _ = app.emit("auth-event", AuthEvent {
                        success: false,
                        code: Some(code),
                        error: Some(format!("获取用户信息失败: {}", e)),
                    });
                }
            }
        }
        Err(e) => {
            log::error!("Failed to exchange code for token: {}", e);
            let _ = app.emit("auth-event", AuthEvent {
                success: false,
                code: Some(code),
                error: Some(format!("Token 交换失败: {}", e)),
            });
        }
    }

    log::info!("=== OAuth callback processed ===");
}

/// 用 code 换取 token
async fn exchange_code_for_token(code: &str) -> Result<TokenResponse, String> {
    let client = reqwest::Client::new();

    let params = [
        ("grant_type", "authorization_code"),
        ("code", code),
        ("redirect_uri", "at://auth/callback"),
        ("client_id", OPL_CLIENT_ID),
        ("client_secret", OPL_CLIENT_SECRET),
    ];

    log::info!("Sending token request to {}", OPL_TOKEN_ENDPOINT);

    let response = client
        .post(OPL_TOKEN_ENDPOINT)
        .form(&params)
        .send()
        .await
        .map_err(|e| format!("Token request failed: {}", e))?;

    let status = response.status();
    if !status.is_success() {
        let body = response.text().await.unwrap_or_default();
        return Err(format!("Token exchange failed ({}): {}", status, body));
    }

    let token: TokenResponse = response
        .json()
        .await
        .map_err(|e| format!("Failed to parse token response: {}", e))?;

    Ok(token)
}

/// 用 access token 获取用户信息
async fn get_user_info(access_token: &str) -> Result<UserInfoResponse, String> {
    let client = reqwest::Client::new();

    log::info!("Sending userinfo request to {}", OPL_USERINFO_ENDPOINT);

    let response = client
        .get(OPL_USERINFO_ENDPOINT)
        .header("Authorization", format!("Bearer {}", access_token))
        .send()
        .await
        .map_err(|e| format!("UserInfo request failed: {}", e))?;

    let status = response.status();
    if !status.is_success() {
        let body = response.text().await.unwrap_or_default();
        return Err(format!("UserInfo request failed ({}): {}", status, body));
    }

    let userinfo: UserInfoResponse = response
        .json()
        .await
        .map_err(|e| format!("Failed to parse userinfo response: {}", e))?;

    Ok(userinfo)
}

/// 从可执行文件路径往上查找 workspace root
fn find_workspace_root(exe_path: &PathBuf) -> PathBuf {
    let mut current = exe_path.clone();

    for _ in 0..5 {
        let settings = current.join(".at").join("settings.json");
        if settings.exists() {
            return current.clone();
        }
        if let Some(parent) = current.parent() {
            current = parent.to_path_buf();
        } else {
            break;
        }
    }

    // macOS .app 结构：往上 3 级
    exe_path
        .parent()
        .and_then(|p| p.parent())
        .and_then(|p| p.parent())
        .and_then(|p| p.parent())
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."))
}

/// 启动后端 WebSocket API 服务器
fn start_backend_server(app_handle: &tauri::AppHandle, settings_path_override: Option<PathBuf>, window: WebviewWindow) {
    if SERVER_STARTED.get().is_some() {
        log::warn!("Backend server already started");
        return;
    }
    SERVER_STARTED.set(true).unwrap();

    #[cfg(debug_assertions)]
    {
        use tracing_subscriber::EnvFilter;
        tracing_subscriber::fmt()
            .with_env_filter(EnvFilter::builder()
                .with_default_directive(tracing::Level::INFO.into())
                .from_env_lossy())
            .init();
    }

    let exe_path = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("."));
    let settings_path = settings_path_override.unwrap_or_else(|| {
        find_workspace_root(&exe_path).join(".at").join("settings.json")
    });

    log::info!("Looking for settings at: {}", settings_path.display());

    if !settings_path.exists() {
        log::error!("Settings file not found: {}", settings_path.display());
        let _ = app_handle.emit("server-error", format!("Settings file not found at {}", settings_path.display()));
        return;
    }

    if let Err(e) = artifacttrace_api::init_settings_from(&settings_path) {
        log::error!("Failed to load settings: {}", e);
        let _ = app_handle.emit("server-error", format!("Failed to load settings: {}", e));
        return;
    }

    let settings = artifacttrace_core::settings().expect("Settings loaded");
    let host = settings.api.host.clone();
    let port = settings.api.port;

    log::info!("Backend server: {}:{}", host, port);
    SERVER_PORT.store(port, Ordering::SeqCst);

    let _ = app_handle.emit("server-starting", format!("{}:{}", host, port));

    // 导航窗口到 HTTP 地址
    let frontend_url = format!("http://{}:{}/", host, port);
    log::info!("Navigating window to: {}", frontend_url);
    let nav_script = format!("window.location.href = '{}'", frontend_url);
    if let Err(e) = window.eval(&nav_script) {
        log::error!("Failed to navigate window: {}", e);
    }

    // 运行服务器
    let rt = tokio::runtime::Runtime::new().expect("Failed to create tokio runtime");
    rt.block_on(async {
        log::info!("Starting WebSocket API server at {}:{}/ws", host, port);
        if let Err(e) = artifacttrace_api::run_server(&host, port).await {
            log::error!("Server error: {}", e);
            let _ = app_handle.emit("server-error", format!("Server error: {}", e));
        }
    });
}

/// 更新 settings.json，添加/覆盖 oplprovider
fn update_settings_with_oplprovider(settings_path: &PathBuf, auth_info: &OplAuthInfo) -> Result<(), String> {
    // 读取 settings.json
    let content = std::fs::read_to_string(settings_path)
        .map_err(|e| format!("Failed to read settings.json: {}", e))?;

    // 解析为 Settings 结构
    let mut settings: artifacttrace_core::Settings = serde_json::from_str(&content)
        .map_err(|e| format!("Failed to parse settings.json: {}", e))?;

    // 创建 oplprovider
    let opl_provider = artifacttrace_core::ModelProvider {
        base_url: auth_info.provider_base_url.clone(),
        api_key: auth_info.llm_api_key.clone(),
        api: "openai-completions".to_string(),
        models: vec![], // 空 models 列表，让用户自己添加或通过前端 fetch
    };

    // 添加/覆盖 oplprovider（使用 insert 会自动覆盖同名 key）
    settings.model_providers.insert("oplprovider".to_string(), opl_provider);

    // 保存回 settings.json
    let new_content = serde_json::to_string_pretty(&settings)
        .map_err(|e| format!("Failed to serialize settings.json: {}", e))?;

    std::fs::write(settings_path, new_content)
        .map_err(|e| format!("Failed to write settings.json: {}", e))?;

    // 重新加载全局配置（API crate 和 Core crate 都需要更新）
    if let Err(e) = artifacttrace_api::reload_settings() {
        log::warn!("Failed to reload API settings: {}", e);
    }
    if let Err(e) = artifacttrace_core::reload_settings(settings) {
        log::warn!("Failed to reload core settings: {}", e);
    }

    Ok(())
}