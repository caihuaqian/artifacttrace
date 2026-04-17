# TraceEvents.md - TraceEvent 事件类型详解

## 概述

TraceEvent 是 ArtifactTrace 的核心数据结构，用于记录 Agent 执行过程中的所有操作和状态变化。每个事件包含 `head`（输出侧）和 `tail`（输入侧）结构，遵循 DPML 数据模型。

---

## 事件类型总览

| 事件类型 | 描述 | 持久化 | 推送频率 |
|---------|------|--------|----------|
| `run_started` | Run 启动 | ✓ | 低 |
| `run_completed` | Run 完成 | ✓ | 低 |
| `run_failed` | Run 失败 | ✓ | 低 |
| `run_cancelled` | Run 取消 | ✓ | 低 |
| `run_queued` | Run 入队 | ✗ | 低 |
| `run_dequeued` | Run 出队 | ✗ | 低 |
| `model_call_started` | LLM 调用开始 | ✓ | 低 |
| `model_call_completed` | LLM 调用完成 | ✓ | 低 |
| `model_call_failed` | LLM 调用失败 | ✓ | 低 |
| `model_call_chunk` | LLM 流式内容 | ✗ | 高 |
| `tool_call_started` | 工具调用开始 | ✓ | 低 |
| `tool_call_completed` | 工具调用完成 | ✓ | 低 |
| `tool_call_failed` | 工具调用失败 | ✓ | 低 |
| `tool_call_chunk` | 工具参数流式 | ✗ | 高 |
| `file_changed` | 文件变更 | ✗ | 中 |

---

## TraceEvent 结构

```typescript
interface TraceEvent {
  event_id: string;       // 事件唯一 ID
  event_type: TraceEventType;  // 事件类型
  timestamp: number;      // 时间戳（毫秒）
  run_id: string;         // Run ID
  step_id?: string;       // Step ID（如 "step_1"）
  agent_id?: string;      // Agent ID
  task_id?: string;       // Task ID
  content?: string;       // 事件内容（文本/摘要）
  
  // Tool call 相关
  tool_calls?: ToolCallInfo[];
  tool_call_id?: string;
  model_call_id?: string;
  
  // DPML 结构
  tail?: DpmlTail;        // 输入侧（Tail）
  head?: DpmlHead;        // 输出侧（Head）
}
```

---

## DPML Tail（输入侧）

```typescript
interface DpmlTail {
  inputs?: DpmlDataRef[];     // 输入数据引用列表
  algorithm: AlgorithmRef;    // 执行的算法/操作
  configuration?: Record<string, unknown>;  // 配置参数
}
```

### DpmlDataRef（数据引用）

```typescript
interface DpmlDataRef {
  data_type: DataType;        // 数据类型
  data_id: string;            // 数据标识（路径、ID 等）
  ref_type: RefType;          // 引用方式
  content?: string;           // 内容（截断后）
  size?: number;              // 数据大小（字符数）
  snapshot?: string;          // 快照（内容哈希）
}
```

### DataType（数据类型）

| 类型 | 描述 |
|------|------|
| `file` | 文件 |
| `artifact` | Artifact 产物 |
| `text` | 文本内容 |
| `context` | 上下文/状态 |
| `environment` | 环境变量 |
| `tool_output` | 工具输出（直接注入 prompt） |
| `user_input` | 用户输入 |
| `tool_call_request` | 工具调用请求（LLM 返回的 function call） |
| `agent_request` | Agent 委托请求（来自其他 agent） |
| `agent_result` | Agent 执行结果（返回给父 agent） |

### RefType（引用方式）

| 类型 | 描述 |
|------|------|
| `read` | 直接读取（如 cat、read） |
| `write` | 直接写入（如 write、truncate） |
| `append` | 追加写入 |
| `reference` | 引用但不读取（如作为路径参数） |
| `prompt_injection` | 作为 prompt 注入 |
| `context_pass` | 作为上下文传递 |
| `modify` | 修改（先读后写） |

---

## DPML Head（输出侧）

```typescript
interface DpmlHead {
  outputs?: DpmlDataRef[];    // 输出数据引用列表
  side_effects?: SideEffect[];// 副作用记录
  status: ExecutionStatus;    // 执行状态
  error?: string;             // 错误信息（失败时）
  duration_ms?: number;       // 执行时长（毫秒）
  token_usage?: {             // Token 使用量（仅 ModelCall）
    input: number;            // 输入 tokens
    output: number;           // 输出 tokens
  };
}
```

