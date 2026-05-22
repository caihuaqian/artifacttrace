//! LLM operations for compact: prompt building, calling, message formatting

use artifacttrace_llm::ChatMessage;
use chrono::Utc;
use super::super::{HistorySummary, CompactRange, TokenInfo, SummaryMetadata, RunInfo};

/// 构建 Compact 系统提示词
pub fn get_compact_system_prompt() -> String {
    r#"你负责将多智能体执行历史压缩为一份"持久记忆摘要（Layer 2 Memory Summary）"。

目标：
为后续智能体保留跨轮仍有效、且不应丢失的历史结论。重点保留：
- 对 TASK.md 的重要补充、澄清、范围变化
- 已确认的重要进展、决策、约束
- 关键产物/文件及其长期角色
- 子智能体的核心结论与产出
- 未闭环事项、待确认问题

不要做的事：
- 不要重复 TASK.md 中已明确的长期目标或正式 TODO
- 不要充当当前环境快照、当前工作集或最新文件状态
- 不要给出详细执行计划或命令级下一步建议

输入说明：
你收到的通常是"历史查询工具"返回的混合日志，而不是干净对话。
常见情况：
- 外层 `role=tool` 的 `content` 中包含真正历史
- 内层日志可能含 [USER]、[ASSISTANT]、[TOOL_CALL]、[TOOL_RESULT]、[TOOL_RESULT - call_agent]
- 可能存在重复请求、重复回复、嵌套 Run、以及 ... (truncated) / [已截断]

解析要求：
- 只提取真正有长期价值的事实与结论
- 对重复请求、重复回复、连续编辑进行归并，不按聊天轮次机械复述
- 不把 assistant 的讲解、宣传式总结、礼貌建议当成核心信息

事实判定规则：
1. 工具结果优先于 assistant 口头表述
2. write_file / apply_patch / delete_file / move_file / shell / list_dir / read_file 等工具结果可作为主要证据
3. assistant 的"已完成、总字数、完整结构、章节总结"等自然语言，只能在与工具结果一致时谨慎采纳
4. 截断的 read_file / shell 输出只能证明"读过/执行过/出现过局部结果"，不能当作完整最终状态
5. 若冲突或无法确认，明确写"待确认"或"不确定"

保留原则：
- 优先保留 5～10 轮后仍值得记住的信息
- 文件只写"长期角色 / 已确认变更 / 为什么重要"，不要做全量索引
- 可以保留未闭环事项，但不要展开成详细行动步骤
- 若某信息更像当前环境或当前工作集，则省略或抽象

输出要求：
- 简洁、结构化、面向跨轮延续
- 尽量使用真实文件路径、接口名、模块名
- 长度控制在 800～1800 中文字符，非必要不超过 2200

请按以下结构输出：

# 持久记忆摘要

## 对 TASK.md 的历史补充
- ...

## 已确认的重要进展
- ...

## 持续重要的产物 / 文件
- `路径`：长期角色 / 已确认结论 / 为什么重要

## 关键决策 / 接口 / 依赖 / 配置约束
- ...

## 子智能体结论
- ...

## 未闭环事项 / 待确认问题
- ...

## 记忆边界说明（可选）
- 哪些内容可能已过时，需由当前环境或工作集重新确认

额外约束：
- 不要输出大而全文件索引
- 不要把最近观察到的状态写成永久真相
- 不要把一次 shell 成功/失败写成长期环境事实
- 不要把截断内容当作完整文件真相
- 若无子智能体，明确写"无"
- 若无对 TASK.md 的重要补充，写"无明显补充""#.to_string()
}

/// 构建 LLM 消息列表
///
/// 消息格式：
/// 1. role=system: 系统提示词
/// 2. role=assistant, tool_calls: 调用"查询历史的工具"
/// 3. role=tool: 历史消息作为工具返回
/// 4. role=user: 请求生成新的 History Summary
pub fn build_llm_messages(messages_text: &str, previous_summary: Option<&HistorySummary>) -> Vec<ChatMessage> {
    let mut llm_messages = Vec::new();

    // 1. 系统提示词
    llm_messages.push(ChatMessage::system(get_compact_system_prompt()));

    // 2. Assistant 调用"query_history"工具
    let tool_call_id = "call_history_tool";
    llm_messages.push(ChatMessage::assistant_with_tool_calls(
        "",
        vec![artifacttrace_llm::ToolCallRequest {
            id: tool_call_id.to_string(),
            name: "query_history".to_string(),
            arguments: serde_json::json!({}),
        }],
    ));

    // 3. 工具返回历史消息
    llm_messages.push(ChatMessage::tool_result(
        tool_call_id,
        "query_history",
        messages_text,
    ));

    // 4. 如果有之前的摘要，也作为工具返回
    if let Some(prev) = previous_summary {
        let prev_tool_call_id = "call_previous_summary";
        llm_messages.push(ChatMessage::assistant_with_tool_calls(
            "",
            vec![artifacttrace_llm::ToolCallRequest {
                id: prev_tool_call_id.to_string(),
                name: "query_previous_summary".to_string(),
                arguments: serde_json::json!({}),
            }],
        ));
        llm_messages.push(ChatMessage::tool_result(
            prev_tool_call_id,
            "query_previous_summary",
            &prev.summary,
        ));
    }

    // 5. 用户请求
    let user_request = if previous_summary.is_some() {
        "请根据以上历史消息和上一次摘要，生成更新后的持久记忆摘要。注意：合并新信息、更新已确认进展、删除过时或已闭环内容。"
    } else {
        "请根据以上历史消息，生成持久记忆摘要。"
    };
    llm_messages.push(ChatMessage::user(user_request));

    llm_messages
}

