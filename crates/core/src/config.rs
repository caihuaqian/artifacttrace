//! 全局配置模块
//!
//! 定义 ArtifactTrace 的全局配置结构，包括 token、API 设置、模型提供商配置等

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{OnceLock, RwLock};

/// 全局配置实例 (使用 RwLock 支持热更新)
static CONFIG: OnceLock<RwLock<Settings>> = OnceLock::new();

// ============================================================================
// MCP Configuration (Phase 1)
// ============================================================================

/// MCP 传输配置
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum McpTransportConfig {
    /// HTTP 传输
    Http {
        /// Server URL
        url: String,
    },
    /// Stdio 传输 (启动子进程)
    Stdio {
        /// 启动命令
        command: String,
        /// 命令参数
        #[serde(default)]
        args: Vec<String>,
        /// 环境变量
        #[serde(default)]
        env: HashMap<String, String>,
    },
}

/// MCP Server 配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpServerConfig {
    /// Server 名称 (唯一标识)
    pub name: String,

    /// 传输配置
    pub transport: McpTransportConfig,

    /// 是否启用
    #[serde(default = "default_true")]
    pub enabled: bool,

    /// 初始化超时时间（秒）(default: 60)
    /// 用于 initialize 和首次连接，给浏览器扩展等足够时间初始化
    #[serde(rename = "initTimeoutSeconds", default = "default_init_timeout")]
    pub init_timeout_seconds: u64,

    /// 普通请求超时时间（秒）(default: 30)
    /// 用于常规 tool call 等操作
    #[serde(rename = "timeoutSeconds", default = "default_mcp_timeout")]
    pub timeout_seconds: u64,
}

fn default_true() -> bool {
    true
}
fn default_init_timeout() -> u64 {
    60
}
fn default_mcp_timeout() -> u64 {
    30
}

// ============================================================================
// Persistent Services Configuration (常驻服务配置)
// ============================================================================

/// 常驻服务类型
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PersistentServiceType {
    /// MCP stdio server (启动子进程)
    McpStdio,
    /// MCP HTTP server (远程服务)
    McpHttp,
    /// 用户脚本 (.sh/.bat)
    Script,
    /// Chrome CDP
    Chrome,
    /// 其他后台服务
    Daemon,
}

impl std::fmt::Display for PersistentServiceType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PersistentServiceType::McpStdio => write!(f, "mcp_stdio"),
            PersistentServiceType::McpHttp => write!(f, "mcp_http"),
            PersistentServiceType::Script => write!(f, "script"),
            PersistentServiceType::Chrome => write!(f, "chrome"),
            PersistentServiceType::Daemon => write!(f, "daemon"),
        }
    }
}

/// 常驻服务配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersistentServiceConfig {
    /// 服务名称 (唯一标识)
    pub name: String,

    /// 服务类型
    #[serde(rename = "type")]
    pub service_type: PersistentServiceType,

    /// 启动命令 (mcp_stdio, daemon 类型用)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,

    /// 命令参数
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,

    /// 环境变量
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub env: HashMap<String, String>,

    /// 脚本路径 (script 类型用，相对于 workdir)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,

    /// 关联的任务 ID (script/daemon 类型用，可选)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,

    /// 工作目录 (script, daemon 类型用，相对于 workspace)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workdir: Option<String>,

    /// Chrome CDP 端口 (chrome 类型用)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,

    /// MCP HTTP URL (mcp_http 类型用)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,

    /// 是否自动启动
    #[serde(default, rename = "autoStart")]
    pub auto_start: bool,

    /// 服务描述
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,

    /// 初始化超时时间（秒）(default: 60)
    #[serde(rename = "initTimeoutSeconds", default = "default_init_timeout")]
    pub init_timeout_seconds: u64,

    /// 普通请求超时时间（秒）(default: 30)
    #[serde(rename = "timeoutSeconds", default = "default_mcp_timeout")]
    pub timeout_seconds: u64,
}

