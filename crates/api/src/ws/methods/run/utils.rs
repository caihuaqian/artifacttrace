//! Run 模块工具函数

use std::path::PathBuf;

use artifacttrace_core::Agent;
use artifacttrace_llm::{LlmProvider, OpenAiProvider};
use std::sync::Arc;

// ============================================================================
// 路径相关函数
// ============================================================================

/// 获取 task 下的 .at/run 目录路径
pub fn get_task_at_run_dir(workspace_root: &PathBuf, task_id: &str) -> PathBuf {
    workspace_root
        .join("tasks")
        .join(task_id)
        .join(".at")
        .join("run")
}

/// 获取指定 run 的目录路径（task 模式）
pub fn get_run_dir(workspace_root: &PathBuf, task_id: &str, run_id: &str) -> PathBuf {
    get_task_at_run_dir(workspace_root, task_id).join(run_id)
}

/// 获取 agent 下的 run 目录路径
pub fn get_agent_at_run_dir(workspace_root: &PathBuf, agent_id: &str) -> PathBuf {
    workspace_root.join("agents").join(agent_id).join("run")
}

/// 获取指定 run 的目录路径（agent 模式）
pub fn get_agent_run_dir(workspace_root: &PathBuf, agent_id: &str, run_id: &str) -> PathBuf {
    get_agent_at_run_dir(workspace_root, agent_id).join(run_id)
}

/// 判断是否为 agent 模式
pub fn is_agent_mode(task_id: &str) -> bool {
    task_id.starts_with("agent:")
}

/// 从 agent:{agent_id} 格式中提取 agent_id
pub fn parse_agent_from_task_id(task_id: &str) -> Option<&str> {
    if task_id.starts_with("agent:") {
        Some(&task_id[6..])
    } else {
        None
    }
}

// ============================================================================
// ID 生成和提取
// ============================================================================

/// 生成 Run ID
pub fn generate_run_id() -> String {
    let uuid_str = uuid::Uuid::new_v4().to_string();
    let random_suffix = uuid_str.split('-').next().unwrap_or("0000");
    format!(
        "run_{}_{}",
        chrono::Utc::now().format("%Y%m%d_%H%M%S"),
        &random_suffix[..4]
    )
}

/// 从 inputs 中提取 prompt 摘要
pub fn extract_prompt_summary(inputs: &Option<serde_json::Value>) -> String {
    if let Some(inputs) = inputs {
        if let Some(prompt) = inputs.get("prompt").and_then(|p| p.as_str()) {
            // 截取前 100 个字符作为摘要
            let chars: Vec<char> = prompt.chars().take(100).collect();
            let summary: String = chars.into_iter().collect();
            if summary.len() < prompt.len() {
                format!("{}...", summary)
            } else {
                summary
            }
        } else {
            inputs.to_string()
        }
    } else {
        String::new()
    }
}

/// 从 inputs 中提取用户消息
///
/// 支持多种格式：
/// - `{"prompt": "..."}` - 普通用户消息
/// - `{"content": "..."}` - delegate/return run 的结果（XML 格式）
/// - `{"child_result": "..."}` - call_agent 返回的结果（旧格式）
/// - 直接字符串
pub fn extract_user_message(inputs: &serde_json::Value) -> String {
    // 普通用户消息
    if let Some(prompt) = inputs.get("prompt").and_then(|p| p.as_str()) {
        return prompt.to_string();
    }
    // delegate/return run 的结果（XML 格式）
    if let Some(content) = inputs.get("content").and_then(|c| c.as_str()) {
        return content.to_string();
    }
    // call_agent 返回的结果（旧格式）
    if let Some(child_result) = inputs.get("child_result").and_then(|r| r.as_str()) {
        return child_result.to_string();
    }
    // 直接字符串
    if inputs.is_string() {
        return inputs.as_str().unwrap_or("").to_string();
    }
    String::new()
}

// ============================================================================
// Agent 和 LLM 相关
// ============================================================================

/// 加载 Agent
pub fn load_agent(workspace_root: &PathBuf, agent_id: &str) -> Result<Agent, String> {
    let agent_json = workspace_root
        .join("agents")
        .join(agent_id)
        .join("agent.json");
    tracing::info!("load_agent: reading from {:?}", agent_json);

    if !agent_json.exists() {
        return Err(format!("Agent {} not found at {:?}", agent_id, agent_json));
    }

    let content = std::fs::read_to_string(&agent_json)
        .map_err(|e| format!("Failed to read agent.json: {}", e))?;

    let agent: Agent =
        serde_json::from_str(&content).map_err(|e| format!("Failed to parse agent.json: {}", e))?;

    tracing::info!(
        "load_agent: agent {} defaultModel={:?}",
        agent_id,
        agent.default_model
    );

    Ok(agent)
}

