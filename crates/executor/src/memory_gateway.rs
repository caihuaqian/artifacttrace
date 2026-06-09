//! Memory Gateway Launcher - 启动 TencentDB-Agent-Memory Gateway 服务
//!
//! 作为后台进程启动 Memory Gateway，提供记忆相关的 HTTP API
//! - GET  /health              — 健康检查
//! - POST /recall              — 记忆召回
//! - POST /capture             — 对话捕获
//! - POST /seed                — 批量导入历史对话
//! - GET  /api/memory/markdown-files — 列出 L2/L3 Markdown 文件

use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use tokio::process::{Child, Command};
use tokio::sync::RwLock;
use tokio::io::{AsyncBufReadExt, BufReader};

use crate::bundled_node::{find_bundled_node_playwright_with_workspace, BundledNodeInfo, get_path_separator};

/// Memory Gateway 配置
#[derive(Debug, Clone)]
pub struct MemoryGatewayConfig {
    /// Gateway 端口 (默认 8867)
    pub port: u16,
    /// Gateway host (默认 127.0.0.1)
    pub host: String,
    /// LLM API Base URL
    pub llm_base_url: String,
    /// LLM API Key
    pub llm_api_key: String,
    /// LLM Model 名称
    pub llm_model: String,
    /// 数据目录
    pub data_dir: Option<PathBuf>,
    /// Workspace root (用于查找 node_playwright)
    pub workspace_root: Option<PathBuf>,
    /// 日志目录 (用于输出 Memory Gateway 的 stdout/stderr)
    pub log_dir: Option<PathBuf>,
}

impl Default for MemoryGatewayConfig {
    fn default() -> Self {
        Self {
            port: 8867,
            host: "127.0.0.1".to_string(),
            llm_base_url: String::new(), // 从 settings 获取
            llm_api_key: String::new(),  // 从 settings 获取
            llm_model: String::new(),    // 从 settings 获取
            data_dir: None,
            workspace_root: None,
            log_dir: None,
        }
    }
}

/// Memory Gateway 进程管理器
pub struct MemoryGateway {
    /// 配置
    config: MemoryGatewayConfig,
    /// 打包的 Node 信息
    bundled_info: BundledNodeInfo,
    /// 子进程
    process: RwLock<Option<Child>>,
    /// 是否已启动
    started: RwLock<bool>,
}

impl std::fmt::Debug for MemoryGateway {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MemoryGateway")
            .field("config", &self.config)
            .field("bundled_info", &self.bundled_info)
            .field("port", &self.config.port)
            .field("host", &self.config.host)
            .finish()
    }
}

impl MemoryGateway {
    /// 创建新的 Gateway 管理器
    pub fn new(config: MemoryGatewayConfig) -> Self {
        let bundled_info = find_bundled_node_playwright_with_workspace(config.workspace_root.clone());
        Self {
            config,
            bundled_info,
            process: RwLock::new(None),
            started: RwLock::new(false),
        }
    }

    /// 获取端口
    pub fn get_port(&self) -> u16 {
        self.config.port
    }

    /// 获取 host
    pub fn get_host(&self) -> &str {
        &self.config.host
    }

    /// 检查 Gateway 是否可用（打包的库存在）
    pub fn is_available(&self) -> bool {
        self.bundled_info.memory_gateway_entry.exists()
    }

