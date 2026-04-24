# TODO: runs.history 与 history 模块对比分析

## 1. 概念区分

| 术语 | 含义 | 数据来源 |
|------|------|----------|
| **runs** | 执行记录（Run 实例） | `.at/run/*/trace.jsonl` |
| **history** | 对话历史（用于 prompt） | `.at/history/hs_*.json` + `.at/run/*/trace.jsonl` |

**关键区别**：
- `runs` 是执行记录的集合
- `history` 是 prompt 构建的 Layer 2（Summary）和 Layer 3（Messages）

---

## 2. runs.history 执行过程分析

### 2.1 API 定义

```typescript
// 请求
{
  type: "runs.history",
  payload: {
    task_id?: string,    // 按 Task 过滤
    agent_id?: string,   // 按 Agent 过滤
    offset?: number,     // 分页偏移（默认 0）
    count?: number       // 每页数量（默认 20）
  }
}

// 响应
{
  runs: Array<{
    id: string,
    status: string,
    created_at?: string,
    completed_at?: string,
    events?: TraceEvent[]
  }>,
  total: number,
  offset: number,
  count: number
}
```

### 2.2 执行流程

```
runs.history
    ↓
handle_runs_history() [history.rs:11-40]
    ↓
    ├── 解析 task_id 或 agent_id
    ├── 确定 runs_dir 路径
    │     ├── task_id → get_task_at_run_dir()
    │     └── agent_id → get_agent_at_run_dir()
    │
    └── list_history_runs_detail() [history.rs:43-89]
          ↓
          ├── 读取 run 目录列表
          ├── 从 trace.jsonl 提取 created_at 和 agent_id
          │     └── get_run_created_at_and_agent() [history.rs:92-113]
          │           └── 读取第一个 run_started 事件
          │
          ├── 按 agent 过滤（如果指定）
          ├── 按创建时间排序（倒序）
          ├── 分页（offset/count）
          │
          └── parse_run_details() [history.rs:117-191]
                ↓
                ├── 读取 trace.jsonl
                ├── 读取 trace.background.jsonl（合并）
                ├── 提取 status、created_at、completed_at
                ├── 合并所有 events，按 timestamp 排序
                └── 返回 JSON 结果
```

### 2.3 核心源码位置

| 文件 | 行号 | 函数 |
|------|------|------|
| `ws/methods/run/handlers/history.rs` | 11-40 | `handle_runs_history()` |
| `ws/methods/run/handlers/history.rs` | 43-89 | `list_history_runs_detail()` |
| `ws/methods/run/handlers/history.rs` | 117-191 | `parse_run_details()` |

---

## 3. history 模块现有逻辑

### 3.1 Layer 2: History Summary

```
history.compact
    ↓
handle_history_compact() [history.rs]
    ↓
compact_history() [history/compact/mod.rs]
    ↓
    ├── load_latest_summary() → 加载上一个 summary
    ├── get_runs_to_compact() → 获取要 compact 的 run
    ├── generate_summary() → LLM 生成新 summary
    │     ├── load_messages_from_runs() [parse.rs]
    │     ├── format_messages_for_prompt() [llm.rs]
    │     ├── call_llm_for_summary() [llm.rs]
    │     └── 构建 HistorySummary 结构
    │
    └── save_summary() → 写入 hs_*.json
```

### 3.2 Layer 3: Recent History Messages

```
runs.start → run_worker()
    ↓
load_history() [scheduler/history.rs]
    ↓
    ├── history_manager.get_state() → 获取 last_compacted_run_id
    │
    └── load_history_messages() [loader.rs]
          ↓
          ├── 收集 run 目录
          ├── 按 agent 过滤（one_on_one/workgroup）
          ├── 过滤 after_run_id（只加载未 compact 的）
          ├── 按时间排序
          ├── 限制数量（max_runs）
          │
          └── parse_run_messages() [parser.rs]
                ↓
                解析 trace.jsonl → ChatMessage 数组
```

---

## 4. 功能对比矩阵

| 功能 | runs.history | history.loader | history.parser | history.compact |
|------|--------------|----------------|----------------|-----------------|
| **读取 trace.jsonl** | ✅ | ✅ | ✅ | ✅ |
| **读取 trace.background.jsonl** | ✅ | ❌ | ❌ | ❌ |
| **输出格式** | TraceEvent[] | ChatMessage[] | ChatMessage[] | HistorySummary |
| **按 agent 过滤** | ✅ | ✅ | ✅ | ❌ |
| **按时间排序** | ✅（倒序） | ✅（正序） | N/A | ✅ |
| **分页** | ✅ | ❌ | ❌ | ❌ |
| **合并 events** | ✅ | ❌ | ❌ | ❌ |
| **用于 prompt** | ❌ | ✅ | ✅ | ✅ |
| **用于前端展示** | ✅ | ❌ | ❌ | ❌ |

---

## 5. 代码重复分析

### 5.1 重复逻辑

