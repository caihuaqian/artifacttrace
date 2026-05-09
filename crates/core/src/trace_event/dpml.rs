//! DPML (Data Pragmatic Markup Language) data structures
//!
//! 基于 DPML 思想，追踪 Agent 执行过程中文件、工具调用、大模型调用之间的语用关系。

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use super::types::*;

/// 数据引用 - DPML 输入/输出数据单元
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DpmlDataRef {
    /// 数据类型
    pub data_type: DataType,
    /// 数据标识（文件路径、artifact ID、内容哈希等）
    pub data_id: String,
    /// 引用方式
    pub ref_type: RefType,
    /// 数据快照（可选，用于不可变追溯）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snapshot: Option<String>,
    /// 数据大小（字符数/字节）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<usize>,
    /// 内容（截断后的内容）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    /// 调用者 agent ID（仅用于 agent_request 类型）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub caller_agent_id: Option<String>,
}

impl DpmlDataRef {
    /// 创建文件数据引用
    pub fn file(path: impl Into<String>, ref_type: RefType) -> Self {
        Self {
            data_type: DataType::File,
            data_id: path.into(),
            ref_type,
            snapshot: None,
            size: None,
            content: None,
            caller_agent_id: None,
        }
    }

    /// 创建文件读取引用
    pub fn file_read(path: impl Into<String>) -> Self {
        Self::file(path, RefType::Read)
    }

    /// 创建文件写入引用
    pub fn file_write(path: impl Into<String>) -> Self {
        Self::file(path, RefType::Write)
    }

    /// 创建文件修改引用（先读后写）
    pub fn file_modify(path: impl Into<String>) -> Self {
        Self::file(path, RefType::Modify)
    }

    /// 创建工具输出引用
    pub fn tool_output(tool_call_id: impl Into<String>) -> Self {
        Self {
            data_type: DataType::ToolOutput,
            data_id: tool_call_id.into(),
            ref_type: RefType::PromptInjection,
            snapshot: None,
            size: None,
            content: None,
            caller_agent_id: None,
        }
    }

    /// 创建文本内容引用
    pub fn text(content_id: impl Into<String>) -> Self {
        Self {
            data_type: DataType::Text,
            data_id: content_id.into(),
            ref_type: RefType::ContextPass,
            snapshot: None,
            size: None,
            content: None,
            caller_agent_id: None,
        }
    }

    /// 创建用户输入引用
    pub fn user_input(content_id: impl Into<String>) -> Self {
        Self {
            data_type: DataType::UserInput,
            data_id: content_id.into(),
            ref_type: RefType::PromptInjection,
            snapshot: None,
            size: None,
            content: None,
            caller_agent_id: None,
        }
    }

    /// 创建 Agent 委托请求引用（来自其他 agent 的 call_agent 调用）
    pub fn agent_request(run_id: impl Into<String>, caller_agent_id: Option<&str>) -> Self {
        Self {
            data_type: DataType::AgentRequest,
            data_id: run_id.into(),
            ref_type: RefType::PromptInjection,
            snapshot: None,
            size: None,
            content: caller_agent_id.map(|id| format!("Called by agent: {}", id)),
            caller_agent_id: caller_agent_id.map(|id| id.to_string()),
        }
    }

    /// 创建工具调用请求引用（LLM 返回的 function call）
    pub fn tool_call_request(tool_call_id: impl Into<String>, tool_name: &str, arguments: &serde_json::Value) -> Self {
        let args_str = serde_json::to_string(arguments).unwrap_or_default();
        Self {
            data_type: DataType::ToolCallRequest,
            data_id: tool_call_id.into(),
            ref_type: RefType::PromptInjection,
            snapshot: None,
            size: Some(args_str.chars().count()),
            content: Some(format!("{}({})", tool_name, args_str)),
            caller_agent_id: None,
        }
    }

    /// 设置内容（自动截断）
    /// 如果 max_len = 0，则不截断（保留完整内容）
    pub fn with_content(mut self, content: &str, max_len: usize) -> Self {
        self.size = Some(content.chars().count());
        // max_len = 0 表示不截断
        if max_len > 0 && content.chars().count() > max_len {
            self.content = Some(format!("{}... (truncated, {} chars total)",
                content.chars().take(max_len).collect::<String>(),
                content.chars().count()));
        } else {
            self.content = Some(content.to_string());
        }
        self
    }

