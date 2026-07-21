//! Stream Output Parser - 解析外部智能体的 stdout 流
//!
//! 将原始 stdout 文本（codex 的 JSONL 或 claude 的纯文本）解析成统一的可读片段。
//!
//! 设计目标：
//! - 给前端的接口一致：都是 ExternalCallOutputChunk，通过 content_type 区分
//! - 自动识别格式：JSON 行按结构化事件解析，非 JSON 行原样转发
//! - 行缓冲：PTY 读取可能截断行，需要缓冲到完整行再解析
//!
//! content_type 约定：
//! - "message"  - 智能体的文本回复（可读）
//! - "action"   - 工具调用开始（如执行命令、搜索）
//! - "result"   - 工具调用结果
//! - "thinking" - 思考过程
//! - "error"    - 错误输出
//! - "text"     - 未识别的普通文本（原样）

use serde_json::Value;

/// 解析出的可读片段
pub struct ParsedChunk {
    /// 可读内容
    pub content: String,
    /// 内容类型（message/action/result/thinking/error/text）
    pub content_type: String,
}

/// 流式输出解析器（有状态，维护行缓冲）
pub struct StreamOutputParser {
    /// 不完整行的缓冲区
    buffer: String,
}

impl StreamOutputParser {
    pub fn new() -> Self {
        Self { buffer: String::new() }
    }

    /// 输入一段原始文本，返回解析出的可读片段列表
    ///
    /// PTY 每次读取可能包含半个 JSON 行，缓冲到换行符再解析。
    pub fn feed(&mut self, chunk: &str) -> Vec<ParsedChunk> {
        self.buffer.push_str(chunk);
        let mut results = Vec::new();

        while let Some(nl) = self.buffer.find('\n') {
            let line: String = self.buffer[..nl].trim_end().to_string();
            // 移除已处理的行（含换行符）
            self.buffer = self.buffer[nl + 1..].to_string();

            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }

            if let Some(parsed) = parse_line(trimmed) {
                results.push(parsed);
            }
        }

        results
    }
}

impl Default for StreamOutputParser {
    fn default() -> Self {
        Self::new()
    }
}

/// 解析单行：先尝试 JSON（codex 事件），否则当普通文本
///
/// 规则：
/// - 合法 JSON 行：按结构化事件解析。认识的格式提取可读内容；不认识的事件跳过（返回 None），
///   避免把原始 JSON 当文本显示给用户。
/// - 非法 JSON（以 { 开头但解析失败）：可能是带 { 的普通文本，原样当文本。
/// - 非 JSON 行：原样当文本（claude 等纯文本输出）。
fn parse_line(line: &str) -> Option<ParsedChunk> {
    // 快速判断：JSON 行通常以 { 开头
    if line.starts_with('{') {
        if let Ok(v) = serde_json::from_str::<Value>(line) {
            // 合法 JSON：按事件解析（不认识的返回 None 跳过）
            return parse_structured_event(&v);
        }
        // 非法 JSON：fall through 当文本
    }
    // 非 JSON：原样作为文本
    Some(ParsedChunk {
        content: line.to_string(),
        content_type: "text".to_string(),
    })
}

/// 解析结构化事件（codex JSONL 格式）
///
/// codex 事件类型示例：
/// - {"type":"item.completed","item":{"type":"agent_message","text":"..."}}
/// - {"type":"item.started","item":{"type":"command_execution","command":"...","status":"in_progress"}}
/// - {"type":"item.completed","item":{"type":"command_execution","command":"...","aggregated_output":"...","exit_code":0}}
/// - {"type":"item.started","item":{"type":"web_search","query":"..."}}
fn parse_structured_event(v: &Value) -> Option<ParsedChunk> {
    let event_type = v.get("type").and_then(|t| t.as_str())?;

    match event_type {
        "item.started" | "item.completed" => {
            let item = v.get("item")?;
            parse_item(item, event_type == "item.completed")
        }
        // thread.started / turn.started 等元事件：不展示
        _ => None,
    }
}

