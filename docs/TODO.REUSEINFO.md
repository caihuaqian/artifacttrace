# 开发建议：REUSEINFO.json 生成逻辑

## 背景

当前 `scheduler.rs` 在每个 RUN 结束时会生成 `SUMMARY.txt`，这是一个人类可读的简单摘要，但缺乏结构化信息，不适合被其他 agent 复用。

**目标**：将 `SUMMARY.txt` 升级为 `REUSEINFO.json`，基于 trace 和工具事件（不调用大模型），自动产出一个适合进入 Layer 3 的可复用资产文件。

---

## 设计原则

1. **不调用大模型** - 仅基于 trace 和工具事件机械提取
2. **稳定、可复用、低幻觉** - 只输出有证据支撑的事实，不做语义解读
3. **只记录事实** - 记录"读取了文件 X"，不解读"读取了什么内容"
4. **可拼接** - 结构化格式，便于 Layer 3 组合使用

---

## 输出目标：REUSEINFO.json 结构

```json
{
  "run_header": {
    "run_id": "run_20260407_xxx",
    "agent_id": "小蜗牛",
    "task_id": "03-31-test2",
    "status": "completed",
    "started_at": "2026-04-07T04:04:29Z",
    "completed_at": "2026-04-07T04:05:00Z",
    "token_usage": { "input": 1234, "output": 567 }
  },

  "file_history": {
    "TODO.md": {
      "events": [
        { "action": "read", "timestamp": "2026-04-07T04:04:30Z" }
      ],
      "final_state": "unchanged",
      "read_classification": "stable_read"
    },
    "output.txt": {
      "events": [
        { "action": "write", "timestamp": "2026-04-07T04:04:35Z" }
      ],
      "final_state": "created"
    }
  },

  "sharable_toolcall": [
    {
      "kind": "file_read",
      "path": "TODO.md",
      "timestamp": "2026-04-07T04:04:30Z",
      "tool_call_id": "tc_001",
      "read_classification": "stable_read",
      "evidence_level": "directly_observed",
      "reusable_by_other_agents": true,
      "needs_revalidation": false,
      "agent_response": {
        "model_call_id": "mc_001",
        "timestamp": "2026-04-07T04:04:32Z",
        "response_preview": "看起来 TODO.md 里的任务都已经勾选完成了，包括..."
      }
    },
    {
      "artifact_id": "artifact_002",
      "kind": "file_write",
      "path": "output.txt",
      "timestamp": "2026-04-07T04:04:35Z",
      "tool_call_id": "tc_002",
      "evidence_level": "directly_observed",
      "reusable_by_other_agents": false,
      "needs_revalidation": false,
      "agent_response": null
    }
  ],

  "side_effects": {
    "created_files": ["output.txt"],
    "modified_files": [],
    "deleted_files": []
  },

  "reuse_guidance": {
    "can_reuse_without_reread": [
      "TODO.md (stable_read)"
    ],
    "should_revalidate": []
  }
}
```

---

## 生成算法（4 阶段）

### 阶段 1：抽取 RUN 骨架

从 trace 中提取基础信息：

```rust
struct RunHeader {
    run_id: String,
    agent_id: String,
    task_id: String,
    status: RunStatus,
    started_at: DateTime<Utc>,
    completed_at: DateTime<Utc>,
    token_usage: Option<TokenUsage>,
}
```

**数据来源**：
- `run_started` 事件 → `started_at`
- `run_completed` / `run_failed` 事件 → `completed_at`, `status`, `token_usage`
- trace 文件头部 → `run_id`, `agent_id`, `task_id`

---

### 阶段 2：按文件对象重建读写历史

#### 2.1 收集文件事件

遍历所有 `tool_call_completed` 事件，记录工具调用 ID：

```rust
struct FileEvent {
    action: String,           // "read", "write", "modify"
    timestamp: DateTime<Utc>,
    tool_call_id: String,     // 用于关联后续的 model_call
}

let mut file_events: HashMap<String, Vec<FileEvent>> = HashMap::new();

for event in &trace_events {
    match event.event_type.as_str() {
        "tool_call_completed" if event.tool_name == "read_file" => {
            let path = event.arguments["path"].as_str().unwrap();
            let tool_call_id = event.tool_call_id.clone();
            file_events.entry(path.to_string())
                .or_default()
                .push(FileEvent {
                    action: "read",
                    timestamp: event.timestamp,
                    tool_call_id,
                });
        }
        "tool_call_completed" if event.tool_name == "write_file" => {
            let path = event.arguments["path"].as_str().unwrap();
            let tool_call_id = event.tool_call_id.clone();
            file_events.entry(path.to_string())
                .or_default()
                .push(FileEvent {
                    action: "write",
                    timestamp: event.timestamp,
                    tool_call_id,
                });
        }
        "tool_call_completed" if event.tool_name == "apply_patch" => {
            let path = event.arguments["path"].as_str().unwrap();
            let tool_call_id = event.tool_call_id.clone();
            file_events.entry(path.to_string())
                .or_default()
                .push(FileEvent {
                    action: "modify",
                    timestamp: event.timestamp,
                    tool_call_id,
                });
        }
        // delete_file 等
    }
}
```