    /// 设置快照（内容哈希）
    pub fn with_snapshot(mut self, snapshot: impl Into<String>) -> Self {
        self.snapshot = Some(snapshot.into());
        self
    }
}

/// 算法引用 - 执行的操作
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlgorithmRef {
    /// 算法类型
    pub algo_type: AlgorithmType,
    /// 算法标识（工具名、模型名等）
    pub algo_id: String,
    /// 算法版本
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// 算法签名（用于可重复性验证）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub signature: Option<String>,
}

impl AlgorithmRef {
    /// 创建工具调用引用
    pub fn tool(tool_name: impl Into<String>) -> Self {
        Self {
            algo_type: AlgorithmType::ToolCall,
            algo_id: tool_name.into(),
            version: None,
            signature: None,
        }
    }

    /// 创建模型调用引用
    pub fn model(model_name: impl Into<String>) -> Self {
        Self {
            algo_type: AlgorithmType::ModelCall,
            algo_id: model_name.into(),
            version: None,
            signature: None,
        }
    }

    /// 创建外部调用引用（如 Claude CLI）
    pub fn external_call(call_id: impl Into<String>) -> Self {
        Self {
            algo_type: AlgorithmType::ExternalCall,
            algo_id: call_id.into(),
            version: None,
            signature: None,
        }
    }
}

/// 副作用记录
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SideEffect {
    /// 副作用类型
    pub effect_type: SideEffectType,
    /// 受影响的数据引用
    pub affected_data: DpmlDataRef,
    /// 变更描述
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

impl SideEffect {
    /// 创建文件修改副作用
    pub fn file_modified(path: impl Into<String>) -> Self {
        Self {
            effect_type: SideEffectType::FileModified,
            affected_data: DpmlDataRef::file_write(path),
            description: None,
        }
    }

    /// 创建文件创建副作用
    pub fn file_created(path: impl Into<String>) -> Self {
        Self {
            effect_type: SideEffectType::FileCreated,
            affected_data: DpmlDataRef::file_write(path),
            description: None,
        }
    }

    /// 创建文件删除副作用
    pub fn file_deleted(path: impl Into<String>) -> Self {
        Self {
            effect_type: SideEffectType::FileDeleted,
            affected_data: DpmlDataRef::file(path, RefType::Write),
            description: None,
        }
    }

    /// 添加描述
    pub fn with_description(mut self, desc: impl Into<String>) -> Self {
        self.description = Some(desc.into());
        self
    }
}

/// DPML 尾集（Tail） - 输入侧
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DpmlTail {
    /// 输入数据集合
    #[serde(default)]
    pub inputs: Vec<DpmlDataRef>,
    /// 执行的算法/操作
    pub algorithm: AlgorithmRef,
    /// 配置参数
    #[serde(default)]
    pub configuration: HashMap<String, serde_json::Value>,
}

impl DpmlTail {
    /// 创建新的尾集
    pub fn new(algorithm: AlgorithmRef) -> Self {
        Self {
            inputs: Vec::new(),
            algorithm,
            configuration: HashMap::new(),
        }
    }

    /// 创建工具调用尾集
    pub fn tool(tool_name: impl Into<String>) -> Self {
        Self::new(AlgorithmRef::tool(tool_name))
    }

    /// 创建模型调用尾集
    pub fn model(model_name: impl Into<String>) -> Self {
        Self::new(AlgorithmRef::model(model_name))
    }

    /// 添加输入
    pub fn add_input(mut self, input: DpmlDataRef) -> Self {
        self.inputs.push(input);
        self
    }

    /// 添加配置
    pub fn add_config(mut self, key: impl Into<String>, value: serde_json::Value) -> Self {
        self.configuration.insert(key.into(), value);
        self
    }

    /// 为 read_file 工具创建输入
    pub fn for_read_file(path: &str) -> Self {
        DpmlTail::tool("read_file")
            .add_input(DpmlDataRef::file_read(path))
            .add_config("path", serde_json::json!(path))
    }

    /// 为 write_file 工具创建输入
    pub fn for_write_file(path: &str) -> Self {
        DpmlTail::tool("write_file")
            .add_input(DpmlDataRef::file_write(path))
            .add_config("path", serde_json::json!(path))
    }

    /// 为 apply_patch 工具创建输入（修改文件）
    pub fn for_apply_patch(path: &str) -> Self {
        DpmlTail::tool("apply_patch")
            .add_input(DpmlDataRef::file_modify(path))
            .add_config("path", serde_json::json!(path))
    }
}

/// Token 使用量（OpenAI 标准 API 格式）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenUsage {
    /// 输入 tokens (prompt_tokens)
    pub input: u32,
    /// 输出 tokens (completion_tokens)
    pub output: u32,
}

