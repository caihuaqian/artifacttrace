//! Agent 对象定义

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Agent - 具备身份和工作边界的执行主体
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Agent {
    /// 唯一标识符（也是目录名）
    pub id: String,
    /// 显示名称
    pub name: String,
    /// 职责描述
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// 可选头像/图标
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar: Option<String>,
    /// 默认使用的模型 (格式: provider/modelId)
    #[serde(rename = "defaultModel", skip_serializing_if = "Option::is_none")]
    pub default_model: Option<String>,
    /// 工具权限配置
    #[serde(default)]
    pub tool_permissions: ToolPermissions,
    /// 元数据
    #[serde(default)]
    pub metadata: AgentMetadata,
}

/// 工具权限配置
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ToolPermissions {
    /// 权限模式：whitelist（白名单）、blacklist（黑名单）、all（全部允许）
    #[serde(default)]
    pub mode: ToolPermissionMode,
    /// 允许的工具列表（格式: builtin:tool_name 或 mcp:server_name:* 或 mcp:server_name:tool_name）
    #[serde(default)]
    pub allowed: Vec<String>,
    /// 禁止的工具列表
    #[serde(default)]
    pub denied: Vec<String>,
    /// 是否允许调用其他 agent（call_agent 工具）
    #[serde(default, rename = "canCallAgent")]
    pub can_call_agent: bool,
}

/// 权限模式
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ToolPermissionMode {
    /// 全部允许（默认）
    #[default]
    All,
    /// 白名单模式：只允许 allowed 中的工具
    Whitelist,
    /// 黑名单模式：禁止 denied 中的工具
    Blacklist,
}

impl ToolPermissions {
    /// 解析工具标识符，返回 (source, tool_name)
    /// 格式:
    /// - "builtin:read_file" -> ("builtin", "read_file")
    /// - "mcp:localweb:*" -> ("mcp", "localweb:*")
    /// - "mcp:localweb_navigate" -> ("mcp", "localweb_navigate")
    /// - "read_file" (无前缀) -> (None, "read_file") 兼容旧格式，source 为 None 表示匹配任意
    fn parse_tool_id(tool_id: &str) -> (Option<String>, String) {
        if let Some((source, name)) = tool_id.split_once(':') {
            (Some(source.to_string()), name.to_string())
        } else {
            // 无前缀格式，source 为 None 表示可以匹配任意 source
            (None, tool_id.to_string())
        }
    }

    /// 检查工具是否匹配允许列表项
    /// tool_id 格式: "builtin:read_file" 或 "mcp:localweb_navigate"
    /// pattern 格式:
    /// - "builtin:read_file" -> 只匹配 builtin 的 read_file
    /// - "mcp:localweb:*" -> 匹配 mcp 下 localweb 服务器的所有工具
    /// - "mcp:localweb_browser_click" -> 精确匹配 mcp 工具
    /// - "apply_patch" -> 匹配任意 source 的 apply_patch
    fn matches_allowed_pattern(tool_id: &str, pattern: &str) -> bool {
        let (tool_source, tool_name) = Self::parse_tool_id(tool_id);
        let (pattern_source, pattern_name) = Self::parse_tool_id(pattern);

        // 如果 pattern 有 source 前缀，必须匹配
        if let Some(ref ps) = pattern_source {
            if tool_source.as_ref() != Some(ps) {
                return false;
            }
        }
        // 如果 pattern 没有 source 前缀，匹配任意 source

        // pattern_name 可能是:
        // - "server:*" -> 匹配该 server 的所有工具 (tool_name starts with "server_")
        // - "server_toolname" -> 精确匹配
        // - "*" -> 匹配所有工具
        // - "toolname" -> 精确匹配 (for builtin)
        if pattern_name == "*" {
            return true;
        }

        // Check if pattern is "server:*" format for MCP
        if pattern_name.ends_with(":*") {
            // Pattern like "localweb:*" -> tool_name should start with "localweb_"
            let server_prefix = pattern_name.replace(":*", "_");
            return tool_name.starts_with(&server_prefix);
        }

        // 精确匹配
        tool_name == pattern_name
    }

    /// 检查工具是否被允许
    pub fn is_tool_allowed(&self, tool_name: &str, tool_source: &str) -> bool {
        // 构造完整的工具标识符
        let full_tool_id = format!("{}:{}", tool_source, tool_name);

        match self.mode {
            ToolPermissionMode::All => {
                // 全部允许，但检查 denied 列表
                // 特殊：call_agent 工具需要显式设置 can_call_agent=true
                if tool_name == "call_agent" && tool_source == "builtin" && !self.can_call_agent {
                    return false;
                }
                !self.denied.iter().any(|d| Self::matches_allowed_pattern(&full_tool_id, d))
            }
            ToolPermissionMode::Whitelist => {
                // 白名单模式：必须匹配 allowed 中的某个 pattern
                // call_agent 只要在 allowed 中就允许，忽略 can_call_agent 字段
                self.allowed.iter().any(|a| Self::matches_allowed_pattern(&full_tool_id, a))
                    && !self.denied.iter().any(|d| Self::matches_allowed_pattern(&full_tool_id, d))
            }
            ToolPermissionMode::Blacklist => {
                // 黑名单模式：不在 denied 中
                // 特殊：call_agent 工具需要显式设置 can_call_agent=true
                if tool_name == "call_agent" && tool_source == "builtin" && !self.can_call_agent {
                    return false;
                }
                !self.denied.iter().any(|d| Self::matches_allowed_pattern(&full_tool_id, d))
            }
        }
    }

    /// 过滤工具定义列表，返回允许的工具
    pub fn filter_tools(&self, tools: &[String], source: &str) -> Vec<String> {
        tools
            .iter()
            .filter(|name| self.is_tool_allowed(name, source))
            .cloned()
            .collect()
    }
}

/// Agent 元数据
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AgentMetadata {
    /// 版本
    #[serde(default = "default_version")]
    pub version: String,
    /// 创建时间
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created_at: Option<DateTime<Utc>>,
    /// 创建者
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created_by: Option<String>,
}

fn default_version() -> String {
    "1.0.0".to_string()
}

impl Agent {
    /// 创建新的 Agent
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            description: None,
            avatar: None,
            default_model: None,
            tool_permissions: ToolPermissions::default(),
            metadata: AgentMetadata {
                version: default_version(),
                created_at: Some(Utc::now()),
                created_by: Some("system".to_string()),
            },
        }
    }
}