/// Create a provider for an explicit `provider/modelId` key.
pub fn create_provider_for_model(
    settings: &artifacttrace_core::Settings,
    model_key: &str,
    max_tokens: Option<u64>,
    reasoning_effort: Option<String>,
) -> Result<Arc<dyn LlmProvider>, String> {
    let (provider_name, model_id) = model_key
        .split_once('/')
        .filter(|(provider, model)| !provider.is_empty() && !model.is_empty())
        .ok_or_else(|| {
            format!(
                "Invalid model format: {}. Expected: provider/modelId",
                model_key
            )
        })?;

    let (provider, _model_def) = settings
        .get_model(provider_name, model_id)
        .ok_or_else(|| format!("Model {}/{} not found in settings", provider_name, model_id))?;

    let llm = OpenAiProvider::new(
        provider.base_url.clone(),
        provider.api_key.clone(),
        model_id.to_string(),
    )
    .with_max_tokens(max_tokens)
    .with_reasoning_effort(reasoning_effort);

    Ok(Arc::new(llm))
}

/// 创建 LLM Provider
///
/// 优先使用 agent 的 default_model，如果没有则使用全局 settings.default_model
pub fn create_llm_provider(
    workspace_root: &PathBuf,
    agent: Option<&Agent>,
) -> Result<Arc<dyn LlmProvider>, String> {
    use artifacttrace_core::Settings;

    // settings.json 应该在 workspace_root/.at/ 目录下
    let settings_path = workspace_root.join(".at").join("settings.json");
    if !settings_path.exists() {
        return Err(format!("settings.json not found at {:?}", settings_path));
    }

    let settings = Settings::from_file(&settings_path)
        .map_err(|e| format!("Failed to load settings: {}", e))?;

    // 优先使用 agent 的 default_model（非空字符串）
    let model_key = agent
        .and_then(|a| a.default_model.as_ref())
        .filter(|m| !m.is_empty()) // 过滤空字符串
        .or(settings.default_model.as_ref())
        .ok_or("No default model configured (neither agent nor settings)")?;

    create_provider_for_model(&settings, model_key, None, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use artifacttrace_core::{ModelCost, ModelDefinition, ModelProvider, Settings};

    fn settings() -> Settings {
        let mut settings = Settings::default();
        settings.model_providers.insert(
            "local".into(),
            ModelProvider {
                base_url: "http://localhost/v1".into(),
                api_key: "test-key".into(),
                api: "openai-completions".into(),
                models: vec![ModelDefinition {
                    id: "summary".into(),
                    name: "Summary".into(),
                    api: "openai-completions".into(),
                    reasoning: false,
                    input: vec!["text".into()],
                    cost: ModelCost::default(),
                    context_window: 4096,
                    max_tokens: 512,
                }],
            },
        );
        settings
    }

    #[test]
    fn creates_provider_for_explicit_model_without_network() {
        let provider =
            create_provider_for_model(&settings(), "local/summary", Some(256), Some("low".into()))
                .expect("provider should be created");
        assert_eq!(provider.model_name(), "summary");
    }

    #[test]
    fn rejects_invalid_or_unknown_model_keys() {
        let settings = settings();
        assert!(create_provider_for_model(&settings, "summary", None, None).is_err());
        assert!(create_provider_for_model(&settings, "local/missing", None, None).is_err());
    }
}

/// 生成 SUMMARY.txt
pub fn generate_summary(
    run_id: &str,
    agent_id: &str,
    user_message: &str,
    tool_steps: &[artifacttrace_executor::ToolStep],
    output: &str,
    status: &artifacttrace_core::RunStatus,
    error_msg: &Option<String>,
    caller_agent_id: Option<&str>,
) -> String {
    let status_icon = match status {
        artifacttrace_core::RunStatus::Completed => "✓",
        artifacttrace_core::RunStatus::Failed => "✗",
        _ => "○",
    };

    // Determine caller label: [User] or [CallerAgentName]
    let caller_label = if let Some(caller) = caller_agent_id {
        format!("[{}]", caller)
    } else {
        "[User]".to_string()
    };

    let mut summary = format!(
        r#"════════════════════════════════════════════════════════════
Run: {}
Agent: {} | Status: {} {}
════════════════════════════════════════════════════════════

{} {}
"#,
        run_id,
        agent_id,
        status_icon,
        format!("{:?}", status),
        caller_label,
        if user_message.chars().count() > 500 {
            format!("{}...", user_message.chars().take(500).collect::<String>())
        } else {
            user_message.to_string()
        }
    );

    // 添加工具调用
    if !tool_steps.is_empty() {
        summary.push_str("\n[Tool Calls]\n");
        for step in tool_steps {
            summary.push_str(&format!("  - {} ({})\n", step.tool_name, step.tool_call_id));
        }
    }

    // 添加输出
    if !output.is_empty() {
        summary.push_str("\n[Assistant]\n");
        if output.chars().count() > 2000 {
            summary.push_str(&format!(
                "{}...\n",
                output.chars().take(2000).collect::<String>()
            ));
        } else {
            summary.push_str(output);
            summary.push('\n');
        }
    }

    // 添加错误信息
    if let Some(err) = error_msg {
        summary.push_str(&format!("\n[Error]\n{}\n", err));
    }

    summary.push_str("\n════════════════════════════════════════════════════════════\n");
    summary
}