    /// 启动 Gateway 服务
    pub async fn start(&self) -> Result<(), String> {
        // 检查是否已启动
        {
            let started = self.started.read().await;
            if *started {
                tracing::debug!("[memory_gateway] Already started");
                return Ok(());
            }
        }

        // 检查库是否可用
        if !self.is_available() {
            return Err("TencentDB-Agent-Memory not found. Please install it to node_playwright/dependentlib/TencentDB-Agent-Memory/".to_string());
        }

        tracing::info!(
            "[memory_gateway] Starting Memory Gateway on {}:{}...",
            self.config.host,
            self.config.port
        );

        // 构建 Node.js 的 NODE_PATH（包含 TencentDB-Agent-Memory 的 node_modules）
        let node_path = self.build_node_path();

        // 构建环境变量
        let mut env_vars: Vec<(String, String)> = vec![
            ("NODE_PATH".to_string(), node_path),
            ("TDAI_GATEWAY_PORT".to_string(), self.config.port.to_string()),
            ("TDAI_GATEWAY_HOST".to_string(), self.config.host.clone()),
            ("TDAI_LLM_BASE_URL".to_string(), self.config.llm_base_url.clone()),
            ("TDAI_LLM_API_KEY".to_string(), self.config.llm_api_key.clone()),
            ("TDAI_LLM_MODEL".to_string(), self.config.llm_model.clone()),
        ];

        // 设置数据目录
        if let Some(data_dir) = &self.config.data_dir {
            env_vars.push(("TDAI_DATA_DIR".to_string(), data_dir.to_string_lossy().to_string()));
        }

        // 设置 TDAI_INSTALL_DIR（Gateway 脚本需要这个环境变量）
        env_vars.push(("TDAI_INSTALL_DIR".to_string(), self.bundled_info.memory_tencentdb_path.to_string_lossy().to_string()));

        // 启动 Gateway：使用 npx tsx 运行 TypeScript 入口
        // 命令：sh -c 'cd <TDAI_INSTALL_DIR> && exec npx tsx src/gateway/server.ts'
        let gateway_cmd = format!(
            "cd '{}' && exec npx tsx src/gateway/server.ts",
            self.bundled_info.memory_tencentdb_path.display()
        );

        tracing::info!("[memory_gateway] Starting with command: sh -c '{}'", gateway_cmd);

        let mut command = Command::new("sh");
        command
            .arg("-c")
            .arg(&gateway_cmd)
            .env_clear()
            .envs(std::env::vars()) // 继承当前环境
            .envs(env_vars) // 添加 Gateway 配置
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        tracing::debug!("[memory_gateway] Spawning: sh -c '{}'", gateway_cmd);

        let mut child = command.spawn()
            .map_err(|e| format!("Failed to spawn Memory Gateway: {}", e))?;

        // 获取 PID
        let pid = child.id();
        tracing::info!("[memory_gateway] Process spawned with PID: {:?}", pid);

        // 准备日志文件
        let log_file_stdout = self.config.log_dir.as_ref().map(|dir| {
            dir.join("memory_gateway_stdout.log")
        });
        let log_file_stderr = self.config.log_dir.as_ref().map(|dir| {
            dir.join("memory_gateway_stderr.log")
        });

        // 输出日志文件绝对路径（便于调试）
        if let Some(stdout_path) = &log_file_stdout {
            tracing::info!("[memory_gateway] stdout log file: {:?}", stdout_path);
        }
        if let Some(stderr_path) = &log_file_stderr {
            tracing::info!("[memory_gateway] stderr log file: {:?}", stderr_path);
        }

        // 创建日志目录
        if let Some(log_dir) = &self.config.log_dir {
            tracing::info!("[memory_gateway] Creating log dir: {:?}", log_dir);
            if let Err(e) = std::fs::create_dir_all(log_dir) {
                tracing::warn!("[memory_gateway] Failed to create log dir {:?}: {}", log_dir, e);
            } else {
                tracing::info!("[memory_gateway] Log dir created successfully: {:?}", log_dir);
            }
        }

        // 读取 stdout/stderr（用于调试 + 写入日志文件）
        if let Some(stdout) = child.stdout.take() {
            let reader = BufReader::new(stdout);
            let log_path = log_file_stdout.clone();
            tokio::spawn(async move {
                let mut lines = reader.lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    tracing::info!("[memory_gateway stdout] {}", line);
                    // 写入日志文件
                    if let Some(path) = &log_path {
                        if let Err(e) = append_to_file(path, &line) {
                            tracing::warn!("[memory_gateway] Failed to write stdout log: {}", e);
                        }
                    }
                }
            });
        }

