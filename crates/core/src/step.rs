//! Step 对象定义

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Step 类型
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum StepType {
    /// 工具调用
    Tool,
    /// 模型调用
    Model,
}

/// Step 状态
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum StepStatus {
    /// 待执行
    Pending,
    /// 执行中
    Running,
    /// 已完成
    Completed,
    /// 执行失败
    Failed,
    /// 已跳过
    Skipped,
    /// 等待确认
    WaitingConfirmation,
}

/// Step - Run 内的一个可执行步骤（最小任务分解单元）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Step {
    /// 唯一标识符
    pub id: String,
    /// 所属 Run ID
    pub run_id: String,
    /// 执行 Agent ID
    pub agent_id: String,
    /// 步骤名称
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// 步骤描述
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// 步骤类型
    #[serde(rename = "type")]
    pub step_type: StepType,
    /// 执行顺序
    pub sequence: u32,
    /// 依赖的前置 Step ID 列表
    #[serde(default)]
    pub depends_on: Vec<String>,
    /// 输入配置
    #[serde(default)]
    pub inputs: StepInputs,
    /// 执行配置
    #[serde(default)]
    pub config: serde_json::Value,
    /// 预期输出
    #[serde(default)]
    pub expected_outputs: Vec<StepOutput>,
    /// 执行状态
    pub status: StepStatus,
    /// 执行结果
    #[serde(default)]
    pub result: StepResult,
    /// 元数据
    #[serde(default)]
    pub metadata: StepMetadata,
}

/// Step 输入配置
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StepInputs {
    /// 输入文件列表
    #[serde(default)]
    pub files: Vec<String>,
    /// 输入产物 ID 列表
    #[serde(default)]
    pub artifacts: Vec<String>,
}

/// Step 输出定义
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StepOutput {
    /// 输出名
    pub name: String,
    /// 输出类型
    #[serde(rename = "type")]
    pub output_type: String,
    /// 输出路径
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

/// Step 执行结果
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StepResult {
    /// 开始时间
    #[serde(skip_serializing_if = "Option::is_none")]
    pub started_at: Option<DateTime<Utc>>,
    /// 完成时间
    #[serde(skip_serializing_if = "Option::is_none")]
    pub completed_at: Option<DateTime<Utc>>,
    /// 执行时长（毫秒）
    #[serde(default)]
    pub duration_ms: u64,
    /// 输出文件列表
    #[serde(default)]
    pub output_files: Vec<String>,
    /// 输出产物 ID 列表
    #[serde(default)]
    pub output_artifacts: Vec<String>,
    /// 错误信息
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Step 元数据
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StepMetadata {
    /// 创建时间
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created_at: Option<DateTime<Utc>>,
}

impl Step {
    /// 创建新的 Step
    pub fn new(id: impl Into<String>, run_id: impl Into<String>, agent_id: impl Into<String>, step_type: StepType, sequence: u32) -> Self {
        Self {
            id: id.into(),
            run_id: run_id.into(),
            agent_id: agent_id.into(),
            name: None,
            description: None,
            step_type,
            sequence,
            depends_on: Vec::new(),
            inputs: StepInputs::default(),
            config: serde_json::Value::Null,
            expected_outputs: Vec::new(),
            status: StepStatus::Pending,
            result: StepResult::default(),
            metadata: StepMetadata {
                created_at: Some(Utc::now()),
            },
        }
    }
}