#### 2.2 分类读取类型

```rust
enum ReadClassification {
    PreWriteRead,   // read → 后续有 write（不共享）
    StableRead,     // read → 无后续 write（可共享）
    PostWriteRead,  // write → read（强可共享，读的是自己写的）
}

fn classify_file(path: &str, events: &[FileEvent]) -> FileClassification {
    let has_write = events.iter().any(|e| e.action == "write" || e.action == "modify");

    for event in events.iter().filter(|e| e.action == "read") {
        // 检查这次 read 之后是否有 write
        let has_write_after = events.iter().any(|e|
            (e.action == "write" || e.action == "modify") && e.timestamp > event.timestamp
        );

        if has_write_after {
            return FileClassification::PreWriteRead;
        } else if has_write {
            // 有 write 但在 read 之前
            return FileClassification::PostWriteRead;
        } else {
            return FileClassification::StableRead;
        }
    }

    // 没有 read 事件
    if has_write {
        FileClassification::WriteOnly
    } else {
        FileClassification::None
    }
}
```

---

### 阶段 3：生成共享工件 + 关联智能体回应

关键洞察：`tool_call_completed` 后紧接着的 `model_call_started/completed` 包含智能体对工具结果的回应。

**关联逻辑**：
```
tool_call_completed (timestamp T1)
    ↓ 时间上最近的
model_call_started (timestamp T2, T2 > T1)
    ↓
model_call_completed (text output)
```

#### 3.1 工件类型定义

```rust
enum ArtifactKind {
    FileRead,
    FileWrite,
    FileModify,
}

struct SharedArtifact {
    artifact_id: String,
    kind: ArtifactKind,
    path: String,
    timestamp: DateTime<Utc>,
    tool_call_id: String,                    // 关联的工具调用
    read_classification: Option<ReadClassification>,
    evidence_level: EvidenceLevel,
    reusable_by_other_agents: bool,
    needs_revalidation: bool,
    agent_response: Option<AgentResponse>,   // 智能体对工具结果的回应
}

struct AgentResponse {
    model_call_id: String,
    timestamp: DateTime<Utc>,
    response_preview: String,  // 截断到 500 字符
}
```

#### 3.2 关联智能体回应

```rust
fn find_agent_response(
    tool_call_completed_time: DateTime<Utc>,
    trace_events: &[serde_json::Value],
) -> Option<AgentResponse> {
    // 找时间上最近的 model_call_completed（且有 text 输出）
    for event in trace_events.iter() {
        if event.get("event_type").and_then(|v| v.as_str()) != Some("model_call_completed") {
            continue;
        }

        let event_time = parse_timestamp(event);
        if event_time <= tool_call_completed_time {
            continue;  // 必须在工具调用之后
        }

        // 检查是否有 text 输出
        let outputs = event.get("head")
            .and_then(|h| h.get("outputs"))
            .and_then(|o| o.as_array());

        if let Some(outputs) = outputs {
            for output in outputs {
                if output.get("data_type").and_then(|v| v.as_str()) == Some("text") {
                    let content = output.get("content")
                        .and_then(|c| c.as_str())
                        .unwrap_or("");

                    // 截断到 500 字符
                    let preview = truncate_text(content, 500);

                    return Some(AgentResponse {
                        model_call_id: event.get("model_call_id")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string(),
                        timestamp: event_time,
                        response_preview: preview,
                    });
                }
            }
        }

        // 找到第一个有 text 输出的 model_call_completed 就停止
        break;
    }

    None
}
```

#### 3.3 生成工件列表

```rust
fn generate_artifacts(
    file_history: &HashMap<String, FileHistory>,
    trace_events: &[serde_json::Value],
) -> Vec<SharedArtifact> {
    let mut artifacts = Vec::new();

    for (path, history) in file_history {
        for event in &history.events {
            let agent_response = find_agent_response(event.timestamp, trace_events);

            let artifact = match event.action {
                "read" => SharedArtifact {
                    artifact_id: format!("artifact_{}", uuid::Uuid::new_v4()),
                    kind: ArtifactKind::FileRead,
                    path: path.clone(),
                    timestamp: event.timestamp,
                    tool_call_id: event.tool_call_id.clone(),
                    read_classification: Some(history.read_classification.clone()),
                    evidence_level: EvidenceLevel::DirectlyObserved,
                    reusable_by_other_agents: matches!(history.read_classification, StableRead | PostWriteRead),
                    needs_revalidation: matches!(history.read_classification, PreWriteRead),
                    agent_response,
                },
                "write" => SharedArtifact {
                    artifact_id: format!("artifact_{}", uuid::Uuid::new_v4()),
                    kind: ArtifactKind::FileWrite,
                    path: path.clone(),
                    timestamp: event.timestamp,
                    tool_call_id: event.tool_call_id.clone(),
                    read_classification: None,
                    evidence_level: EvidenceLevel::DirectlyObserved,
                    reusable_by_other_agents: false,
                    needs_revalidation: false,
                    agent_response,
                },
                _ => continue,
            };
            artifacts.push(artifact);
        }
    }

    artifacts
}
```