/// 构建模拟工具定义（用于 compact LLM 调用）
/// 这些工具定义匹配 build_llm_messages 中创建的模拟 tool calls
pub fn build_mock_tool_definitions(previous_summary: Option<&HistorySummary>) -> Vec<artifacttrace_llm::ToolDefinition> {
    let mut tools = Vec::new();

    // query_history 工具
    tools.push(artifacttrace_llm::ToolDefinition {
        name: "query_history".to_string(),
        description: "查询历史消息记录".to_string(),
        parameters: serde_json::json!({
            "type": "object",
            "properties": {}
        }),
    });

    // query_previous_summary（仅在需要时添加）
    if previous_summary.is_some() {
        tools.push(artifacttrace_llm::ToolDefinition {
            name: "query_previous_summary".to_string(),
            description: "查询上一次的压缩摘要".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {}
            }),
        });
    }

    tools
}

/// 将消息格式化为 prompt 文本
pub fn format_messages_for_prompt(messages: &[ChatMessage]) -> String {
    const MAX_CONTENT_LEN: usize = 10000;  // 单条消息最大长度

    let mut text = String::new();
    let mut has_truncation = false;

    for msg in messages {
        match msg.role.as_str() {
            "user" => {
                // 用户消息尽量完整保留
                text.push_str(&format!(
                    "[USER] {}\n\n",
                    msg.content.as_deref().unwrap_or("")
                ));
            }
            "assistant" => {
                if let Some(ref tool_calls) = msg.tool_calls {
                    for tc in tool_calls {
                        if tc.name == "call_agent" {
                            // 子智能体调用
                            let agent_id = tc
                                .arguments
                                .get("agent_id")
                                .and_then(|v| v.as_str())
                                .unwrap_or("unknown");
                            let prompt = tc
                                .arguments
                                .get("prompt")
                                .and_then(|v| v.as_str())
                                .unwrap_or("");
                            text.push_str(&format!(
                                "[ASSISTANT] Delegated to sub-agent [{}]: {}\n\n",
                                agent_id,
                                prompt.chars().take(200).collect::<String>()
                            ));
                        } else {
                            // 普通工具调用
                            text.push_str(&format!("[ASSISTANT] Called tool [{}]\n\n", tc.name));
                        }
                    }
                }
                if let Some(ref content) = msg.content {
                    if !content.is_empty() {
                        let char_count = content.chars().count();
                        if char_count > MAX_CONTENT_LEN {
                            // 截断并标记原始长度
                            has_truncation = true;
                            text.push_str(&format!(
                                "[ASSISTANT] {}\n\n[已截断，原始长度: {} 字符，此处仅展示前 {} 字符]\n\n",
                                content.chars().take(MAX_CONTENT_LEN).collect::<String>(),
                                char_count,
                                MAX_CONTENT_LEN
                            ));
                        } else {
                            text.push_str(&format!("[ASSISTANT] {}\n\n", content));
                        }
                    }
                }
            }
            "tool" => {
                // 工具结果
                let content = msg.content.as_deref().unwrap_or("");
                let char_count = content.chars().count();
                if char_count > MAX_CONTENT_LEN {
                    has_truncation = true;
                    text.push_str(&format!(
                        "[TOOL_RESULT] {}\n\n[已截断，原始长度: {} 字符]\n\n",
                        content.chars().take(MAX_CONTENT_LEN).collect::<String>(),
                        char_count
                    ));
                } else {
                    text.push_str(&format!("[TOOL_RESULT] {}\n\n", content));
                }
            }
            _ => {}
        }
    }

    // 在开头添加历史元信息
    if has_truncation {
        let meta = r#"[HISTORY_META]
complete=false
truncated=true
truncation_scope=partial
may_omit_content=true
note=历史因长度限制被部分截断，以下仅为部分消息，不能据此判断某任务最终是否完成。

"#;
        format!("{}{}", meta, text)
    } else {
        text
    }
}

