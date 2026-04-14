//! Compact operation for generating history summaries.

use super::{CompactResult, HistoryManager, HistorySummary, RunInfo, TokenInfo, SummaryMetadata, CompactRange};
use artifacttrace_llm::ChatMessage;
use chrono::Utc;

/// 执行 Compact 操作
///
/// # 参数
/// - `history_manager`: HistoryManager 实例
/// - `task_id`: 任务 ID
/// - `agent_id`: Agent ID（可选，用于 workgroup 模式）
/// - `keep_recent`: 保留最近的消息数量
pub async fn compact_history(
    history_manager: &HistoryManager,
    task_id: &str,
    _agent_id: Option<&str>,
    keep_recent: usize,
) -> Result<CompactResult, String> {
    // 1. 获取上一个 summary
    let previous_summary = load_latest_summary(history_manager, task_id).await?;

    // 2. 确定要 compact 的 run 范围
    let start_run_id = previous_summary
        .as_ref()
        .map(|s| s.compact_range.last_run_id.clone());

    let runs_to_compact = get_runs_to_compact(history_manager, task_id, start_run_id.as_deref(), keep_recent)?;

    if runs_to_compact.is_empty() {
        return Err("No new runs to compact".into());
    }

    // 3. 生成新 summary
    let new_summary = generate_summary(
        history_manager,
        task_id,
        &runs_to_compact,
        previous_summary.as_ref(),
    )
    .await?;

    // 4. 保存到文件
    save_summary(history_manager, task_id, &new_summary).await?;

    // 5. 更新缓存
    {
        let mut states = history_manager.task_states.write().await;
        use super::TaskHistoryState;
        states.insert(
            task_id.to_string(),
            TaskHistoryState {
                task_id: task_id.to_string(),
                summary: Some(new_summary.summary.clone()),
                last_compacted_run_id: Some(new_summary.compact_range.last_run_id.clone()),
                keep_recent_count: keep_recent,
                last_updated: std::time::Instant::now(),
            },
        );
    }

    Ok(CompactResult {
        summary_id: new_summary.id.clone(),
        compacted_runs: runs_to_compact.len(),
        original_tokens: new_summary.tokens.original_messages,
        summary_tokens: new_summary.tokens.summary,
        saved_tokens: new_summary.tokens.saved,
    })
}

/// 加载最新的 HistorySummary
async fn load_latest_summary(
    history_manager: &HistoryManager,
    task_id: &str,
) -> Result<Option<HistorySummary>, String> {
    let history_dir = history_manager.get_history_dir(task_id);

    if !history_dir.exists() {
        return Ok(None);
    }

    let mut files: Vec<String> = std::fs::read_dir(&history_dir)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok())
        .filter(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            name.starts_with("hs_") && name.ends_with(".json")
        })
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();

    if files.is_empty() {
        return Ok(None);
    }

    files.sort();
    files.reverse();

    let latest_file = history_dir.join(&files[0]);
    let content = std::fs::read_to_string(&latest_file).map_err(|e| e.to_string())?;
    let summary: HistorySummary = serde_json::from_str(&content).map_err(|e| e.to_string())?;

    Ok(Some(summary))
}

/// 获取要 compact 的 run 列表
fn get_runs_to_compact(
    history_manager: &HistoryManager,
    task_id: &str,
    start_after_run_id: Option<&str>,
    keep_recent: usize,
) -> Result<Vec<RunInfo>, String> {
    let at_run_dir = history_manager
        .workspace_root
        .join("tasks")
        .join(task_id)
        .join(".at")
        .join("run");

    if !at_run_dir.exists() {
        return Ok(Vec::new());
    }

    // 列出所有 run 目录
    let mut run_dirs: Vec<RunInfo> = std::fs::read_dir(&at_run_dir)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok())
        .filter(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            name.starts_with("run_")
        })
        .filter_map(|e| {
            let run_id = e.file_name().to_string_lossy().to_string();
            let run_dir = e.path();
            let created_at = run_dir.metadata().ok()?.created().ok();
            Some(RunInfo {
                run_id,
                run_dir,
                created_at,
            })
        })
        .collect();

    // 按创建时间排序（旧的在前）
    run_dirs.sort_by(|a, b| {
        let a_time = a.created_at.unwrap_or(std::time::SystemTime::UNIX_EPOCH);
        let b_time = b.created_at.unwrap_or(std::time::SystemTime::UNIX_EPOCH);
        a_time.cmp(&b_time)
    });

    // 找到 start_after_run_id 的位置
    let start_index = match start_after_run_id {
        Some(run_id) => run_dirs
            .iter()
            .position(|r| &r.run_id == run_id)
            .map(|pos| pos + 1)
            .unwrap_or(0),
        None => 0,
    };

    // 排除最近 keep_recent 个 run
    let effective_keep = keep_recent;
    let total_runs = run_dirs.len();
    let end_index = if total_runs > effective_keep {
        total_runs - effective_keep
    } else {
        return Ok(Vec::new()); // 没有足够的 run 可以 compact
    };

    let runs_to_compact: Vec<RunInfo> = run_dirs
        .into_iter()
        .skip(start_index)
        .take(end_index - start_index)
        .collect();

    Ok(runs_to_compact)
}

