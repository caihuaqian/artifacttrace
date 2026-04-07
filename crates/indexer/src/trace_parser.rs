//! Trace 事件解析器
//!
//! 从 trace.jsonl 提取 artifact 相关信息

use artifacttrace_core::{TraceEvent, TraceEventType, SideEffectType, DataType, RefType};
use crate::error::Result;
use crate::schema::{ArtifactRecord, RunRecord, RunFileRelation, RelationType};

/// 规范化文件路径，去掉 task_id 前缀和绝对路径前缀
fn normalize_path(path: &str, task_id: &str) -> String {
    // 去掉 task_id 前缀（如 "04-02-亦庄项目补充/outputs/..." -> "outputs/..."）
    let task_prefix = format!("{}/", task_id);
    if path.starts_with(&task_prefix) {
        return path[task_prefix.len()..].to_string();
    }

    // 去掉绝对路径中的 task_id 部分
    // 如 "/Users/.../tasks/04-02-亦庄项目补充/outputs/..." -> "outputs/..."
    if path.contains("/tasks/") {
        let parts: Vec<&str> = path.split("/tasks/").collect();
        if parts.len() > 1 {
            let after_tasks = parts[1];
            // 跳过 task_id 部分
            if after_tasks.starts_with(&task_prefix) {
                return after_tasks[task_prefix.len()..].to_string();
            } else if after_tasks.starts_with(task_id) {
                let rest = &after_tasks[task_id.len()..];
                if rest.starts_with('/') {
                    return rest[1..].to_string();
                }
            }
        }
    }

    path.to_string()
}

/// Trace 解析结果
#[derive(Debug, Clone, Default)]
pub struct TraceParseResult {
    /// Run 信息
    pub run: Option<RunRecord>,
    /// Artifact 记录
    pub artifacts: Vec<ArtifactRecord>,
    /// Run-File 关系
    pub relations: Vec<RunFileRelation>,
    /// Token 统计（累加）
    total_input_tokens: i64,
    total_output_tokens: i64,
}

impl TraceParseResult {
    /// 获取 token 统计
    pub fn token_usage(&self) -> (i64, i64) {
        (self.total_input_tokens, self.total_output_tokens)
    }

    /// 累加 token
    fn add_tokens(&mut self, input: i64, output: i64) {
        self.total_input_tokens += input;
        self.total_output_tokens += output;
    }
}