impl PersistentServiceConfig {
    /// 从 McpServerConfig 创建 (用于迁移)
    pub fn from_mcp(mcp: &McpServerConfig) -> Self {
        match &mcp.transport {
            McpTransportConfig::Stdio { command, args, env } => Self {
                name: mcp.name.clone(),
                service_type: PersistentServiceType::McpStdio,
                command: Some(command.clone()),
                args: args.clone(),
                env: env.clone(),
                path: None,
                task_id: None,
                workdir: None,
                port: None,
                url: None,
                auto_start: mcp.enabled,
                description: None,
                init_timeout_seconds: mcp.init_timeout_seconds,
                timeout_seconds: mcp.timeout_seconds,
            },
            McpTransportConfig::Http { url } => Self {
                name: mcp.name.clone(),
                service_type: PersistentServiceType::McpHttp,
                command: None,
                args: Vec::new(),
                env: HashMap::new(),
                path: None,
                task_id: None,
                workdir: None,
                port: None,
                url: Some(url.clone()),
                auto_start: mcp.enabled,
                description: None,
                init_timeout_seconds: mcp.init_timeout_seconds,
                timeout_seconds: mcp.timeout_seconds,
            },
        }
    }

    /// 转换为 McpServerConfig (用于启动 MCP)
    pub fn to_mcp_config(&self) -> Option<McpServerConfig> {
        match self.service_type {
            PersistentServiceType::McpStdio => Some(McpServerConfig {
                name: self.name.clone(),
                transport: McpTransportConfig::Stdio {
                    command: self.command.clone().unwrap_or_default(),
                    args: self.args.clone(),
                    env: self.env.clone(),
                },
                enabled: self.auto_start,
                init_timeout_seconds: self.init_timeout_seconds,
                timeout_seconds: self.timeout_seconds,
            }),
            PersistentServiceType::McpHttp => Some(McpServerConfig {
                name: self.name.clone(),
                transport: McpTransportConfig::Http {
                    url: self.url.clone().unwrap_or_default(),
                },
                enabled: self.auto_start,
                init_timeout_seconds: self.init_timeout_seconds,
                timeout_seconds: self.timeout_seconds,
            }),
            _ => None,
        }
    }
}

/// 常驻服务配置文件结构
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersistentServicesConfig {
    /// 配置版本
    pub version: u32,

    /// 服务列表
    pub services: Vec<PersistentServiceConfig>,
}

impl Default for PersistentServicesConfig {
    fn default() -> Self {
        Self {
            version: 1,
            services: Vec::new(),
        }
    }
}

// ============================================================================
// File Memory Configuration
// ============================================================================

/// Content profile used by persistent file memory.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum FileMemoryProfile {
    Code,
    Literature,
}

impl FileMemoryProfile {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Code => "code",
            Self::Literature => "literature",
        }
    }
}

impl Default for FileMemoryProfile {
    fn default() -> Self {
        Self::Code
    }
}

/// Configuration for persistent, repository-scoped file memory.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct FileMemoryConfig {
    pub enabled: bool,
    pub facets: bool,
    /// Explicit content profile; never inferred from file names or extensions.
    pub profile: FileMemoryProfile,
    /// Model key in `provider/modelId` format. Required when enabled.
    pub model: String,
    pub max_facets: usize,
    pub max_recent: usize,
}

impl FileMemoryConfig {
    pub fn facet_limit(&self) -> usize {
        self.max_facets
    }
}

impl Default for FileMemoryConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            facets: true,
            profile: FileMemoryProfile::Code,
            model: String::new(),
            max_facets: 8,
            max_recent: 16,
        }
    }
}

// ============================================================================
// Settings Configuration
// ============================================================================

/// 根配置结构
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    /// 客户端连接验证 token
    pub token: String,

    /// Workspace 路径
    #[serde(rename = "workspacePath")]
    pub workspace_path: String,

    /// 默认模型 (格式: provider/modelId)
    #[serde(rename = "defaultModel", skip_serializing_if = "Option::is_none")]
    pub default_model: Option<String>,

    /// API 服务配置
    pub api: ApiConfig,

    /// 模型提供商配置
    #[serde(rename = "modelProviders")]
    pub model_providers: HashMap<String, ModelProvider>,

    /// MCP Server 配置列表
    #[serde(rename = "mcpServers", default)]
    pub mcp_servers: Vec<McpServerConfig>,

    /// Trace 配置
    #[serde(rename = "trace", default)]
    pub trace: TraceConfig,

    /// Persistent file-memory configuration. Changes take effect on the next service restart.
    #[serde(rename = "fileMemory", default)]
    pub file_memory: FileMemoryConfig,

    // ========== 多智能体调度配置 ==========
    /// 最大 agent 委托深度 (default: 10)
    /// 防止无限委托链
    #[serde(rename = "maxAgentDepth", default = "default_max_agent_depth")]
    pub max_agent_depth: u32,

    /// 每个 run 最多调用的 call_agent 次数 (default: 5)
    /// 防止单个 run 消耗过多资源
    #[serde(
        rename = "maxCallagentPerRun",
        default = "default_max_callagent_per_run"
    )]
    pub max_callagent_per_run: u32,

    /// Run 超时时间（秒）(default: 600 = 10 minutes)
    /// 防止 run 无限执行
    #[serde(rename = "runTimeoutSeconds", default = "default_run_timeout")]
    pub run_timeout_seconds: u64,

    /// Tool 执行超时时间（秒）(default: 60)
    /// 单个工具调用的最大执行时间
    #[serde(rename = "toolTimeoutSeconds", default = "default_tool_timeout")]
    pub tool_timeout_seconds: u64,

    // ========== History Compact 配置 ==========
    /// Compact 时保留最近的 run 数量 (default: 5)
    #[serde(rename = "compactKeepRecent", default = "default_compact_keep_recent")]
    pub compact_keep_recent: usize,
}

