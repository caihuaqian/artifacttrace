//! ModelCall 对象定义

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// ModelCall - 大模型调用对象
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelCall {
    /// 唯一标识符
    pub id: String,
    /// 所属 Run ID
    pub run_id: String,
    /// 所属迭代轮次（每次 LLM 调用 + 1，从 1 开始）
    pub iter: u32,
    /// 执行 Agent ID
    pub agent_id: String,
    /// 调用名称
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// 调用描述
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// 模型配置
    pub model: ModelConfig,
    /// Prompt 配置
    pub prompt: PromptConfig,
    /// 输入文件列表
    #[serde(default)]
    pub input_files: Vec<String>,
    /// 输出配置
    #[serde(default)]
    pub output: ModelOutputConfig,
    /// 执行状态
    pub status: ModelCallStatus,
    /// 执行结果
    #[serde(default)]
    pub result: ModelCallResult,
    /// Token 使用统计
    #[serde(default)]
    pub token_usage: TokenUsage,
    /// 执行元数据
    #[serde(default)]
    pub execution: ModelCallExecution,
    /// 元数据
    #[serde(default)]
    pub metadata: ModelCallMetadata,
}

/// 模型配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelConfig {
    /// 模型提供方
    pub provider: String,
    /// 模型名称
    pub model: String,
    /// 温度参数
    #[serde(default = "default_temperature")]
    pub temperature: f32,
    /// 最大 token 数
    #[serde(default = "default_max_tokens")]
    pub max_tokens: u32,
    /// Top P 采样
    #[serde(default = "default_top_p")]
    pub top_p: f32,
    /// 频率惩罚
    #[serde(default)]
    pub frequency_penalty: f32,
    /// 存在惩罚
    #[serde(default)]
    pub presence_penalty: f32,
}

fn default_temperature() -> f32 { 0.7 }
fn default_max_tokens() -> u32 { 4096 }
fn default_top_p() -> f32 { 1.0 }

impl Default for ModelConfig {
    fn default() -> Self {
        Self {
            provider: "openai".to_string(),
            model: "gpt-4".to_string(),
            temperature: default_temperature(),
            max_tokens: default_max_tokens(),
            top_p: default_top_p(),
            frequency_penalty: 0.0,
            presence_penalty: 0.0,
        }
    }
}

/// Prompt 配置
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PromptConfig {
    /// 系统提示词
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system: Option<String>,
    /// 用户提示词
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    /// 上下文消息（多轮对话）
    #[serde(default)]
    pub context: Vec<ContextMessage>,
}

/// 上下文消息
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextMessage {
    pub role: String,
    pub content: String,
}

/// 模型输出配置
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ModelOutputConfig {
    /// 输出格式: text / markdown / json / code
    #[serde(default = "default_output_format")]
    pub format: String,
    /// JSON Schema（当 format=json 时）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schema: Option<serde_json::Value>,
    /// 是否提取代码块
    #[serde(default)]
    pub extract_code_block: bool,
    /// 保存路径
    #[serde(skip_serializing_if = "Option::is_none")]
    pub save_to_file: Option<String>,
}

fn default_output_format() -> String { "markdown".to_string() }

/// ModelCall 状态
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ModelCallStatus {
    Pending,
    Running,
    Completed,
    Failed,
}

/// ModelCall 执行结果
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ModelCallResult {
    /// 是否成功
    #[serde(default)]
    pub success: bool,
    /// 模型生成的内容
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    /// 解析后的结构化输出
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parsed_output: Option<serde_json::Value>,
    /// 错误信息
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<ModelCallError>,
    /// 输出文件列表
    #[serde(default)]
    pub output_files: Vec<String>,
    /// 输出产物 ID 列表
    #[serde(default)]
    pub output_artifacts: Vec<String>,
}

/// ModelCall 错误
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelCallError {
    pub code: String,
    pub message: String,
}

/// Token 使用统计
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TokenUsage {
    #[serde(default)]
    pub prompt_tokens: u64,
    #[serde(default)]
    pub completion_tokens: u64,
    #[serde(default)]
    pub total_tokens: u64,
}

/// ModelCall 执行信息
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ModelCallExecution {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub started_at: Option<DateTime<Utc>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub completed_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub duration_ms: u64,
    #[serde(default)]
    pub retry_count: u32,
}

/// ModelCall 元数据
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ModelCallMetadata {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finish_reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_version: Option<String>,
}

impl ModelCall {
    pub fn new(
        id: impl Into<String>,
        run_id: impl Into<String>,
        iter: u32,
        agent_id: impl Into<String>,
        model: ModelConfig,
    ) -> Self {
        Self {
            id: id.into(),
            run_id: run_id.into(),
            iter,
            agent_id: agent_id.into(),
            name: None,
            description: None,
            model,
            prompt: PromptConfig::default(),
            input_files: Vec::new(),
            output: ModelOutputConfig::default(),
            status: ModelCallStatus::Pending,
            result: ModelCallResult::default(),
            token_usage: TokenUsage::default(),
            execution: ModelCallExecution::default(),
            metadata: ModelCallMetadata::default(),
        }
    }
}