        if let Some(stderr) = child.stderr.take() {
            let reader = BufReader::new(stderr);
            let log_path = log_file_stderr.clone();
            tokio::spawn(async move {
                let mut lines = reader.lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    tracing::warn!("[memory_gateway stderr] {}", line);
                    // 写入日志文件
                    if let Some(path) = &log_path {
                        if let Err(e) = append_to_file(path, &line) {
                            tracing::warn!("[memory_gateway] Failed to write stderr log: {}", e);
                        }
                    }
                }
            });
        }

        // 等待服务启动
        tokio::time::sleep(Duration::from_secs(2)).await;

        // 检查健康状态
        let health_url = format!("http://{}:{}/health", self.config.host, self.config.port);
        let health_check = reqwest::Client::new()
            .get(&health_url)
            .timeout(Duration::from_secs(5))
            .send()
            .await;

        match health_check {
            Ok(resp) if resp.status().is_success() => {
                tracing::info!("[memory_gateway] Health check passed: {}", health_url);
            }
            Ok(resp) => {
                tracing::warn!("[memory_gateway] Health check returned HTTP {}", resp.status());
            }
            Err(e) => {
                tracing::warn!("[memory_gateway] Health check failed: {} (service may still be starting)", e);
            }
        }

        // 保存进程
        {
            let mut process = self.process.write().await;
            *process = Some(child);
        }

        // 标记已启动
        {
            let mut started = self.started.write().await;
            *started = true;
        }

        tracing::info!("[memory_gateway] Started successfully on port {}", self.config.port);

        Ok(())
    }

    /// 停止 Gateway 服务
    pub async fn stop(&self) -> Result<(), String> {
        let mut process = self.process.write().await;
        if let Some(mut child) = process.take() {
            tracing::info!("[memory_gateway] Stopping process...");

            // 发送 SIGTERM
            child.kill().await
                .map_err(|e| format!("Failed to kill Memory Gateway: {}", e))?;

            // 等待进程退出
            child.wait().await
                .map_err(|e| format!("Failed to wait for Memory Gateway: {}", e))?;

            tracing::info!("[memory_gateway] Process stopped");
        }

        // 重置状态
        {
            let mut started = self.started.write().await;
            *started = false;
        }

        Ok(())
    }

    /// 检查服务是否运行
    pub async fn is_running(&self) -> bool {
        let started = self.started.read().await;
        if !*started {
            return false;
        }

        // 检查健康状态
        let health_url = format!("http://{}:{}/health", self.config.host, self.config.port);
        reqwest::Client::new()
            .get(&health_url)
            .timeout(Duration::from_secs(2))
            .send()
            .await
            .map(|r| r.status().is_success())
            .unwrap_or(false)
    }

    /// 构建 NODE_PATH（包含 TencentDB-Agent-Memory 的 node_modules）
    fn build_node_path(&self) -> String {
        let separator = get_path_separator();
        let existing_node_path = std::env::var("NODE_PATH").unwrap_or_default();

        // TencentDB-Agent-Memory 的 node_modules
        let memory_node_modules = self.bundled_info.memory_tencentdb_path.join("node_modules");

        // Playwright 的库路径
        let playwright_path = self.bundled_info.playwright_path.to_string_lossy().to_string();

        let paths: Vec<String> = vec![
            memory_node_modules.to_string_lossy().to_string(),
            playwright_path,
            existing_node_path,
        ];

        paths.into_iter()
            .filter(|p| !p.is_empty())
            .collect::<Vec<_>>()
            .join(separator)
    }

    /// 获取 Gateway URL
    pub fn get_gateway_url(&self) -> String {
        format!("http://{}:{}", self.config.host, self.config.port)
    }
}

/// 辅助函数：追加一行到文件
fn append_to_file(path: &PathBuf, line: &str) -> std::io::Result<()> {
    use std::fs::OpenOptions;
    use std::io::Write;

    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    file.write_all(line.as_bytes())?;
    file.write_all(b"\n")?;
    Ok(())
}

/// 全局 Memory Gateway 单例
static MEMORY_GATEWAY: std::sync::OnceLock<Arc<MemoryGateway>> = std::sync::OnceLock::new();

/// 获取全局 Memory Gateway
pub fn get_memory_gateway() -> Option<Arc<MemoryGateway>> {
    MEMORY_GATEWAY.get().cloned()
}

/// 初始化全局 Memory Gateway
pub fn init_memory_gateway(config: MemoryGatewayConfig) -> Arc<MemoryGateway> {
    let gateway = Arc::new(MemoryGateway::new(config));
    MEMORY_GATEWAY.set(gateway.clone()).expect("Memory Gateway already initialized");
    gateway
}