fn default_max_agent_depth() -> u32 {
    4
}
fn default_max_callagent_per_run() -> u32 {
    4
}
fn default_run_timeout() -> u64 {
    600
}
fn default_tool_timeout() -> u64 {
    60
}
fn default_compact_keep_recent() -> usize {
    5
}

/// Trace 配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TraceConfig {
    /// Text 响应截断大小（字符数），默认 200KB
    #[serde(rename = "textTrunc", default = "default_text_trunc")]
    pub text_trunc: usize,

    /// Tool calls 响应截断大小（字符数），默认 100KB
    #[serde(rename = "toolTrunc", default = "default_tool_trunc")]
    pub tool_trunc: usize,
}

fn default_text_trunc() -> usize {
    200_000
}
fn default_tool_trunc() -> usize {
    100_000
}

impl Default for TraceConfig {
    fn default() -> Self {
        Self {
            text_trunc: default_text_trunc(),
            tool_trunc: default_tool_trunc(),
        }
    }
}

/// API 服务配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiConfig {
    /// 监听地址
    pub host: String,
    /// 监听端口
    pub port: u16,
}

impl Default for ApiConfig {
    fn default() -> Self {
        Self {
            host: "127.0.0.1".to_string(),
            port: 8080,
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            token: "default_token".to_string(),
            workspace_path: ".".to_string(),
            default_model: None,
            api: ApiConfig::default(),
            model_providers: HashMap::new(),
            mcp_servers: Vec::new(),
            trace: TraceConfig::default(),
            file_memory: FileMemoryConfig::default(),
            max_agent_depth: default_max_agent_depth(),
            max_callagent_per_run: default_max_callagent_per_run(),
            run_timeout_seconds: default_run_timeout(),
            tool_timeout_seconds: default_tool_timeout(),
            compact_keep_recent: default_compact_keep_recent(),
        }
    }
}

/// 模型提供商配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelProvider {
    /// API 基础 URL
    #[serde(rename = "baseUrl")]
    pub base_url: String,

    /// API Key
    #[serde(rename = "apiKey")]
    pub api_key: String,

    /// API 类型 (openai-completions, anthropic, etc.)
    pub api: String,

    /// 可用模型列表
    pub models: Vec<ModelDefinition>,
}

/// 模型定义
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelDefinition {
    /// 模型 ID
    pub id: String,

    /// 模型显示名称
    pub name: String,

    /// API 类型
    pub api: String,

    /// 是否支持推理
    #[serde(default)]
    pub reasoning: bool,

    /// 输入类型
    #[serde(default)]
    pub input: Vec<String>,

    /// 成本配置
    pub cost: ModelCost,

    /// 上下文窗口大小
    #[serde(rename = "contextWindow")]
    pub context_window: u64,

    /// 最大 token 数
    #[serde(rename = "maxTokens")]
    pub max_tokens: u64,
}

/// 模型成本配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelCost {
    /// 输入成本（每 1M tokens）
    pub input: f64,

    /// 输出成本（每 1M tokens）
    pub output: f64,

    /// 缓存读取成本
    #[serde(default, rename = "cacheRead")]
    pub cache_read: f64,

    /// 缓存写入成本
    #[serde(default, rename = "cacheWrite")]
    pub cache_write: f64,
}

