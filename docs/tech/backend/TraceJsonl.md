# TraceJsonl.md - trace.jsonl 文件格式

## 概述

`trace.jsonl` 是 ArtifactTrace 的核心持久化文件，记录 Run 执行过程中的所有 TraceEvent。采用 JSONL（JSON Lines）格式，每行一个 JSON 对象。

---

## 文件位置

```
workspace/
├── tasks/
│   └── MM-DD-task/
│       └── .at/
│           └── run/
│               └── run_XXX/
│                   └── trace.jsonl   ← Task Run 的 trace
└── agents/
    └── {agentId}/
        └── run/
            └── run_XXX/
                └── trace.jsonl       ← Agent Run 的 trace
```

---

## 文件格式

### JSONL 格式规范

```
{"event_type":"run_started","timestamp":1716200000000,...}
{"event_type":"model_call_started","timestamp":1716200005000,...}
{"event_type":"model_call_chunk","timestamp":1716200006000,...}
{"event_type":"tool_call_started","timestamp":1716200010000,...}
{"event_type":"tool_call_completed","timestamp":1716200015000,...}
{"event_type":"run_completed","timestamp":1716200100000,...}
```

每行：
- 单个完整的 JSON 对象
- 以 `\n` 结尾
- 不包含空白行

---

## 持久化规则

只有以下事件类型会写入 trace.jsonl：

| 事件类型 | 持久化 | 说明 |
|---------|--------|------|
| `run_started` | ✓ | Run 启动 |
| `run_completed` | ✓ | Run 完成 |
| `run_failed` | ✓ | Run 失败 |
| `run_cancelled` | ✓ | Run 取消 |
| `model_call_started` | ✓ | LLM 调用开始 |
| `model_call_completed` | ✓ | LLM 调用完成 |
| `model_call_failed` | ✓ | LLM 调用失败 |
| `tool_call_started` | ✓ | 工具调用开始 |
| `tool_call_completed` | ✓ | 工具调用完成 |
| `tool_call_failed` | ✓ | 工具调用失败 |
| `model_call_chunk` | ✗ | 流式内容，不持久化 |
| `tool_call_chunk` | ✗ | 流式参数，不持久化 |
| `file_changed` | ✗ | 文件变更通知，不持久化 |
| `run_queued` | ✗ | 入队通知，不持久化 |
| `run_dequeued` | ✗ | 出队通知，不持久化 |

### should_persist() 判断

```rust
impl TraceEventType {
    pub fn should_persist(&self) -> bool {
        !matches!(self,
            TraceEventType::ModelCallChunk |
            TraceEventType::ToolCallChunk |
            TraceEventType::FileChanged |
            TraceEventType::RunQueued |
            TraceEventType::RunDequeued
        )
    }
}
```

---

## 写入时机

### Tracer 负责写入

```rust
// crates/trace/src/tracer.rs
pub struct Tracer {
    trace_path: PathBuf,      // trace.jsonl 路径
    buffer: Vec<String>,      // 写入缓冲
}

impl Tracer {
    pub fn write_event(&mut self, event: &TraceEvent) -> Result<(), TraceError> {
        // 检查是否应该持久化
        if !event.event_type.should_persist() {
            return Ok(());
        }
        
        // 序列化为 JSON
        let json = serde_json::to_string(event)?;
        
        // 写入文件
        use std::io::Write;
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .open(&self.trace_path)?;
        file.write_all(json.as_bytes())?;
        file.write_all(b"\n")?;
        
        Ok(())
    }
}
```

---

## 读取与解析

### runs.history API 解析

```rust
// handlers.rs - parse_run_from_trace()
fn parse_run_from_trace(trace_path: &PathBuf) -> serde_json::Value {
    let mut status = "pending";
    let mut started_at: Option<String> = None;
    let mut completed_at: Option<String> = None;
    
    if let Ok(content) = std::fs::read_to_string(trace_path) {
        for line in content.lines() {
            if line.is_empty() { continue; }
            
            if let Ok(json) = serde_json::from_str::<serde_json::Value>(line) {
                let event_type = json.get("event_type").and_then(|v| v.as_str());
                
                match event_type {
                    "run_started" => {
                        status = "running";
                        started_at = extract_timestamp(&json);
                    }
                    "run_completed" => {
                        status = "completed";
                        completed_at = extract_timestamp(&json);
                    }
                    "run_failed" => {
                        status = "failed";
                        completed_at = extract_timestamp(&json);
                    }
                    _ => {}
                }
            }
        }
    }
    
    serde_json::json!({
        "id": run_id,
        "status": status,
        "started_at": started_at,
        "completed_at": completed_at
    })
}
```

---

## trace.jsonl 示例

### 简单 Run 执行