### ExecutionStatus（执行状态）

| 状态 | 描述 |
|------|------|
| `success` | 成功 |
| `failed` | 失败 |
| `partial_success` | 部分成功 |
| `awaiting_confirmation` | 需要确认 |
| `cancelled` | 已取消 |

### SideEffect（副作用）

```typescript
interface SideEffect {
  effect_type: SideEffectType;  // 副作用类型
  affected_data: DpmlDataRef;   // 受影响的数据
  description?: string;         // 变更描述
}
```

### SideEffectType（副作用类型）

| 类型 | 描述 |
|------|------|
| `file_modified` | 文件修改 |
| `file_created` | 文件创建 |
| `file_deleted` | 文件删除 |
| `state_changed` | 状态变更 |
| `external_call` | 外部系统调用 |
| `agent_spawned` | 子 Agent 派生 |

---

## 事件详解

### run_started

Run 启动事件，标志着 Agent 执行开始。

```json
{
  "event_type": "run_started",
  "event_id": "evt_xxx",
  "timestamp": 1716200000000,
  "run_id": "run_20260417_xxx",
  "task_id": "04-17-mytask",
  "agent_id": "小蜗牛",
  "tail": {
    "inputs": [
      { "data_type": "user_input", "data_id": "xxx", "ref_type": "prompt_injection", "content": "帮我分析代码" }
    ],
    "algorithm": { "algo_type": "model_call", "algo_id": "openai" }
  }
}
```

**前端处理**：
- 创建新的 RunState，设置 status = "running"
- 从队列移除该 agent 的第一个队列项（FIFO）
- 初始化 placeholder message（"..." 或 "正在处理..."）

---

### run_completed

Run 完成事件，包含 token 使用统计。

```json
{
  "event_type": "run_completed",
  "timestamp": 1716200100000,
  "run_id": "run_20260417_xxx",
  "head": {
    "status": "success",
    "duration_ms": 10000,
    "token_usage": { "input": 500, "output": 200 }
  }
}
```

**前端处理**：
- 同步 StreamBuffer 中剩余的流式内容
- 更新 RunState.status = "completed"
- 记录 token_usage 到 RunState 和 Task 级别统计

---

### model_call_started

LLM 调用开始，包含用户输入信息。

```json
{
  "event_type": "model_call_started",
  "timestamp": 1716200005000,
  "run_id": "run_20260417_xxx",
  "step_id": "step_1",
  "model_call_id": "model_1",
  "tail": {
    "inputs": [
      { "data_type": "user_input", "content": "帮我分析代码", "ref_type": "prompt_injection" }
    ],
    "algorithm": { "algo_type": "model_call", "algo_id": "openai-gpt-4" }
  }
}
```

**前端处理**：
- 从 `tail.inputs` 提取 user_input，创建 user message
- 如果是 agent_request/agent_result，说明是子 agent 返回结果

---

### model_call_chunk（高频流式事件）

LLM 流式输出内容，高频推送（每 50-100ms）。

```json
{
  "event_type": "model_call_chunk",
  "timestamp": 1716200006000,
  "run_id": "run_20260417_xxx",
  "content": "这是一个简单的函数..."
}
```

**前端处理**：
- 使用 StreamBuffer 缓冲（500ms 同步间隔）
- 批量更新到 placeholder message
- 避免 React 更新深度限制

---

### tool_call_started

工具调用开始，包含工具名和参数。

```json
{
  "event_type": "tool_call_started",
  "timestamp": 1716200010000,
  "run_id": "run_20260417_xxx",
  "step_id": "step_1",
  "tool_call_id": "tc_xxx",
  "tail": {
    "inputs": [
      { "data_type": "file", "data_id": "src/main.ts", "ref_type": "read" }
    ],
    "algorithm": { "algo_type": "tool_call", "algo_id": "read_file" },
    "configuration": { "path": "src/main.ts" }
  }
}
```

**前端处理**：
- 创建 tool message（pending 状态）
- 显示工具名称和参数摘要

---

### tool_call_chunk（高频流式事件）