/// DPML 头集（Head） - 输出侧
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DpmlHead {
    /// 输出数据集合
    #[serde(default)]
    pub outputs: Vec<DpmlDataRef>,
    /// 副作用（如修改了哪些文件）
    #[serde(default)]
    pub side_effects: Vec<SideEffect>,
    /// 执行结果状态
    pub status: ExecutionStatus,
    /// 错误信息（失败时）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// 执行时长（毫秒）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    /// Token 使用量（仅 ModelCall 事件）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token_usage: Option<TokenUsage>,
}

impl DpmlHead {
    /// 创建成功结果
    pub fn success() -> Self {
        Self {
            outputs: Vec::new(),
            side_effects: Vec::new(),
            status: ExecutionStatus::Success,
            error: None,
            duration_ms: None,
            token_usage: None,
        }
    }

    /// 创建失败结果
    pub fn failed(error: impl Into<String>) -> Self {
        Self {
            outputs: Vec::new(),
            side_effects: Vec::new(),
            status: ExecutionStatus::Failed,
            error: Some(error.into()),
            duration_ms: None,
            token_usage: None,
        }
    }

    /// 创建取消结果
    pub fn cancelled() -> Self {
        Self {
            outputs: Vec::new(),
            side_effects: Vec::new(),
            status: ExecutionStatus::Cancelled,
            error: None,
            duration_ms: None,
            token_usage: None,
        }
    }

    /// 添加输出
    pub fn add_output(mut self, output: DpmlDataRef) -> Self {
        self.outputs.push(output);
        self
    }

    /// 添加副作用
    pub fn add_side_effect(mut self, effect: SideEffect) -> Self {
        self.side_effects.push(effect);
        self
    }

    /// 设置执行时长
    pub fn with_duration(mut self, ms: u64) -> Self {
        self.duration_ms = Some(ms);
        self
    }

    /// 设置 Token 使用量
    pub fn with_token_usage(mut self, input: u32, output: u32) -> Self {
        self.token_usage = Some(TokenUsage { input, output });
        self
    }
}

/// DPML 语用链接属性
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DpmlProperties {
    /// 目的：为什么执行这个操作
    #[serde(skip_serializing_if = "Option::is_none")]
    pub purpose: Option<String>,
    /// 用途：产出物将如何使用
    #[serde(skip_serializing_if = "Option::is_none")]
    pub utility: Option<String>,
    /// 是否可重复执行
    #[serde(default = "default_executable")]
    pub executable: bool,
    /// 语义标签
    #[serde(default)]
    pub semantic_tags: Vec<String>,
}

fn default_executable() -> bool {
    true
}

impl Default for DpmlProperties {
    fn default() -> Self {
        Self {
            purpose: None,
            utility: None,
            executable: true,
            semantic_tags: Vec::new(),
        }
    }
}

impl DpmlProperties {
    /// 设置目的
    pub fn with_purpose(mut self, purpose: impl Into<String>) -> Self {
        self.purpose = Some(purpose.into());
        self
    }

    /// 设置用途
    pub fn with_utility(mut self, utility: impl Into<String>) -> Self {
        self.utility = Some(utility.into());
        self
    }

    /// 添加语义标签
    pub fn add_tag(mut self, tag: impl Into<String>) -> Self {
        self.semantic_tags.push(tag.into());
        self
    }
}