/// 解析单个 trace.jsonl 文件
pub fn parse_trace_file(
    content: &str,
    task_id: &str,
) -> Result<TraceParseResult> {
    let mut result = TraceParseResult::default();

    tracing::debug!("parse_trace_file: task_id={}", task_id);

    for line in content.lines() {
        if line.trim().is_empty() {
            continue;
        }

        let event: TraceEvent = match serde_json::from_str(line) {
            Ok(e) => e,
            Err(e) => {
                tracing::warn!("Failed to parse trace event: {}", e);
                continue;
            }
        };

        let step_id = event.step_id.clone();

        // 处理 Run 生命周期事件
        if event.event_type == TraceEventType::RunStarted {
            tracing::debug!(
                "  [RunStarted] run_id={}, agent_id={}",
                event.run_id,
                event.agent_id.as_deref().unwrap_or("-")
            );
            let run = RunRecord {
                run_id: event.run_id.clone(),
                task_id: task_id.to_string(),
                agent_id: event.agent_id.clone(),
                status: "started".to_string(),
                started_at: Some(event.timestamp),
                finished_at: None,
                input_tokens: None,
                output_tokens: None,
            };
            result.run = Some(run);
        } else if event.event_type == TraceEventType::RunCompleted {
            tracing::debug!("  [RunCompleted] run_id={}", event.run_id);
            if let Some(mut run) = result.run.take() {
                run.status = "completed".to_string();
                run.finished_at = Some(event.timestamp);
                // 写入 token 统计
                let (input, output) = result.token_usage();
                run.input_tokens = Some(input);
                run.output_tokens = Some(output);
                tracing::debug!("  [RunCompleted] token usage: input={}, output={}", input, output);
                result.run = Some(run);
            }
        } else if event.event_type == TraceEventType::RunFailed {
            tracing::debug!("  [RunFailed] run_id={}", event.run_id);
            if let Some(mut run) = result.run.take() {
                run.status = "failed".to_string();
                run.finished_at = Some(event.timestamp);
                // 写入 token 统计（即使失败也可能有 token 消耗）
                let (input, output) = result.token_usage();
                run.input_tokens = Some(input);
                run.output_tokens = Some(output);
                result.run = Some(run);
            }
        }

        // 处理 ModelCallStarted - 包括用户输入和文件读取
        if event.event_type == TraceEventType::ModelCallStarted {
            if let Some(tail) = &event.tail {
                for input in &tail.inputs {
                    // 只处理 File 类型
                    if input.data_type == DataType::File {
                        let data_id = normalize_path(&input.data_id, task_id);

                        // 如果是读取操作，记录关系
                        if input.ref_type == RefType::Read || input.ref_type == RefType::PromptInjection {
                            tracing::debug!(
                                "  [ModelCallStarted] run_id={}, step_id={:?}, data_type=file, data_id={}, relation=read",
                                event.run_id,
                                step_id,
                                data_id
                            );

                            let relation = RunFileRelation::new(
                                event.run_id.clone(),
                                step_id.clone(),
                                task_id.to_string(),
                                data_id,
                                "file".to_string(),
                                RelationType::Read,
                            );

                            result.relations.push(relation);
                        }
                    }
                }
            }
        }

        // 处理 ModelCallCompleted - 大模型输出
        if event.event_type == TraceEventType::ModelCallCompleted {
            // 累加 token 使用量
            if let Some(head) = &event.head {
                if let Some(token_usage) = &head.token_usage {
                    result.add_tokens(token_usage.input as i64, token_usage.output as i64);
                    tracing::debug!(
                        "  [ModelCallCompleted] token: +{} in, +{} out (total: {} in, {} out)",
                        token_usage.input, token_usage.output,
                        result.total_input_tokens, result.total_output_tokens
                    );
                }
            }

            if let Some(head) = &event.head {
                for output in &head.outputs {
                    // 处理 text 和 tool_call_request 类型
                    match output.data_type {
                        DataType::Text => {
                            let data_id = output.data_id.clone();

                            tracing::debug!(
                                "  [ModelCallCompleted] run_id={}, step_id={:?}, data_type=model_output, data_id={}, relation=write",
                                event.run_id,
                                step_id,
                                data_id
                            );

                            let relation = RunFileRelation::new(
                                event.run_id.clone(),
                                step_id.clone(),
                                task_id.to_string(),
                                data_id,
                                "model_output".to_string(),
                                RelationType::Write,
                            );

                            result.relations.push(relation);
                        }
                        DataType::ToolCallRequest => {
                            // 工具调用请求也是一种"产出"
                            let data_id = output.data_id.clone();

                            tracing::debug!(
                                "  [ModelCallCompleted] run_id={}, step_id={:?}, data_type=tool_call_request, data_id={}, relation=write",
                                event.run_id,
                                step_id,
                                data_id
                            );

                            let relation = RunFileRelation::new(
                                event.run_id.clone(),
                                step_id.clone(),
                                task_id.to_string(),
                                data_id,
                                "tool_call_request".to_string(),
                                RelationType::Write,
                            );

                            result.relations.push(relation);
                        }
                        _ => {}
                    }
                }
            }
        }

        // 处理 ToolCallCompleted - 文件创建/修改
        if event.event_type == TraceEventType::ToolCallCompleted {
            if let Some(head) = &event.head {
                // 1. 从 side_effects 提取（传统方式）
                for side_effect in &head.side_effects {
                    if matches!(
                        side_effect.effect_type,
                        SideEffectType::FileCreated | SideEffectType::FileModified
                    ) {
                        // 规范化路径
                        let data_id = normalize_path(&side_effect.affected_data.data_id, task_id);

                        let relation_type = if side_effect.effect_type == SideEffectType::FileCreated {
                            RelationType::Write
                        } else {
                            RelationType::Modify
                        };

                        tracing::debug!(
                            "  [ToolCallCompleted] run_id={}, step_id={:?}, effect={:?}, data_id={}, relation={:?}",
                            event.run_id,
                            step_id,
                            side_effect.effect_type,
                            data_id,
                            relation_type
                        );

                        let relation = RunFileRelation::new(
                            event.run_id.clone(),
                            step_id.clone(),
                            task_id.to_string(),
                            data_id,
                            "file".to_string(),
                            relation_type,
                        );

                        result.relations.push(relation);
                    }
                }

                // 2. 从 outputs 提取文件写入（新格式支持）
                for output in &head.outputs {
                    if output.data_type == DataType::File
                        && (output.ref_type == RefType::Write || output.ref_type == RefType::Modify)
                    {
                        let data_id = normalize_path(&output.data_id, task_id);

                        let relation_type = if output.ref_type == RefType::Modify {
                            RelationType::Modify
                        } else {
                            RelationType::Write
                        };

                        tracing::debug!(
                            "  [ToolCallCompleted] run_id={}, step_id={:?}, output file, data_id={}, relation={:?}",
                            event.run_id,
                            step_id,
                            data_id,
                            relation_type
                        );

                        // 检查是否已存在，避免重复
                        let exists = result.relations.iter().any(|r|
                            r.run_id == event.run_id &&
                            r.data_id == data_id &&
                            matches!(r.relation_type, RelationType::Write | RelationType::Modify)
                        );

                        if !exists {
                            let relation = RunFileRelation::new(
                                event.run_id.clone(),
                                step_id.clone(),
                                task_id.to_string(),
                                data_id,
                                "file".to_string(),
                                relation_type,
                            );

                            result.relations.push(relation);
                        }
                    }
                }
            }
        }

        // 处理 ToolCallStarted - 从 tail.inputs 提取文件读取
        if event.event_type == TraceEventType::ToolCallStarted {
            if let Some(tail) = &event.tail {
                // 从 tail.inputs 提取文件读取（与 ModelCallStarted 相同的逻辑）
                for input in &tail.inputs {
                    if input.data_type == DataType::File {
                        let data_id = normalize_path(&input.data_id, task_id);

                        if input.ref_type == RefType::Read || input.ref_type == RefType::PromptInjection {
                            tracing::debug!(
                                "  [ToolCallStarted] run_id={}, step_id={:?}, tool={}, data_id={}, relation=read",
                                event.run_id,
                                step_id,
                                tail.algorithm.algo_id,
                                data_id
                            );

                            let relation = RunFileRelation::new(
                                event.run_id.clone(),
                                step_id.clone(),
                                task_id.to_string(),
                                data_id,
                                "file".to_string(),
                                RelationType::Read,
                            );

                            result.relations.push(relation);
                        }
                    }
                }
            }
        }
    }

    tracing::debug!(
        "parse_trace_file done: task_id={}, relations={}",
        task_id,
        result.relations.len()
    );

    Ok(result)
}

/// 从文件路径解析 trace.jsonl
pub fn parse_trace_from_path(
    path: &std::path::Path,
    task_id: &str,
) -> Result<TraceParseResult> {
    tracing::debug!("parse_trace_from_path: path={:?}, task_id={}", path, task_id);
    let content = std::fs::read_to_string(path)?;
    parse_trace_file(&content, task_id)
}