//! Chrome 浏览器管理 API
//!
//! 提供 Chrome/Chromium 的检测、启动、停止功能

use actix_web::{get, post, web, HttpResponse};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Mutex;
use std::process::Command;
use std::path::PathBuf;

// ==================== 状态管理 ====================

/// Chrome 运行状态
static CHROME_RUNNING: AtomicBool = AtomicBool::new(false);
static CHROME_PORT: AtomicU32 = AtomicU32::new(9223);
static CHROME_PID: Mutex<Option<u32>> = Mutex::new(None);

// ==================== 响应类型 ====================

#[derive(Serialize)]
struct ChromeDetectResponse {
    path: Option<String>,
    alternatives: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ChromeStatusResponse {
    is_running: bool,
    port: u16,
    pid: Option<u32>,
    version: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChromeStartRequest {
    executable_path: Option<String>,
    port: Option<u16>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ChromeStartResponse {
    success: bool,
    pid: Option<u32>,
    error: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ChromeStopResponse {
    success: bool,
    error: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PlaywrightStatusResponse {
    installed: bool,
    version: Option<String>,
    browsers_installed: Vec<String>,
    needs_install: bool,
}

// ==================== Chrome 路径检测 ====================

/// macOS 常见 Chrome 路径
fn get_macos_chrome_paths() -> Vec<&'static str> {
    vec![
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/Applications/Chromium.app/Contents/MacOS/Chromium",
        "/Applications/Google Chrome Canary.app/Contents/MacOS/Google Chrome Canary",
        "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
        "/opt/homebrew/Caskroom/google-chrome/current/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/usr/local/Caskroom/google-chrome/current/Google Chrome.app/Contents/MacOS/Google Chrome",
    ]
}

/// Windows 常见 Chrome 路径
fn get_windows_chrome_paths() -> Vec<&'static str> {
    vec![
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files\Chromium\Application\chrome.exe",
        r"C:\Program Files (x86)\Chromium\Application\chrome.exe",
        r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
    ]
}

/// Linux 常见 Chrome 路径
fn get_linux_chrome_paths() -> Vec<&'static str> {
    vec![
        "/usr/bin/google-chrome",
        "/usr/bin/google-chrome-stable",
        "/usr/bin/chromium",
        "/usr/bin/chromium-browser",
        "/snap/bin/chromium",
    ]
}

/// 检测 Chrome 可执行路径
fn detect_chrome_path() -> (Option<String>, Vec<String>) {
    let platform = std::env::consts::OS;
    let paths: Vec<&'static str> = match platform {
        "macos" => get_macos_chrome_paths(),
        "windows" => get_windows_chrome_paths(),
        "linux" => get_linux_chrome_paths(),
        _ => vec![],
    };

    let mut found: Option<String> = None;
    let mut alternatives: Vec<String> = Vec::new();

    for path in paths {
        if PathBuf::from(path).exists() {
            if found.is_none() {
                found = Some(path.to_string());
            } else {
                alternatives.push(path.to_string());
            }
        }
    }

    // 尝试 which/where 命令
    if found.is_none() {
        let cmd = if platform == "windows" {
            "where chrome"
        } else {
            "which google-chrome || which chromium || which chromium-browser"
        };

        if let Ok(output) = Command::new("sh").arg("-c").arg(cmd).output() {
            if output.status.success() {
                let stdout = String::from_utf8_lossy(&output.stdout);
                for line in stdout.lines() {
                    let path = line.trim();
                    if !path.is_empty() && PathBuf::from(path).exists() {
                        if found.is_none() {
                            found = Some(path.to_string());
                        } else {
                            alternatives.push(path.to_string());
                        }
                    }
                }
            }
        }
    }

    (found, alternatives)
}

// ==================== Chrome 状态检测 ====================

/// 检测 Chrome 是否在运行（通过调试端口）
async fn check_chrome_running(port: u16) -> (bool, Option<String>) {
    let url = format!("http://127.0.0.1:{}/json/version", port);

    match reqwest::Client::new().get(&url).timeout(std::time::Duration::from_secs(2)).send().await {
        Ok(response) if response.status().is_success() => {
            // 尝试解析版本信息
            let version = response.text().await.ok().and_then(|body| {
                serde_json::from_str::<serde_json::Value>(&body).ok()
                    .and_then(|v| v.get("Browser").and_then(|b| b.as_str()).map(|s| s.to_string()))
            });
            (true, version)
        }
        _ => (false, None),
    }
}

// ==================== API 端点 ====================

/// GET /api/chrome/detect - 检测 Chrome 路径
#[get("/api/chrome/detect")]
pub async fn chrome_detect() -> HttpResponse {
    let (path, alternatives) = detect_chrome_path();
    HttpResponse::Ok().json(ChromeDetectResponse {
        path,
        alternatives,
    })
}

/// GET /api/chrome/status - 获取 Chrome 状态
#[get("/api/chrome/status")]
pub async fn chrome_status() -> HttpResponse {
    tracing::info!("chrome_status handler called");
    let port = CHROME_PORT.load(Ordering::Relaxed) as u16;
    let (is_running, version) = check_chrome_running(port).await;

    // 更新全局状态
    CHROME_RUNNING.store(is_running, Ordering::Relaxed);

    let pid = if is_running {
        CHROME_PID.lock().unwrap().clone()
    } else {
        None
    };

    HttpResponse::Ok().json(ChromeStatusResponse {
        is_running,
        port,
        pid,
        version,
    })
}

/// POST /api/chrome/start - 启动 Chrome
#[post("/api/chrome/start")]
pub async fn chrome_start(body: web::Json<ChromeStartRequest>) -> HttpResponse {
    // 获取 Chrome 路径
    let chrome_path = match &body.executable_path {
        Some(path) => path.clone(),
        None => {
            let (path, _) = detect_chrome_path();
            match path {
                Some(p) => p,
                None => {
                    return HttpResponse::Ok().json(ChromeStartResponse {
                        success: false,
                        pid: None,
                        error: Some("未找到 Chrome 可执行路径".to_string()),
                    });
                }
            }
        }
    };

    let port = body.port.unwrap_or(9223);

    // 检查是否已经运行
    let (is_running, _) = check_chrome_running(port).await;
    if is_running {
        return HttpResponse::Ok().json(ChromeStartResponse {
            success: false,
            pid: None,
            error: Some(format!("端口 {} 已被占用", port)),
        });
    }

    // 获取 workspace root
    let workspace_root = crate::config::get_workspace_root();

    // 创建用户数据目录
    let user_data_dir = workspace_root.join("browser").join("chrome-user-data");
    if let Err(e) = std::fs::create_dir_all(&user_data_dir) {
        return HttpResponse::Ok().json(ChromeStartResponse {
            success: false,
            pid: None,
            error: Some(format!("无法创建用户数据目录: {}", e)),
        });
    }

    // 创建日志目录
    let browser_dir = workspace_root.join("browser");
    let log_path = browser_dir.join("chrome.log");

    // 构建启动参数
    let args = vec![
        format!("--remote-debugging-port={}", port),
        format!("--user-data-dir={}", user_data_dir.display()),
        "--no-first-run".to_string(),
        "--no-default-browser-check".to_string(),
        "--metrics-recording-only".to_string(),
    ];

    // 启动 Chrome
    let mut cmd = Command::new(&chrome_path);
    cmd.args(&args);

    // 重定向输出到日志文件
    if let Ok(log_file) = std::fs::File::create(&log_path) {
        use std::process::Stdio;
        let stderr_file = log_file.try_clone().ok();
        if let Some(stderr) = stderr_file {
            cmd.stdout(Stdio::from(log_file)).stderr(Stdio::from(stderr));
        }
    }

    match cmd.spawn() {
        Ok(child) => {
            let pid = child.id();

            // 更新全局状态
            CHROME_RUNNING.store(true, Ordering::Relaxed);
            CHROME_PORT.store(port as u32, Ordering::Relaxed);
            *CHROME_PID.lock().unwrap() = Some(pid);

            tracing::info!("Chrome started with PID {} on port {}", pid, port);

            HttpResponse::Ok().json(ChromeStartResponse {
                success: true,
                pid: Some(pid),
                error: None,
            })
        }
        Err(e) => {
            HttpResponse::Ok().json(ChromeStartResponse {
                success: false,
                pid: None,
                error: Some(format!("启动 Chrome 失败: {}", e)),
            })
        }
    }
}

/// POST /api/chrome/stop - 停止 Chrome
#[post("/api/chrome/stop")]
pub async fn chrome_stop() -> HttpResponse {
    // 获取保存的 PID
    let pid = CHROME_PID.lock().unwrap().clone();

    if let Some(pid) = pid {
        // 使用 kill 命令停止进程
        let kill_result = if std::env::consts::OS == "windows" {
            Command::new("taskkill").args(["/F", "/PID", &pid.to_string()]).output()
        } else {
            Command::new("kill").arg("-9").arg(pid.to_string()).output()
        };

        match kill_result {
            Ok(output) if output.status.success() => {
                // 更新全局状态
                CHROME_RUNNING.store(false, Ordering::Relaxed);
                *CHROME_PID.lock().unwrap() = None;

                tracing::info!("Chrome stopped (PID {} killed)", pid);

                HttpResponse::Ok().json(ChromeStopResponse {
                    success: true,
                    error: None,
                })
            }
            Ok(output) => {
                let stderr = String::from_utf8_lossy(&output.stderr).to_string();
                tracing::warn!("Failed to kill Chrome PID {}: {}", pid, stderr);

                // 即使 kill 失败，也尝试清理状态
                CHROME_RUNNING.store(false, Ordering::Relaxed);
                *CHROME_PID.lock().unwrap() = None;

                HttpResponse::Ok().json(ChromeStopResponse {
                    success: false,
                    error: Some(format!("无法终止进程: {}", stderr)),
                })
            }
            Err(e) => {
                HttpResponse::Ok().json(ChromeStopResponse {
                    success: false,
                    error: Some(format!("执行 kill 命令失败: {}", e)),
                })
            }
        }
    } else {
        // 没有 PID，尝试通过端口检测并清理状态
        let port = CHROME_PORT.load(Ordering::Relaxed) as u16;
        let (is_running, _) = check_chrome_running(port).await;

        if !is_running {
            CHROME_RUNNING.store(false, Ordering::Relaxed);
            HttpResponse::Ok().json(ChromeStopResponse {
                success: true,
                error: None,
            })
        } else {
            HttpResponse::Ok().json(ChromeStopResponse {
                success: false,
                error: Some("未找到 Chrome 进程 PID，但检测到端口仍在运行".to_string()),
            })
        }
    }
}

/// GET /api/playwright/status - 获取 Playwright 状态
#[get("/api/playwright/status")]
pub async fn playwright_status() -> HttpResponse {
    // 检查 npx playwright 是否可用
    let output = Command::new("npx")
        .args(["playwright", "--version"])
        .output();

    match output {
        Ok(output) if output.status.success() => {
            let version = String::from_utf8_lossy(&output.stdout).trim().to_string();
            HttpResponse::Ok().json(PlaywrightStatusResponse {
                installed: true,
                version: Some(version),
                browsers_installed: vec![],  // 需要另外检测
                needs_install: false,
            })
        }
        _ => {
            HttpResponse::Ok().json(PlaywrightStatusResponse {
                installed: false,
                version: None,
                browsers_installed: vec![],
                needs_install: true,
            })
        }
    }
}

/// 注册 Chrome API 路由
pub fn configure_routes(cfg: &mut web::ServiceConfig) {
    cfg.service(chrome_detect)
        .service(chrome_status)
        .service(chrome_start)
        .service(chrome_stop)
        .service(playwright_status);
}