/// 生成新的 HistorySummary
async fn generate_summary(
    history_manager: &HistoryManager,
    _task_id: &str,
    runs_to_compact: &[RunInfo],
    previous_summary: Option<&HistorySummary>,
) -> Result<HistorySummary, String> {
    // 1. 从 run 加载消息
    let messages = load_messages_from_runs(runs_to_compact)?;
    let original_tokens = super::estimate::estimate_messages_tokens(&messages);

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

    let summary_tokens = super::estimate::estimate_text_tokens(&summary_text);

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

/// 从 run 列表加载消息
fn load_messages_from_runs(runs: &[RunInfo]) -> Result<Vec<ChatMessage>, String> {
    let mut messages = Vec::new();

    for run_info in runs {
        let trace_file = run_info.run_dir.join("trace.jsonl");
        if !trace_file.exists() {
            continue;
        }

        let run_messages = parse_trace_file(&trace_file)?;
        messages.extend(run_messages);
    }

    Ok(messages)
}

/// 解析 trace.jsonl 文件
fn parse_trace_file(trace_file: &std::path::Path) -> Result<Vec<ChatMessage>, String> {
    use std::io::{BufRead, BufReader};
    use std::fs::File;

    let file = File::open(trace_file).map_err(|e| e.to_string())?;
    let reader = BufReader::new(file);
    let mut messages = Vec::new();

    for line in reader.lines() {
        let line = line.map_err(|e| e.to_string())?;
        if line.is_empty() {
            continue;
        }

        // 解析 JSON 行
        if let Ok(event) = serde_json::from_str::<serde_json::Value>(&line) {
            if let Some(event_type) = event.get("event_type").and_then(|v| v.as_str()) {
                match event_type {
                    "model_call_started" => {
                        // 提取用户输入
                        // inputs 是数组：[{"data_type": "user_input", "content": "..."}]
                        if let Some(tail) = event.get("tail") {
                            if let Some(inputs) = tail.get("inputs").and_then(|v| v.as_array()) {
                                // 遍历数组找到 user_input
                                for inp in inputs {
                                    if inp.get("data_type").and_then(|v| v.as_str()) == Some("user_input") {
                                        if let Some(content) = inp.get("content").and_then(|v| v.as_str()) {
                                            messages.push(ChatMessage {
                                                role: "user".to_string(),
                                                content: Some(content.to_string()),
                                                tool_calls: None,
                                                tool_call_id: None,
                                                name: None,
                                            });
                                        }
                                    }
                                }
                            }
                        }
                    }
                    "model_call_completed" => {
                        // 提取 assistant 回复
                        // outputs 是数组：[{"data_type": "text", "content": "..."}]
                        if let Some(head) = event.get("head") {
                            if let Some(outputs) = head.get("outputs").and_then(|v| v.as_array()) {
                                // 提取文本回复
                                for out in outputs {
                                    if out.get("data_type").and_then(|v| v.as_str()) == Some("text") {
                                        if let Some(text) = out.get("content").and_then(|v| v.as_str()) {
                                            if !text.is_empty() {
                                                messages.push(ChatMessage {
                                                    role: "assistant".to_string(),
                                                    content: Some(text.to_string()),
                                                    tool_calls: None,
                                                    tool_call_id: None,
                                                    name: None,
                                                });
                                            }
                                        }
                                    }
                                    // 提取工具调用
                                    if out.get("data_type").and_then(|v| v.as_str()) == Some("tool_call_request") {
                                        // 解析 content 中的工具调用
                                        if let Some(content) = out.get("content").and_then(|v| v.as_str()) {
                                            // content 格式: "tool_name({...})"
                                            if let Some(paren_pos) = content.find('(') {
                                                let name = content[..paren_pos].to_string();
                                                let args_str = &content[paren_pos+1..content.len().saturating_sub(1)];
                                                let arguments: serde_json::Value = if args_str.is_empty() {
                                                    serde_json::json!({})
                                                } else {
                                                    serde_json::from_str(args_str).unwrap_or(serde_json::json!({}))
                                                };
                                                let tool_call_id = out.get("data_id").and_then(|v| v.as_str()).unwrap_or("").to_string();

                                                messages.push(ChatMessage {
                                                    role: "assistant".to_string(),
                                                    content: None,
                                                    tool_calls: Some(vec![artifacttrace_llm::ToolCallRequest {
                                                        id: tool_call_id,
                                                        name,
                                                        arguments,
                                                    }]),
                                                    tool_call_id: None,
                                                    name: None,
                                                });
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    "tool_call_completed" | "tool_call_failed" => {
                        // 提取工具结果
                        if let Some(head) = event.get("head") {
                            let tool_call_id = event.get("tool_call_id")
                                .and_then(|v| v.as_str())
                                .unwrap_or_default();
                            let tool_name = event.get("tail")
                                .and_then(|t| t.get("algorithm"))
                                .and_then(|a| a.get("algo_id"))
                                .and_then(|v| v.as_str())
                                .unwrap_or_default();

                            let result = if event_type == "tool_call_completed" {
                                // 尝试从 outputs 数组中提取 tool_output
                                head.get("outputs")
                                    .and_then(|v| v.as_array())
                                    .and_then(|arr| arr.iter().find(|o| o.get("data_type").and_then(|dt| dt.as_str()) == Some("tool_output")))
                                    .and_then(|o| o.get("content").and_then(|c| c.as_str()))
                                    .unwrap_or("")
                            } else {
                                head.get("error").and_then(|v| v.as_str()).unwrap_or("Tool call failed")
                            };

                            // 截断过长的结果
                            let truncated = if result.len() > 500 {
                                format!("{}... (truncated)", result.chars().take(500).collect::<String>())
                            } else {
                                result.to_string()
                            };

                            messages.push(ChatMessage {
                                role: "tool".to_string(),
                                content: Some(truncated),
                                tool_calls: None,
                                tool_call_id: Some(tool_call_id.to_string()),
                                name: Some(tool_name.to_string()),
                            });
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    Ok(messages)
}

/// 构建 Compact 系统提示词
fn get_compact_system_prompt() -> String {
    r#"你负责压缩多智能体执行历史，生成一个可替代原始日志的"文件（Artifact）中心状态摘要"。

系统特点：
- 智能体围绕工作目录中的文件开展工作
- 历史中可能包含主智能体和多个子智能体
- 日志格式可能包含 [USER]、[ASSISTANT]、[TOOL_CALL]、[TOOL_RESULT]、[TOOL_RESULT - callagent]、嵌套 Run

你的目标：
生成一份让后续智能体无需阅读原始长历史，也能继续完成任务的摘要。

压缩原则：
1. 以文件状态、任务状态、设计决策为核心，不以聊天过程为核心。
2. 优先保留：
   - 用户目标、约束、验收方向
   - 已发现的关键文件及结论
   - 已创建/修改/删除的文件及其目的
   - 子智能体的委托任务、核心结论、产出文件
   - 关键接口、模型、依赖、配置项
   - 未完成事项、风险、待确认点
3. 强烈压缩或省略：
   - 寒暄、重复表达、无结论的中间推理
   - 大段原始工具输出
4. 若口头计划与实际文件结果冲突，优先保留已验证的文件事实。
5. 不得编造未发生的变更或完成状态；不确定时明确标注。
6. 输出必须有利于后续继续编辑文件和调度子智能体。

重要说明：
- 历史消息可能被截断（标记为 ... (truncated) 或 [已截断]），不代表任务实际中断
- 不要基于消息是否"看起来完整"来判断任务状态
- 任务状态应基于：
  1. 用户明确表达的完成/取消意图
  2. 文件操作的实际结果（是否有文件被创建/修改）
  3. 工具调用的返回状态（成功/失败）
- 如果看到截断标记，说明原始内容更长，不要假设任务"未完成"
- 如果不确定任务是否完成，标注为"待用户确认"

请按以下结构输出：

# 历史压缩摘要

## 任务目标
- ...

## 当前完成状态
- ...

## 文件索引
- `路径`
  - 状态: 已存在 / 已读取 / 已创建 / 已修改 / 未确认
  - 来源: 原有文件 / 主智能体创建 / 主智能体修改 / 子智能体创建 / 子智能体修改
  - 作用: ...
  - 当前重要性: 高 / 中 / 低
  - 备注: ...（可选）

## 关键变更
- `路径`
  - 变更类型: 创建 / 修改 / 删除 / 仅读取
  - 变更目的: ...
  - 关键事实: ...
  - 对任务的影响: ...

## 子智能体执行摘要
- `agent_id`
  - 委托任务: ...
  - 核心结论: ...
  - 产出文件: ...
  - 对主任务的影响: ...

## 关键决策 / 接口 / 依赖 / 约束
- ...

## 未完成事项 / 风险 / 待确认问题
- ...

## 建议的下一步
- ...

要求：
- 文件索引必须覆盖所有对当前任务重要的文件
- 尽量使用真实文件路径、接口名、模块名
- 语言简洁、结构化、面向执行
- 不复述无关过程，重点描述最终工作状态
- 目标长度：约 2000 个中文字符
- 可接受范围：1200～3200 字
- 复杂任务可放宽至 3500 字左右
- 非必要情况下不得超过 4000 字

压缩优先级：
- 必须保留：任务目标、当前完成状态、文件索引、关键变更、子智能体结果、关键决策、未完成事项
- 优先删除：寒暄、重复解释、低价值过程叙述、长段工具原始输出

当长度受限时，按以下顺序压缩：
1. 先压缩对话性表述
2. 再压缩中间过程
3. 最后才压缩设计决策说明
4. 不得删除关键文件索引、关键变更结果、未完成事项"#.to_string()
}

/// 构建 LLM 消息列表
///
/// 消息格式：
/// 1. role=system: 系统提示词
/// 2. role=assistant, tool_calls: 调用"查询历史的工具"
/// 3. role=tool: 历史消息作为工具返回
/// 4. role=user: 请求生成新的 History Summary
fn build_llm_messages(messages_text: &str, previous_summary: Option<&HistorySummary>) -> Vec<ChatMessage> {
    let mut llm_messages = Vec::new();

    // 1. 系统提示词
    llm_messages.push(ChatMessage::system(get_compact_system_prompt()));

    // 2. Assistant 调用"查询历史的工具"
    let tool_call_id = "call_history_tool";
    llm_messages.push(ChatMessage::assistant_with_tool_calls(
        "",
        vec![artifacttrace_llm::ToolCallRequest {
            id: tool_call_id.to_string(),
            name: "查询历史的工具".to_string(),
            arguments: serde_json::json!({}),
        }],
    ));

    // 3. 工具返回历史消息
    llm_messages.push(ChatMessage::tool_result(
        tool_call_id,
        "查询历史的工具",
        messages_text,
    ));

    // 4. 如果有之前的摘要，也作为工具返回
    if let Some(prev) = previous_summary {
        let prev_tool_call_id = "call_previous_summary";
        llm_messages.push(ChatMessage::assistant_with_tool_calls(
            "",
            vec![artifacttrace_llm::ToolCallRequest {
                id: prev_tool_call_id.to_string(),
                name: "查询上一次摘要".to_string(),
                arguments: serde_json::json!({}),
            }],
        ));
        llm_messages.push(ChatMessage::tool_result(
            prev_tool_call_id,
            "查询上一次摘要",
            &prev.summary,
        ));
    }

    // 5. 用户请求
    let user_request = if previous_summary.is_some() {
        "请根据以上历史消息和上一次摘要，生成更新后的历史压缩摘要。注意合并新信息、更新文件状态、删除过时信息。"
    } else {
        "请根据以上历史消息，生成历史压缩摘要。"
    };
    llm_messages.push(ChatMessage::user(user_request));

    llm_messages
}

/// 构建模拟工具定义（用于 compact LLM 调用）
/// 这些工具定义匹配 build_llm_messages 中创建的模拟 tool calls
fn build_mock_tool_definitions(previous_summary: Option<&HistorySummary>) -> Vec<artifacttrace_llm::ToolDefinition> {
    let mut tools = Vec::new();

    // 查询历史的工具
    tools.push(artifacttrace_llm::ToolDefinition {
        name: "查询历史的工具".to_string(),
        description: "查询历史消息记录".to_string(),
        parameters: serde_json::json!({
            "type": "object",
            "properties": {}
        }),
    });

    // 查询上一次摘要（仅在需要时添加）
    if previous_summary.is_some() {
        tools.push(artifacttrace_llm::ToolDefinition {
            name: "查询上一次摘要".to_string(),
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
fn format_messages_for_prompt(messages: &[ChatMessage]) -> String {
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
                        if tc.name == "callagent" {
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
async fn call_llm_for_summary(
    workspace_root: &std::path::PathBuf,
    messages: Vec<ChatMessage>,
    tools: Vec<artifacttrace_llm::ToolDefinition>,
) -> Result<String, String> {
    use crate::ws::methods::run::utils::create_llm_provider;

    // 创建 LLM provider
    let provider = create_llm_provider(workspace_root)?;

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

/// 保存 HistorySummary 到文件
async fn save_summary(
    history_manager: &HistoryManager,
    task_id: &str,
    summary: &HistorySummary,
) -> Result<(), String> {
    let history_dir = history_manager.get_history_dir(task_id);

    // 创建目录
    std::fs::create_dir_all(&history_dir).map_err(|e| e.to_string())?;

    // 写入文件
    let file_path = history_dir.join(format!("{}.json", summary.id));
    let json = serde_json::to_string_pretty(summary).map_err(|e| e.to_string())?;
    std::fs::write(&file_path, json).map_err(|e| e.to_string())?;

    tracing::info!("Saved history summary to {:?}", file_path);

    Ok(())
}