/// 解析 item（codex 的具体动作）
fn parse_item(item: &Value, completed: bool) -> Option<ParsedChunk> {
    let item_type = item.get("type").and_then(|t| t.as_str())?;
    let status = item.get("status").and_then(|s| s.as_str()).unwrap_or("");

    match item_type {
        "agent_message" | "message" => {
            let text = item.get("text").and_then(|t| t.as_str())?;
            if text.is_empty() {
                return None;
            }
            Some(ParsedChunk {
                content: text.to_string(),
                content_type: "message".to_string(),
            })
        }
        "command_execution" | "shell" | "local_shell_call" => {
            let cmd = item.get("command").and_then(|c| c.as_str()).unwrap_or("");
            // completed 时优先展示输出摘要
            if completed {
                let output = item
                    .get("aggregated_output")
                    .and_then(|o| o.as_str())
                    .unwrap_or("");
                let exit_code = item.get("exit_code").and_then(|e| e.as_i64());
                let content = if !output.is_empty() {
                    // 截断过长的输出
                    let preview = if output.len() > 500 {
                        format!("{}...(截断)", &output[..500])
                    } else {
                        output.to_string()
                    };
                    format!("$ {}\n{}", cmd, preview)
                } else {
                    format!("$ {}", cmd)
                };
                let content_type = if exit_code == Some(0) { "result" } else { "error" };
                Some(ParsedChunk {
                    content,
                    content_type: content_type.to_string(),
                })
            } else {
                Some(ParsedChunk {
                    content: format!("$ {}", cmd),
                    content_type: "action".to_string(),
                })
            }
        }
        "web_search" => {
            let query = item
                .get("query")
                .and_then(|q| q.as_str())
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    item.get("action")
                        .and_then(|a| a.get("query"))
                        .and_then(|q| q.as_str())
                })
                .unwrap_or("");
            let label = if completed { "🔍 搜索完成" } else { "🔍 搜索中" };
            Some(ParsedChunk {
                content: if query.is_empty() {
                    label.to_string()
                } else {
                    format!("{}: {}", label, query)
                },
                content_type: "action".to_string(),
            })
        }
        "file_change" | "file_edit" => {
            let path = item.get("path").and_then(|p| p.as_str()).unwrap_or("");
            let label = if completed || status == "completed" {
                "✏️ 已修改"
            } else {
                "✏️ 修改中"
            };
            Some(ParsedChunk {
                content: if path.is_empty() {
                    label.to_string()
                } else {
                    format!("{}: {}", label, path)
                },
                content_type: "action".to_string(),
            })
        }
        "reasoning" => {
            let text = item
                .get("text")
                .or_else(|| item.get("summary"))
                .and_then(|t| t.as_str())?;
            if text.is_empty() {
                return None;
            }
            Some(ParsedChunk {
                content: text.to_string(),
                content_type: "thinking".to_string(),
            })
        }
        // 未知 item 类型：不展示，避免噪音
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_plain_text_passthrough() {
        let mut parser = StreamOutputParser::new();
        // 非 JSON 文本原样转发（claude 的输出）
        let chunks = parser.feed("Hello world\n");
        assert_eq!(chunks.len(), 1);
        assert_eq!(chunks[0].content, "Hello world");
        assert_eq!(chunks[0].content_type, "text");
    }

    #[test]
    fn test_codex_agent_message() {
        let mut parser = StreamOutputParser::new();
        let line = r#"{"type":"item.completed","item":{"id":"item_0","type":"agent_message","text":"我来处理这个任务"}}"#;
        let chunks = parser.feed(&format!("{}\n", line));
        assert_eq!(chunks.len(), 1);
        assert_eq!(chunks[0].content, "我来处理这个任务");
        assert_eq!(chunks[0].content_type, "message");
    }

    #[test]
    fn test_codex_command_execution() {
        let mut parser = StreamOutputParser::new();
        // started
        let started = r#"{"type":"item.started","item":{"id":"item_1","type":"command_execution","command":"ls -la","status":"in_progress"}}"#;
        let chunks = parser.feed(&format!("{}\n", started));
        assert_eq!(chunks.len(), 1);
        assert_eq!(chunks[0].content, "$ ls -la");
        assert_eq!(chunks[0].content_type, "action");

        // completed
        let completed = r#"{"type":"item.completed","item":{"id":"item_1","type":"command_execution","command":"ls -la","aggregated_output":"file1.txt\nfile2.txt","exit_code":0,"status":"completed"}}"#;
        let chunks = parser.feed(&format!("{}\n", completed));
        assert_eq!(chunks.len(), 1);
        assert!(chunks[0].content.contains("$ ls -la"));
        assert!(chunks[0].content.contains("file1.txt"));
        assert_eq!(chunks[0].content_type, "result");
    }

    #[test]
    fn test_line_buffering() {
        let mut parser = StreamOutputParser::new();
        // 分两次 feed 同一行（模拟 PTY 截断）
        let chunks1 = parser.feed(r#"{"type":"item.completed","item":{"id":"item_0","#);
        assert!(chunks1.is_empty()); // 不完整行，不解析
        let chunks2 = parser.feed("\"type\":\"agent_message\",\"text\":\"hi\"}}\n");
        assert_eq!(chunks2.len(), 1);
        assert_eq!(chunks2[0].content, "hi");
    }

    #[test]
    fn test_thread_event_ignored() {
        let mut parser = StreamOutputParser::new();
        let line = r#"{"type":"thread.started","thread_id":"abc"}"#;
        let chunks = parser.feed(&format!("{}\n", line));
        assert!(chunks.is_empty()); // 元事件不展示
    }

    #[test]
    fn test_invalid_json_fallback() {
        let mut parser = StreamOutputParser::new();
        // 以 { 开头但不是合法 JSON，应原样转发
        let chunks = parser.feed("{broken json\n");
        assert_eq!(chunks.len(), 1);
        assert_eq!(chunks[0].content, "{broken json");
        assert_eq!(chunks[0].content_type, "text");
    }
}