impl Default for ModelCost {
    fn default() -> Self {
        Self {
            input: 0.0,
            output: 0.0,
            cache_read: 0.0,
            cache_write: 0.0,
        }
    }
}

impl Settings {
    /// 从文件加载配置
    pub fn from_file(path: &Path) -> Result<Self, crate::error::CoreError> {
        let content = std::fs::read_to_string(path).map_err(|e| {
            crate::error::CoreError::Validation(format!("Failed to read settings file: {}", e))
        })?;

        let settings: Settings = serde_json::from_str(&content).map_err(|e| {
            crate::error::CoreError::Validation(format!("Failed to parse settings file: {}", e))
        })?;

        Ok(settings)
    }

    /// 从 JSON 字符串加载配置
    pub fn from_json(json: &str) -> Result<Self, crate::error::CoreError> {
        let settings: Settings = serde_json::from_str(json).map_err(|e| {
            crate::error::CoreError::Validation(format!("Failed to parse settings JSON: {}", e))
        })?;

        Ok(settings)
    }

    /// 初始化全局配置
    pub fn init(settings: Settings) -> Result<(), crate::error::CoreError> {
        CONFIG.set(RwLock::new(settings)).map_err(|_| {
            crate::error::CoreError::Validation("Global settings already initialized".to_string())
        })
    }

    /// 从文件初始化全局配置
    pub fn init_from_file(path: &Path) -> Result<(), crate::error::CoreError> {
        let settings = Self::from_file(path)?;
        Self::init(settings)
    }

    /// 获取全局配置
    pub fn global() -> Option<&'static Settings> {
        // RwLock 不支持返回静态引用，改为返回 clone
        // 保留此函数以维持 API 兼容，但返回 None 并记录警告
        None
    }

    /// 获取全局配置的 clone
    pub fn global_clone() -> Option<Settings> {
        CONFIG.get()?.read().ok().map(|s| s.clone())
    }

    /// 获取全局配置（如果未初始化则 panic）
    pub fn global_or_init(path: &Path) -> Settings {
        if CONFIG.get().is_none() {
            let settings = Self::from_file(path).expect("Failed to load settings");
            CONFIG
                .set(RwLock::new(settings))
                .expect("Failed to set global settings");
        }
        CONFIG.get().unwrap().read().unwrap().clone()
    }

    /// 重新加载全局配置
    pub fn reload(new_settings: Settings) -> Result<(), crate::error::CoreError> {
        if let Some(guard) = CONFIG.get() {
            let mut write_guard = guard.write().map_err(|_| {
                crate::error::CoreError::Validation(
                    "Failed to acquire write lock on CONFIG".to_string(),
                )
            })?;
            *write_guard = new_settings;
            Ok(())
        } else {
            Err(crate::error::CoreError::Validation(
                "Global settings not initialized".to_string(),
            ))
        }
    }

    /// 验证 token
    pub fn validate_token(&self, token: &str) -> bool {
        self.token == token
    }

    /// 获取模型提供商
    pub fn get_provider(&self, provider_name: &str) -> Option<&ModelProvider> {
        self.model_providers.get(provider_name)
    }

    /// 获取模型定义
    pub fn get_model(
        &self,
        provider_name: &str,
        model_id: &str,
    ) -> Option<(&ModelProvider, &ModelDefinition)> {
        self.model_providers
            .get(provider_name)
            .and_then(|provider| {
                provider
                    .models
                    .iter()
                    .find(|m| m.id == model_id)
                    .map(|model| (provider, model))
            })
    }

    /// 列出所有可用模型
    pub fn list_all_models(&self) -> Vec<(&str, &ModelDefinition)> {
        self.model_providers
            .iter()
            .flat_map(|(provider_name, provider)| {
                provider
                    .models
                    .iter()
                    .map(move |model| (provider_name.as_str(), model))
            })
            .collect()
    }

    /// 获取启用的 MCP Server 配置列表
    pub fn get_enabled_mcp_servers(&self) -> Vec<&McpServerConfig> {
        self.mcp_servers
            .iter()
            .filter(|server| server.enabled)
            .collect()
    }

    /// 获取指定名称的 MCP Server 配置
    pub fn get_mcp_server(&self, name: &str) -> Option<&McpServerConfig> {
        self.mcp_servers.iter().find(|server| server.name == name)
    }
}

/// 便捷函数：获取全局配置的 clone
pub fn settings() -> Option<Settings> {
    Settings::global_clone()
}