---

### 阶段 4：生成复用指导

基于分类结果机械生成：

```rust
struct ReuseGuidance {
    can_reuse_without_reread: Vec<String>,  // stable_read 的文件
    should_revalidate: Vec<String>,         // pre_write_read 的文件
}

fn generate_reuse_guidance(file_history: &HashMap<String, FileHistory>) -> ReuseGuidance {
    let can_reuse: Vec<_> = file_history.iter()
        .filter(|(_, h)| matches!(h.read_classification, StableRead | PostWriteRead))
        .map(|(path, h)| format!("{} ({})", path, h.read_classification))
        .collect();

    let should_revalidate: Vec<_> = file_history.iter()
        .filter(|(_, h)| matches!(h.read_classification, PreWriteRead))
        .map(|(path, _)| path.clone())
        .collect();

    ReuseGuidance {
        can_reuse_without_reread: can_reuse,
        should_revalidate,
    }
}
```

---

## 实现步骤

### Step 1: 创建新模块

**文件**: `crates/api/src/ws/methods/run/reuse_info.rs`

```rust
//! REUSEINFO.json 生成模块
//!
//! 在每个 RUN 结束时，基于 trace 和工具事件自动生成可复用资产信息。
//! 只记录事实，不做语义解读。

use artifacttrace_core::{RunStatus, TraceEventType};
use artifacttrace_executor::runner::ToolStep;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub struct ReuseInfo {
    pub run_header: RunHeader,
    pub file_history: HashMap<String, FileHistory>,
    pub shared_artifacts: Vec<SharedArtifact>,
    pub side_effects: SideEffects,
    pub reuse_guidance: ReuseGuidance,
}

pub fn generate_reuse_info(
    run_id: &str,
    agent_id: &str,
    task_id: &str,
    trace_events: &[serde_json::Value],
    tool_steps: &[ToolStep],
    status: RunStatus,
    input_tokens: u64,
    output_tokens: u64,
) -> ReuseInfo { ... }
```

### Step 2: 在 scheduler.rs 中调用

```rust
// 在 run 结束时，从 trace.jsonl 读取事件
let trace_path = run_dir.join("trace.jsonl");
let trace_events = utils::read_trace_events(&trace_path);

// 生成 REUSEINFO.json
let reuse_info = utils::generate_reuse_info(
    &run_id,
    &agent_id,
    &task_id,
    &trace_events,
    &tool_steps,
    status,
    input_tokens,
    output_tokens,
);

let reuse_info_path = run_dir.join("REUSEINFO.json");
let _ = std::fs::write(&reuse_info_path, serde_json::to_string_pretty(&reuse_info).unwrap());

// 保留 SUMMARY.txt 作为人类可读摘要
let summary = utils::generate_summary(...);
let _ = std::fs::write(run_dir.join("SUMMARY.txt"), &summary);
```

### Step 3: 添加单元测试

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_file_classification() {
        // stable_read: read 后无 write
        // pre_write_read: read 后有 write
        // post_write_read: write 后有 read
    }

    #[test]
    fn test_agent_response_association() {
        // tool_call_completed 后有 model_call_completed → agent_response 有值
        // tool_call_completed 后无 model_call → agent_response 为 None
        // 截断测试：超过 500 字符的回应被截断
    }

    #[test]
    fn test_reuse_guidance() {
        // stable_read 文件出现在 can_reuse_without_reread
        // pre_write_read 文件出现在 should_revalidate
    }
}
```

---

## 文件变更清单

| 文件 | 变更 |
|------|------|
| `crates/api/src/ws/methods/run/reuse_info.rs` | **新建** - REUSEINFO.json 生成模块 |
| `crates/api/src/ws/methods/run/mod.rs` | 导出新模块 |
| `crates/api/src/ws/methods/run/utils.rs` | 添加 `read_trace_events` 和 `generate_reuse_info` |
| `crates/api/src/ws/methods/run/scheduler.rs` | 调用 `generate_reuse_info()` |

---

## 与现有功能的关系

| 功能 | 关系 |
|------|------|
| `SUMMARY.txt` | 保留作为人类可读摘要，REUSEINFO.json 作为结构化资产 |
| `trace.jsonl` | 作为数据源 |
| `history_manager` | 可基于 REUSEINFO.json 构建 Layer 3 共享历史 |

---

## 验收标准

1. 每个 RUN 结束后生成 `REUSEINFO.json`
2. 文件读取分类正确（stable / pre-write / post-write）
3. 只记录事实，无语义解读内容
4. `agent_response` 正确关联工具调用后的模型回应
5. 回应文本截断到 500 字符
6. 无需调用大模型