工具参数流式接收进度，高频推送。

```json
{
  "event_type": "tool_call_chunk",
  "timestamp": 1716200010100,
  "run_id": "run_20260417_xxx",
  "content": "{\"path\": \"src/",
  "tool_calls": [
    { "id": "tc_xxx", "name": "write_file", "arguments": { "path": "src/output.ts", "content": "..." } }
  ]
}
```

**前端处理**：
- 同样使用 StreamBuffer 缓冲
- 显示工具参数接收进度

---

### tool_call_completed

工具调用完成，包含输出和副作用。

```json
{
  "event_type": "tool_call_completed",
  "timestamp": 1716200015000,
  "run_id": "run_20260417_xxx",
  "tool_call_id": "tc_xxx",
  "head": {
    "outputs": [
      { "data_type": "file", "data_id": "src/output.ts", "ref_type": "write" }
    ],
    "side_effects": [
      { "effect_type": "file_created", "affected_data": { "data_id": "src/output.ts" } }
    ],
    "status": "success",
    "duration_ms": 500
  }
}
```

**前端处理**：
- 更新 tool message 为 completed 状态
- 如果有 `side_effects`，触发文件树刷新（通过 `file_changed` 事件）

---

### file_changed

文件变更事件，由 FileWatcher 推送，通知前端刷新文件树。

```json
{
  "event_type": "file_changed",
  "timestamp": 1716200016000,
  "run_id": "",
  "task_id": "04-17-mytask",
  "content": "{\"path\": \"src/output.ts\", \"change_type\": \"created\", \"task_id\": \"04-17-mytask\"}"
}
```

**前端处理**：
- 触发 TaskBrowseTree 刷新（通过 refreshKey 变化）
- 如果当前正在编辑该文件，显示外部修改提示

---

## 事件时序图

```text
用户发送消息
    │
    ▼
run_queued ─────────────────────────────► [队列等待]
    │
    ▼
run_started ───────────────────────────► 创建 RunState
    │
    ▼
model_call_started ────────────────────► 提取 user_input，创建 user message
    │
    ▼
model_call_chunk (高频) ───────────────► StreamBuffer 缓冲，定时同步
    │
    ▼
model_call_completed ──────────────────► 同步剩余 buffer
    │
    ├─► [LLM 返回纯文本] ────────────────► run_completed
    │
    ├─► [LLM 返回 tool_calls]
    │       │
    │       ▼
    │   tool_call_started ─────────────► 创建 pending tool message
    │       │
    │       ▼
    │   tool_call_chunk (可选) ────────► 显示参数接收进度
    │       │
    │       ▼
    │   tool_call_completed ───────────► 更新 tool message 状态
    │       │
    │       ▼
    │   [返回 Agentic Loop]
    │       │
    │       ▼
    │   model_call_started ───────────► 新一轮 LLM 调用
    │       │
    │       ▼
    │   ... 循环直到纯文本 ...
    │
    ▼
run_completed ─────────────────────────► 最终完成，记录 token_usage
```

---

## 前端处理策略

### 1. 流式事件缓冲

```typescript
// StreamBuffer: 高频事件缓冲，500ms 同步间隔
const STREAM_SYNC_INTERVAL = 500;

// model_call_chunk 和 tool_call_chunk 使用 buffer
streamBuffers.set(runId, {
  content: "",
  lastSyncTime: Date.now(),
  syncTimerId: setTimeout(() => syncStreamBufferToState(runId, store), STREAM_SYNC_INTERVAL)
});
```

### 2. 事件去重

通过 `event_id` 或组合键去重：
- run_started: `run_id`
- tool_call_started: `tool_call_id`
- model_call_started: `model_call_id`

### 3. 事件顺序保证

WebSocket 保证事件顺序，但前端需处理：
- `tool_call_chunk` 可能比 `run_started` 早到达（边缘情况）
- 需要提前创建 RunState

---

## 持久化规则

只有以下事件类型会持久化到 `trace.jsonl`：

```typescript
function should_persist(event_type: TraceEventType): boolean {
  return ![
    'model_call_chunk',
    'tool_call_chunk',
    'file_changed',
    'run_queued',
    'run_dequeued'
  ].includes(event_type);
}
```

流式事件不持久化，仅用于实时推送。