| 逻辑 | runs.history | history 模块 |
|------|--------------|--------------|
| 读取 run 目录列表 | `list_history_runs_detail` | `load_history_messages`, `get_runs_to_compact` |
| 提取 created_at | `get_run_created_at_and_agent` | `loader.rs:259-281` |
| 提取 agent_id | `get_run_created_at_and_agent` | `loader.rs:226-250` |
| 解析 trace.jsonl | `parse_run_details` | `parser.rs` |

### 5.2 数据流向差异

```
runs.history（查询展示）:
  trace.jsonl → TraceEvent[] → 前端渲染

history.loader（prompt 构建）:
  trace.jsonl → ChatMessage[] → LLM 输入
```

---

## 6. 命名空间问题

### 6.1 当前命名

| API | 命名空间 | 功能 |
|-----|----------|------|
| `runs.history` | runs.* | 查询历史 runs 列表 |
| `runs.start` | runs.* | 启动新 run |
| `runs.stop` | runs.* | 停止 run |
| `runs.status` | runs.* | 查询 run 状态 |
| `history.compact` | history.* | 压缩历史生成 summary |
| `history.stats` | history.* | 获取 history token 统计 |

### 6.2 语义混淆

- `runs.history` 名字暗示 "runs 的历史"，实际是 "查询 runs 列表"
- `history.compact` 名字暗示 "history 的压缩"，实际是 "生成 Layer 2 summary"

**建议**：
1. `runs.history` → `runs.list` 或保持不变（语义上属于 runs 命名空间）
2. `history.compact` → 保持不变（语义上属于 history/Layer2）

---

## 7. TODO: 是否需要重构

### 7.1 问题

1. **代码重复**：`runs.history` 和 `history.loader` 都有读取 run 目录、解析 trace 的逻辑
2. **数据结构差异**：TraceEvent vs ChatMessage，导致无法直接复用
3. **功能定位不同**：
   - `runs.history` → 前端展示（需要 events、合并 background）
   - `history.loader` → prompt 构建（需要 ChatMessage）

### 7.2 重构方案

#### 方案 A：不复用，保持分离

理由：
- 功能定位完全不同（展示 vs prompt）
- 数据结构不同（TraceEvent vs ChatMessage）
- 合并 background trace 只有 runs.history 需要

#### 方案 B：提取公共模块

```
history/
├── loader.rs      # 加载 ChatMessage（prompt 用）
├── parser.rs      # 解析单个 run 的 ChatMessage
├── trace_reader.rs # 公共：读取 run 目录、提取元信息
└── runs_query.rs  # runs.history 的查询逻辑
```

公共函数：
- `list_run_dirs()` - 读取 run 目录列表
- `get_run_metadata()` - 提取 created_at、agent_id
- `read_trace_events()` - 读取 trace.jsonl 的原始事件

#### 方案 C：重命名 API

- `runs.history` → `runs.list`（更清晰，语义是 "列出 runs"）
- 保持 history 命名空间用于 Layer 2/3 相关操作

---

## 8. 结论

### 8.1 runs.history 与 history 模块的关系

```
┌─────────────────────────────────────────────────────────────┐
│                        runs.history                          │
│  ┌─────────────────────────────────────────────────────────┐│
│  │ 功能：查询 runs 列表，返回 TraceEvent[] 用于前端渲染    ││
│  │ 输入：task_id / agent_id + 分页参数                    ││
│  │ 输出：runs 列表 + events（合并 trace.jsonl + background）││
│  └─────────────────────────────────────────────────────────┘│
│                          ↑                                   │
│                    读取 trace.jsonl                          │
│                          ↓                                   │
└─────────────────────────────────────────────────────────────┘
                           ↓ 复用？↓
┌─────────────────────────────────────────────────────────────┐
│                        history 模块                          │
│  ┌───────────────────────┐  ┌───────────────────────────────┐│
│  │ Layer 2: Summary      │  │ Layer 3: Recent Messages      ││
│  │ .at/history/hs_*.json │  │ .at/run/*/trace.jsonl         ││
│  │ ┌───────────────────┐ │  │ ┌───────────────────────────┐ ││
│  │ │ compact/io.rs     │ │  │ │ loader.rs                 │ ││
│  │ │ compact/llm.rs    │ │  │ │ parser.rs                 │ ││
│  │ │ compact/mod.rs    │ │  │ │ → ChatMessage[]           │ ││
│  │ └───────────────────┘ │  │ └───────────────────────────┘ ││
│  └───────────────────────┘  └───────────────────────────────┘│
│                          ↑                                   │
│                    用于 prompt 构建                          │
│                          ↓                                   │
└─────────────────────────────────────────────────────────────┘
```

### 8.2 建议

1. **保持命名空间现状**：
   - `runs.history` 属于 runs 命名空间，语义合理
   - `history.compact` 属于 history/Layer2 命名空间，语义合理

2. **考虑提取公共模块**：
   - 创建 `history/trace_reader.rs` 提供公共读取逻辑
   - 但由于输出格式差异，复用程度有限

3. **文档化差异**：
   - 明确 runs.history 用于前端展示
   - 明确 history.loader 用于 prompt 构建