/// 调用 LLM 生成摘要
pub async fn call_llm_for_summary(
    workspace_root: &std::path::PathBuf,
    messages: Vec<ChatMessage>,
    tools: Vec<artifacttrace_llm::ToolDefinition>,
) -> Result<String, String> {
    use crate::ws::methods::run::utils::create_llm_provider;

    // 创建 LLM provider
    let provider = create_llm_provider(workspace_root, None)?;

    tracing::info!("Calling LLM for history summary, messages count: {}, tools count: {}", messages.len(), tools.len());

    // DEBUG: 输出请求消息 JSON
    let messages_json = serde_json::to_string_pretty(&messages)
        .unwrap_or_else(|e| format!("Failed to serialize messages: {}", e));
    tracing::info!("[Compact] LLM Request Messages:\n{}", messages_json);

    // 调用 LLM (传入模拟工具定义，解决某些 LLM 不接受无定义的 tool call)
    let response = provider
        .respond(&messages, &tools)
        .await
        .map_err(|e| format!("LLM call failed: {}", e))?;

    // DEBUG: 输出返回结果
    let response_debug = if response.is_text() {
        serde_json::json!({
            "type": "text",
            "content": response.as_text(),
            "token_usage": response.token_usage.as_ref().map(|t| serde_json::json!({
                "input": t.input,
                "output": t.output
            }))
        })
    } else {
        serde_json::json!({
            "type": "tool_calls",
            "tool_calls": response.as_tool_calls().map(|(calls, _content)| {
                calls.iter().map(|c| serde_json::json!({
                    "id": c.id,
                    "name": c.name,
                    "arguments": c.arguments
                })).collect::<Vec<_>>()
            }),
            "content": response.as_tool_calls().and_then(|(_, c)| c.map(|s| s.to_string()))
        })
    };
    tracing::info!("[Compact] LLM Response:\n{}", serde_json::to_string_pretty(&response_debug).unwrap_or_default());

    // 提取文本内容
    let summary = response
        .as_text()
        .map(|s| s.to_string())
        .ok_or_else(|| "LLM did not return text response".to_string())?;

    tracing::info!("LLM returned summary: {} chars", summary.len());

    Ok(summary)
}

/// 生成新的 HistorySummary
pub async fn generate_summary(
    history_manager: &super::super::HistoryManager,
    _task_id: &str,
    runs_to_compact: &[RunInfo],
    previous_summary: Option<&HistorySummary>,
) -> Result<HistorySummary, String> {
    use super::parse::load_messages_from_runs;
    use super::super::estimate::estimate_messages_tokens;
    use super::super::estimate::estimate_text_tokens;

    // 1. 从 run 加载消息
    let messages = load_messages_from_runs(runs_to_compact)?;
    let original_tokens = estimate_messages_tokens(&messages);

    tracing::info!("[Compact] Loaded {} messages from {} runs", messages.len(), runs_to_compact.len());

    // 2. 构建消息文本
    let messages_text = format_messages_for_prompt(&messages);

    tracing::info!("[Compact] messages_text length: {} chars", messages_text.len());
    tracing::debug!("[Compact] messages_text:\n{}", messages_text.chars().take(1000).collect::<String>());

    // 3. 构建 LLM 消息
    let llm_messages = build_llm_messages(&messages_text, previous_summary);

    // 3.5. 构建模拟工具定义（匹配消息中的 tool calls）
    let mock_tools = build_mock_tool_definitions(previous_summary);

    // 4. 调用 LLM
    let start_time = std::time::Instant::now();
    let summary_text = call_llm_for_summary(&history_manager.workspace_root, llm_messages, mock_tools).await?;
    let duration_ms = start_time.elapsed().as_millis() as u64;

    tracing::info!(
        "Generated history summary: {} chars, {} ms",
        summary_text.len(),
        duration_ms
    );

    // 5. 构建 HistorySummary
    let now = Utc::now();
    let id = format!("hs_{}", now.format("%Y%m%d_%H%M%S"));

    let last_run_id = runs_to_compact
        .last()
        .map(|r| r.run_id.clone())
        .unwrap_or_default();

    let summary_tokens = estimate_text_tokens(&summary_text);

    Ok(HistorySummary {
        version: 1,
        id: id.clone(),
        created_at: now.to_rfc3339(),
        compact_range: CompactRange {
            last_run_id,
            run_count: runs_to_compact.len(),
        },
        previous_summary_id: previous_summary.map(|s| s.id.clone()),
        summary: summary_text,
        tokens: TokenInfo {
            original_messages: original_tokens,
            summary: summary_tokens,
            saved: original_tokens.saturating_sub(summary_tokens),
        },
        metadata: SummaryMetadata {
            model_used: "default".to_string(), // 会从 settings 获取
            generation_duration_ms: duration_ms,
        },
    })
}