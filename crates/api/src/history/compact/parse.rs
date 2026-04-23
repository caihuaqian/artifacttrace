//! Trace file parsing for compact operations

use artifacttrace_llm::ChatMessage;
use super::super::RunInfo;

/// 从 run 列表加载消息
pub fn load_messages_from_runs(runs: &[RunInfo]) -> Result<Vec<ChatMessage>, String> {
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