/// 便捷函数：验证 token
pub fn validate_token(token: &str) -> bool {
    Settings::global_clone()
        .map(|s| s.validate_token(token))
        .unwrap_or(false)
}

/// 便捷函数：重新加载全局配置
pub fn reload_settings(new_settings: Settings) -> Result<(), crate::error::CoreError> {
    Settings::reload(new_settings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_settings_from_json() {
        let json = r#"{
            "token": "test_token",
            "workspacePath": ".",
            "api": {
                "host": "127.0.0.1",
                "port": 8080
            },
            "modelProviders": {
                "test_provider": {
                    "baseUrl": "https://api.example.com/v1",
                    "apiKey": "sk-test",
                    "api": "openai-completions",
                    "models": [
                        {
                            "id": "gpt-4",
                            "name": "GPT-4",
                            "api": "openai-completions",
                            "reasoning": false,
                            "input": ["text"],
                            "cost": {
                                "input": 30,
                                "output": 60,
                                "cacheRead": 0,
                                "cacheWrite": 0
                            },
                            "contextWindow": 128000,
                            "maxTokens": 4096
                        }
                    ]
                }
            }
        }"#;

        let settings = Settings::from_json(json).expect("Failed to parse settings");

        assert_eq!(settings.token, "test_token");
        assert_eq!(settings.workspace_path, ".");
        assert_eq!(settings.api.host, "127.0.0.1");
        assert_eq!(settings.api.port, 8080);

        let provider = settings
            .get_provider("test_provider")
            .expect("Provider not found");
        assert_eq!(provider.base_url, "https://api.example.com/v1");
        assert_eq!(provider.models.len(), 1);
        assert_eq!(provider.models[0].id, "gpt-4");
        assert_eq!(provider.models[0].context_window, 128000);
    }

    #[test]
    fn test_token_validation() {
        let json = r#"{
            "token": "my_secret_token",
            "workspacePath": ".",
            "api": { "host": "0.0.0.0", "port": 3000 },
            "modelProviders": {}
        }"#;

        let settings = Settings::from_json(json).expect("Failed to parse settings");

        assert!(settings.validate_token("my_secret_token"));
        assert!(!settings.validate_token("wrong_token"));
    }

    #[test]
    fn test_list_all_models() {
        let json = r#"{
            "token": "test",
            "workspacePath": ".",
            "api": { "host": "127.0.0.1", "port": 8080 },
            "modelProviders": {
                "provider_a": {
                    "baseUrl": "https://a.example.com",
                    "apiKey": "key_a",
                    "api": "openai-completions",
                    "models": [
                        { "id": "model_a1", "name": "A1", "api": "openai", "cost": { "input": 0, "output": 0 }, "contextWindow": 1000, "maxTokens": 100 }
                    ]
                },
                "provider_b": {
                    "baseUrl": "https://b.example.com",
                    "apiKey": "key_b",
                    "api": "openai-completions",
                    "models": [
                        { "id": "model_b1", "name": "B1", "api": "openai", "cost": { "input": 0, "output": 0 }, "contextWindow": 2000, "maxTokens": 200 },
                        { "id": "model_b2", "name": "B2", "api": "openai", "cost": { "input": 0, "output": 0 }, "contextWindow": 3000, "maxTokens": 300 }
                    ]
                }
            }
        }"#;

        let settings = Settings::from_json(json).expect("Failed to parse settings");
        let models = settings.list_all_models();

        assert_eq!(models.len(), 3);
    }

    #[test]
    fn test_get_model() {
        let json = r#"{
            "token": "test",
            "workspacePath": ".",
            "api": { "host": "127.0.0.1", "port": 8080 },
            "modelProviders": {
                "openai": {
                    "baseUrl": "https://api.openai.com/v1",
                    "apiKey": "sk-xxx",
                    "api": "openai-completions",
                    "models": [
                        { "id": "gpt-4", "name": "GPT-4", "api": "openai", "reasoning": true, "cost": { "input": 30, "output": 60 }, "contextWindow": 128000, "maxTokens": 4096 }
                    ]
                }
            }
        }"#;

        let settings = Settings::from_json(json).expect("Failed to parse settings");

        // Found
        let (provider, model) = settings
            .get_model("openai", "gpt-4")
            .expect("Model not found");
        assert_eq!(model.name, "GPT-4");
        assert!(model.reasoning);

        // Not found
        assert!(settings.get_model("openai", "gpt-5").is_none());
        assert!(settings.get_model("unknown", "gpt-4").is_none());
    }

    #[test]
    fn test_mcp_http_config() {
        let json = r#"{
            "token": "test",
            "workspacePath": ".",
            "api": { "host": "127.0.0.1", "port": 8080 },
            "modelProviders": {},
            "mcpServers": [
                {
                    "name": "notion",
                    "transport": {
                        "type": "http",
                        "url": "https://mcp.notion.com"
                    },
                    "enabled": true
                }
            ]
        }"#;

        let settings = Settings::from_json(json).expect("Failed to parse settings");

        assert_eq!(settings.mcp_servers.len(), 1);

        let server = settings.get_mcp_server("notion").expect("Server not found");
        assert_eq!(server.name, "notion");
        assert!(server.enabled);

        match &server.transport {
            McpTransportConfig::Http { url } => {
                assert_eq!(url, "https://mcp.notion.com");
            }
            _ => panic!("Expected HTTP transport"),
        }

        // Check enabled servers
        let enabled = settings.get_enabled_mcp_servers();
        assert_eq!(enabled.len(), 1);
    }

    #[test]
    fn test_mcp_stdio_config() {
        let json = r#"{
            "token": "test",
            "workspacePath": ".",
            "api": { "host": "127.0.0.1", "port": 8080 },
            "modelProviders": {},
            "mcpServers": [
                {
                    "name": "filesystem",
                    "transport": {
                        "type": "stdio",
                        "command": "npx",
                        "args": ["-y", "@modelcontextprotocol/server-filesystem", "/path/to/dir"],
                        "env": { "NODE_OPTIONS": "--max-old-space-size=4096" }
                    },
                    "enabled": true
                }
            ]
        }"#;

        let settings = Settings::from_json(json).expect("Failed to parse settings");

        assert_eq!(settings.mcp_servers.len(), 1);

        let server = settings
            .get_mcp_server("filesystem")
            .expect("Server not found");
        assert_eq!(server.name, "filesystem");
        assert!(server.enabled);

        match &server.transport {
            McpTransportConfig::Stdio { command, args, env } => {
                assert_eq!(command, "npx");
                assert_eq!(args.len(), 3);
                assert_eq!(args[0], "-y");
                assert_eq!(
                    env.get("NODE_OPTIONS").unwrap(),
                    "--max-old-space-size=4096"
                );
            }
            _ => panic!("Expected Stdio transport"),
        }
    }

    #[test]
    fn test_mcp_disabled_server() {
        let json = r#"{
            "token": "test",
            "workspacePath": ".",
            "api": { "host": "127.0.0.1", "port": 8080 },
            "modelProviders": {},
            "mcpServers": [
                {
                    "name": "disabled_server",
                    "transport": {
                        "type": "http",
                        "url": "https://example.com"
                    },
                    "enabled": false
                },
                {
                    "name": "enabled_server",
                    "transport": {
                        "type": "http",
                        "url": "https://enabled.com"
                    }
                }
            ]
        }"#;

        let settings = Settings::from_json(json).expect("Failed to parse settings");

        // Total servers
        assert_eq!(settings.mcp_servers.len(), 2);

        // Enabled servers (only one, second one defaults to true)
        let enabled = settings.get_enabled_mcp_servers();
        assert_eq!(enabled.len(), 1);
        assert_eq!(enabled[0].name, "enabled_server");
    }

    #[test]
    fn test_mcp_default_empty() {
        let json = r#"{
            "token": "test",
            "workspacePath": ".",
            "api": { "host": "127.0.0.1", "port": 8080 },
            "modelProviders": {}
        }"#;

        let settings = Settings::from_json(json).expect("Failed to parse settings");

        // mcp_servers should default to empty vector
        assert_eq!(settings.mcp_servers.len(), 0);
        assert_eq!(settings.get_enabled_mcp_servers().len(), 0);
    }

    #[test]
    fn test_multi_agent_settings_defaults() {
        let json = r#"{
            "token": "test",
            "workspacePath": ".",
            "api": { "host": "127.0.0.1", "port": 8080 },
            "modelProviders": {}
        }"#;

        let settings = Settings::from_json(json).expect("Failed to parse settings");

        // Multi-agent settings should have defaults
        assert_eq!(settings.max_agent_depth, 4);
        assert_eq!(settings.max_callagent_per_run, 4);
        assert_eq!(settings.run_timeout_seconds, 600);
    }

    #[test]
    fn test_multi_agent_settings_custom() {
        let json = r#"{
            "token": "test",
            "workspacePath": ".",
            "api": { "host": "127.0.0.1", "port": 8080 },
            "modelProviders": {},
            "maxAgentDepth": 5,
            "maxCallagentPerRun": 3,
            "runTimeoutSeconds": 300
        }"#;

        let settings = Settings::from_json(json).expect("Failed to parse settings");

        assert_eq!(settings.max_agent_depth, 5);
        assert_eq!(settings.max_callagent_per_run, 3);
        assert_eq!(settings.run_timeout_seconds, 300);
    }

    #[test]
    fn test_mcp_timeout_defaults() {
        // Test default timeout values
        let json = r#"{
            "token": "test",
            "workspacePath": ".",
            "api": { "host": "127.0.0.1", "port": 8080 },
            "modelProviders": {},
            "mcpServers": [
                {
                    "name": "test",
                    "transport": { "type": "http", "url": "http://localhost" }
                }
            ]
        }"#;

        let settings = Settings::from_json(json).expect("Failed to parse settings");
        let server = settings.get_mcp_server("test").expect("Server not found");

        // Default values
        assert_eq!(server.init_timeout_seconds, 60);
        assert_eq!(server.timeout_seconds, 30);
    }

    #[test]
    fn test_mcp_timeout_custom() {
        // Test custom timeout values
        let json = r#"{
            "token": "test",
            "workspacePath": ".",
            "api": { "host": "127.0.0.1", "port": 8080 },
            "modelProviders": {},
            "mcpServers": [
                {
                    "name": "localweb",
                    "transport": {
                        "type": "stdio",
                        "command": "npx",
                        "args": ["-y", "localweb-mcp"]
                    },
                    "initTimeoutSeconds": 120,
                    "timeoutSeconds": 45
                }
            ]
        }"#;

        let settings = Settings::from_json(json).expect("Failed to parse settings");
        let server = settings
            .get_mcp_server("localweb")
            .expect("Server not found");

        // Custom values
        assert_eq!(server.init_timeout_seconds, 120);
        assert_eq!(server.timeout_seconds, 45);
    }

    #[test]
    fn test_file_memory_defaults_and_custom_values() {
        let default_json = r#"{
            "token": "test",
            "workspacePath": ".",
            "api": { "host": "127.0.0.1", "port": 8080 },
            "modelProviders": {}
        }"#;
        let defaults = Settings::from_json(default_json).expect("Failed to parse settings");
        assert_eq!(defaults.file_memory, FileMemoryConfig::default());
        assert!(!defaults.file_memory.enabled);
        assert_eq!(defaults.file_memory.profile, FileMemoryProfile::Code);

        let custom_json = r#"{
            "token": "test",
            "workspacePath": ".",
            "api": { "host": "127.0.0.1", "port": 8080 },
            "modelProviders": {},
            "fileMemory": {
                "enabled": true,
                "facets": false,
                "profile": "literature",
                "model": "local/summary-model",
                "maxFacets": 99,
                "maxRecent": 4,
                "observationMin": 120,
                "summaryMaxTokens": 700,
                "summaryContentChars": 12000
            }
        }"#;
        let custom = Settings::from_json(custom_json).expect("Failed to parse settings");
        assert!(custom.file_memory.enabled);
        assert!(!custom.file_memory.facets);
        assert_eq!(custom.file_memory.profile, FileMemoryProfile::Literature);
        assert_eq!(custom.file_memory.model, "local/summary-model");
        assert_eq!(custom.file_memory.facet_limit(), 99);
        assert_eq!(custom.file_memory.max_recent, 4);
        let serialized = serde_json::to_value(&custom.file_memory).unwrap();
        assert!(serialized.get("summaryMaxTokens").is_none());
        assert!(serialized.get("summaryContentChars").is_none());
        assert!(serialized.get("observationMin").is_none());
    }

    #[test]
    fn test_file_memory_profile_serde_and_validation() {
        assert_eq!(
            serde_json::to_string(&FileMemoryProfile::Literature).unwrap(),
            "\"literature\""
        );
        assert_eq!(
            serde_json::from_str::<FileMemoryProfile>("\"code\"").unwrap(),
            FileMemoryProfile::Code
        );
        assert!(serde_json::from_str::<FileMemoryProfile>("\"documentation\"").is_err());
    }
}