```jsonl
{"event_id":"evt_001","event_type":"run_started","timestamp":1716200000000,"run_id":"run_20260417_xxx","task_id":"04-17-task","agent_id":"小蜗牛"}
{"event_id":"evt_002","event_type":"model_call_started","timestamp":1716200005000,"run_id":"run_20260417_xxx","step_id":"step_1","model_call_id":"model_1","tail":{"inputs":[{"data_type":"user_input","content":"分析代码","ref_type":"prompt_injection"}],"algorithm":{"algo_type":"model_call","algo_id":"openai"}}}
{"event_id":"evt_003","event_type":"tool_call_started","timestamp":1716200010000,"run_id":"run_20260417_xxx","tool_call_id":"tc_001","tail":{"inputs":[{"data_type":"file","data_id":"src/main.ts","ref_type":"read"}],"algorithm":{"algo_type":"tool_call","algo_id":"read_file"}}}
{"event_id":"evt_004","event_type":"tool_call_completed","timestamp":1716200015000,"run_id":"run_20260417_xxx","tool_call_id":"tc_001","head":{"outputs":[],"side_effects":[],"status":"success","duration_ms":500}}
{"event_id":"evt_005","event_type":"model_call_completed","timestamp":1716200020000,"run_id":"run_20260417_xxx","step_id":"step_1","model_call_id":"model_1","head":{"outputs":[],"status":"success","duration_ms":1500,"token_usage":{"input":500,"output":200}}}
{"event_id":"evt_006","event_type":"run_completed","timestamp":1716200100000,"run_id":"run_20260417_xxx","head":{"status":"success","duration_ms":10000,"token_usage":{"input":500,"output":200}}}
```

### 包含文件写入的 Run

```jsonl
{"event_type":"run_started",...}
{"event_type":"model_call_started",...}
{"event_type":"tool_call_started","tool_call_id":"tc_002","tail":{"algorithm":{"algo_id":"write_file"},"inputs":[{"data_type":"file","data_id":"output.ts","ref_type":"write"}]}}
{"event_type":"tool_call_completed","tool_call_id":"tc_002","head":{"side_effects":[{"effect_type":"file_created","affected_data":{"data_id":"output.ts"}}],"status":"success"}}
{"event_type":"run_completed",...}
```

---

## 与 Artifact Indexer 的关系

Artifact Indexer 解析 trace.jsonl 建立文件-Run 关系索引：

```rust
// crates/indexer/src/trace_parser.rs
pub fn parse_trace_for_artifacts(trace_path: &PathBuf) -> Vec<RunFileRelation> {
    let mut relations = Vec::new();
    
    if let Ok(content) = std::fs::read_to_string(trace_path) {
        for line in content.lines() {
            if let Ok(json) = serde_json::from_str::<serde_json::Value>(line) {
                // 从 head.side_effects 提取文件引用
                if let Some(side_effects) = json.get("head").and_then(|h| h.get("side_effects")) {
                    for effect in side_effects.as_array().unwrap_or(&vec![]) {
                        let affected_data = effect.get("affected_data");
                        let relation_type = match effect.get("effect_type").and_then(|t| t.as_str()) {
                            "file_created" => "write",
                            "file_modified" => "modify",
                            "file_deleted" => "write",
                            _ => continue,
                        };
                        
                        relations.push(RunFileRelation {
                            run_id: json.get("run_id").and_then(|r| r.as_str()).unwrap_or("").to_string(),
                            data_id: affected_data.and_then(|d| d.get("data_id")).unwrap_or("").to_string(),
                            relation_type,
                        });
                    }
                }
                
                // 从 tail.inputs 提取读取引用
                if let Some(inputs) = json.get("tail").and_then(|t| t.get("inputs")) {
                    for input in inputs.as_array().unwrap_or(&vec![]) {
                        if input.get("ref_type").and_then(|r| r.as_str()) == Some("read") {
                            relations.push(RunFileRelation {
                                relation_type: "read",
                                // ...
                            });
                        }
                    }
                }
            }
        }
    }
    
    relations
}
```

---

## 前端历史加载

### runs.history 返回 events

```typescript
// 前端调用
const history = await runsHistory({ task_id: taskId });

// 返回结构
{
  runs: [{
    id: "run_20260417_xxx",
    status: "completed",
    events: [...]  // trace.jsonl 中所有持久化的事件
  }]
}

// 前端解析 events 为 messages
const messages = parseTraceEventsToMessages(run.events, run.id, agents);
```

---

## 注意事项

1. **顺序保证**：事件按时间顺序写入，不会乱序
2. **原子写入**：每行独立写入，避免部分写入问题
3. **流式事件缺失**：`model_call_chunk` 不持久化，历史加载时需从 `model_call_completed.content` 获取完整内容
4. **文件大小**：长时间 Run 会产生较大文件，可通过 Compact 清理