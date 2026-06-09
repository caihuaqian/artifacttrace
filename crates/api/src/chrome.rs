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
static CHROME_PORT: AtomicU32 = AtomicU32::new(9222);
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

/// 通过调试端口获取 Chrome 的 PID（使用 lsof）
async fn get_chrome_pid_from_port(port: u16) -> Option<u32> {
    // 使用 lsof 查找监听该端口的进程
    let output = Command::new("lsof")
        .args(["-i", format!("TCP:{}", port).as_str(), "-t"])
        .output();

    match output {
        Ok(output) if output.status.success() => {
            let stdout = String::from_utf8_lossy(&output.stdout);
            stdout.lines().next().and_then(|line| line.trim().parse::<u32>().ok())
        }
        _ => None,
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
        "--remote-allow-origins=*".to_string(),  // 允许 WebSocket CDP 连接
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

    // macOS/Linux: 使用 shell wrapper 调用 double-fork 让浏览器完全脱离父进程
    // 这样当主进程退出时，浏览器不会随之退出
    //
    // macOS 没有 setsid 命令，使用 shell double-fork 技术:
    // sh -c '( command & )' 创建一个子 shell，在里面启动后台进程，然后子 shell 立即退出
    // 这样 Chrome 会被 init进程(PID 1) 接管，完全独立于父进程
    #[cfg(unix)]
    {
        // 构建完整命令行 - 注意 chrome_path 有空格需要引号
        let quoted_chrome_path = if chrome_path.contains(' ') {
            format!("\"{}\"", chrome_path)
        } else {
            chrome_path.clone()
        };

        let chrome_args = args.iter()
            .map(|a| {
                // 参数值如果有空格需要引号 (如 --user-data-dir=/path with spaces)
                if a.contains(' ') {
                    format!("\"{}\"", a)
                } else {
                    a.clone()
                }
            })
            .collect::<Vec<_>>()
            .join(" ");

        // 使用 shell double-fork 技术完全脱离父进程
        // ( ... & ) 创建一个子 shell，在子 shell 中后台启动 Chrome
        // 子 shell 立即退出，Chrome 被 init(PID 1) 接管
        // 这样即使父进程收到 SIGTERM，Chrome 也不会被杀死
        let shell_cmd = format!(
            "( {} {} > \"{}\" 2>&1 & )",
            quoted_chrome_path,
            chrome_args,
            log_path.display()
        );

        tracing::info!("Launching Chrome with double-fork: sh -c '{}'", shell_cmd);

        // 执行 shell 命令
        let mut shell = Command::new("sh");
        shell.arg("-c").arg(&shell_cmd);

        match shell.spawn() {
            Ok(shell_child) => {
                let shell_pid = shell_child.id();

                // shell 进程会立即退出（因为内部命令是 & 后台执行）
                // 我们等待让 shell 完成启动 Chrome
                drop(shell_child); // 不等待 shell 退出

                // 等待 Chrome 启动并检测端口 (最多等待 3 秒)
                let mut is_running = false;
                for i in 1..=6 {
                    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                    let (running, _) = check_chrome_running(port).await;
                    if running {
                        is_running = true;
                        tracing::info!("Chrome detected on port {} after {}ms", port, i * 500);
                        break;
                    }
                    tracing::debug!("Waiting for Chrome on port {} (attempt {})", port, i);
                }

                if is_running {
                    // 尝试通过 HTTP /json/version 获取 PID
                    let detected_pid = get_chrome_pid_from_port(port).await;

                    // 更新全局状态
                    CHROME_RUNNING.store(true, Ordering::Relaxed);
                    CHROME_PORT.store(port as u32, Ordering::Relaxed);
                    *CHROME_PID.lock().unwrap() = detected_pid;

                    tracing::info!(
                        "Chrome started successfully on port {} (detached, shell PID {} was transient)",
                        port, shell_pid
                    );

                    HttpResponse::Ok().json(ChromeStartResponse {
                        success: true,
                        pid: detected_pid,
                        error: None,
                    })
                } else {
                    // 启动失败，Chrome 未响应
                    // 检查日志文件看是否有错误
                    let log_content = if log_path.exists() {
                        std::fs::read_to_string(&log_path).unwrap_or_else(|_| "无法读取日志".to_string())
                    } else {
                        "日志文件不存在".to_string()
                    };
                    tracing::error!("Chrome detached spawn failed - port {} not responding. Log: {}", port, log_content);
                    HttpResponse::Ok().json(ChromeStartResponse {
                        success: false,
                        pid: None,
                        error: Some(format!("Chrome 启动失败 - 端口未响应。日志: {}", log_content.chars().take(200).collect::<String>())),
                    })
                }
            }
            Err(e) => {
                tracing::error!("Failed to spawn shell for detached Chrome: {}", e);
                HttpResponse::Ok().json(ChromeStartResponse {
                    success: false,
                    pid: None,
                    error: Some(format!("启动 Chrome 失败: {}", e)),
                })
            }
        }
    }

    #[cfg(not(unix))]
    {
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