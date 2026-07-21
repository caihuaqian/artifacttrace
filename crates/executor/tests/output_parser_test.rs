//! Integration test for StreamOutputParser
//! 独立编译，不受 lib 内部 test cfg 的预存错误影响

use artifacttrace_executor::external_loop::StreamOutputParser;

fn line(s: &str) -> String {
    format!("{}\n", s)
}

#[test]
fn parses_codex_agent_message() {
    let mut p = StreamOutputParser::new();
    let l = r#"{"type":"item.completed","item":{"id":"item_0","type":"agent_message","text":"我来处理"}}"#;
    let chunks = p.feed(&line(l));
    assert_eq!(chunks.len(), 1);
    assert_eq!(chunks[0].content, "我来处理");
    assert_eq!(chunks[0].content_type, "message");
}

#[test]
fn parses_codex_command_action_and_result() {
    let mut p = StreamOutputParser::new();
    let started = r#"{"type":"item.started","item":{"id":"i1","type":"command_execution","command":"ls","status":"in_progress"}}"#;
    let completed = r#"{"type":"item.completed","item":{"id":"i1","type":"command_execution","command":"ls","aggregated_output":"a.txt","exit_code":0,"status":"completed"}}"#;
    let c1 = p.feed(&line(started));
    assert_eq!(c1[0].content, "$ ls");
    assert_eq!(c1[0].content_type, "action");
    let c2 = p.feed(&line(completed));
    assert_eq!(c2[0].content_type, "result");
    assert!(c2[0].content.contains("a.txt"));
}

#[test]
fn passes_through_plain_text() {
    let mut p = StreamOutputParser::new();
    let c = p.feed("claude 普通输出\n");
    assert_eq!(c[0].content, "claude 普通输出");
    assert_eq!(c[0].content_type, "text");
}

#[test]
fn buffers_partial_line() {
    let mut p = StreamOutputParser::new();
    assert!(p.feed(r#"{"type":"item.completed","#).is_empty());
    let c = p.feed("\"item\":{\"type\":\"agent_message\",\"text\":\"hi\"}}\n");
    assert_eq!(c[0].content, "hi");
}

#[test]
fn ignores_meta_events() {
    let mut p = StreamOutputParser::new();
    let c = p.feed(&line(r#"{"type":"thread.started","thread_id":"abc"}"#));
    assert!(c.is_empty());
}

#[test]
fn parses_real_codex_log_snippet() {
    let mut p = StreamOutputParser::new();
    // 用 r##"..."## 避免数据里的 "# 提前结束 raw string
    let events = vec![
        r##"{"type":"thread.started","thread_id":"019f6610"}"##,
        r##"{"type":"turn.started"}"##,
        r##"{"type":"item.completed","item":{"id":"item_0","type":"agent_message","text":"我会先核对本地任务说明"}}"##,
        r##"{"type":"item.started","item":{"id":"item_1","type":"command_execution","command":"sed TASK.md","status":"in_progress"}}"##,
        r##"{"type":"item.completed","item":{"id":"item_1","type":"command_execution","command":"sed TASK.md","aggregated_output":"# TASK: xxx","exit_code":0,"status":"completed"}}"##,
    ];
    let log: String = events.iter().map(|e| format!("{}\n", e)).collect();
    let chunks = p.feed(&log);
    // thread.started / turn.started 被忽略，剩下 3 条
    assert_eq!(chunks.len(), 3);
    assert_eq!(chunks[0].content_type, "message");
    assert!(chunks[0].content.contains("核对本地任务"));
    assert_eq!(chunks[1].content_type, "action");
    assert!(chunks[1].content.contains("sed TASK.md"));
    assert_eq!(chunks[2].content_type, "result");
    assert!(chunks[2].content.contains("# TASK: xxx"));
}
