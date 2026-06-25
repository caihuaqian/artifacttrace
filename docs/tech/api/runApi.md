# runApi.md - Run API 接口文档

## 概述

Run API 是 ArtifactTrace 的核心接口，用于管理 Agent 执行流程。通过 WebSocket 协议通信，支持实时事件推送、队列管理、历史查询等。

> 事件订阅统一走 `tasks.subscribe`（见 taskApi.md），**没有** `runs.subscribe` 方法。

---

## runs.start - 启动 Run（最重要）

### 描述

启动一个新 Run（入队），或重新执行已有 Run。这是系统最核心的接口：
- 验证 task_id / agent_id，生成 queue_id，发送 `run_queued` 事件并入队
- Scheduler 后台 worker 在 agent 空闲时取出执行，推送 `run_started` → 执行循环 → `run_completed`/`run_failed`
- 构建 7 层 Prompt、注入上下文、流式推送事件

> runs.start **只负责入队**，立即返回 `status: "queued"` 与 `queue_id`；真正的执行由 scheduler 异步进行，前端靠事件流感知。

### 请求参数

```typescript
{
  // ===== 启动方式 =====
  task_id?: string;        // Task ID（如 "04-17-mytask"）；agent 模式可省略
  agent_id?: string;       // Agent ID（如 "小蜗牛"）
  run_id?: string;         // 重跑已有 Run（与 task_id/agent_id 二选一）
  mode?: string;           // "task"（默认，需 task_id+agent_id）| "agent"（仅 agent_id，工作目录 agents/{agent_id}）

  // ===== 执行参数 =====
  inputs?: any;            // 自由 JSON，至少可含 { prompt: string }（用户输入）
  context?: RunStartContext;     // UI 上下文（Layer 5/6）
  history_mode?: string;        // "one_on_one"（默认，仅当前 agent 历史）| "workgroup"（任务下所有 agent 历史）

  // ===== 多智能体调度（委派链 / return run）=====
  call_from?: string;        // 调用来源："user" 或某 agent_id
  parent_run_id?: string;    // 父 Run ID（委派链）
  root_run_id?: string;      // 根 Run ID（整条任务链的根）
  depth?: number;            // 委派深度：0=用户发起，1=协调 agent 委派，2+=更深（默认 0）
  run_mode?: string;         // "user_reply" | "delegate" | "return"
  parent_agent_id?: string;  // 父 Agent ID（return run 创建用）

  // ===== 上下文注入 =====
  injection_plan?: InjectionPlan;  // 前端经 runs.estimate 拿默认 plan → 用户改 → 回传
  injected_files?: string[];       // 注入文件（相对 task 目录，进子 agent 的 Layer 7）
}
```

> 请求结构对应 `RunsStartParams`（`crates/api/src/ws/message/params.rs`）。`inputs` 是自由 JSON，框架只读 `inputs.prompt`。

### RunStartContext 结构（`crates/core/src/context.rs`）

```typescript
interface RunStartContext {
  selection?: TextSelection;   // 选中文本（Layer 6）
  expanded_dirs?: string[];    // 展开的目录（Layer 4 查找 subdir TASK.md），默认空数组
  tab_attention?: {             // 标签页注意力（Layer 6 Working Set）
    tabs: TabInfo[];            // 注意：没有 recent_closed 字段
  };
}

interface TextSelection {
  text: string;
  start_line: number;   // 1-based
  end_line: number;     // 1-based
  byte_offset?: number; // UTF-8 字节偏移（可省略）
  byte_count?: number;  // UTF-8 字节长度（可省略）
}

interface TabInfo {
  path: string;            // 相对 task 目录
  focus_time_ms: number;   // 累计聚焦毫秒
  last_activated_at: number; // 距当前的秒数；当前 active tab = 0
  was_edited?: boolean;
}
```

### 响应

```typescript
// 内置 agent
{
  queue_id: string;     // 入队 ID（不是 run_id；run_id 要等 run_started 事件）
  status: "queued";     // 恒为 "queued"
  message: string;
}

// 外部 agent（额外带 session_id，作为排队 key）
{
  queue_id: string;
  status: "queued";
  session_id: string;
  message: string;
}
```

> 失败时返回 `ServerMessage::error`（如 `InvalidParams` / `TaskNotFound`），结构与成功响应不同。
> 前端 `RunsStartResult`（`frontend/src/services/runApi.ts`）把 `run_id`/`queue_id` 都列为可选、status 含 `'started'`，比后端宽松——以后端实际返回为准。

### 执行流程与事件

1. **入队**：验证 → 生成 queue_id → 发 `run_queued` → `enqueue_only()`。
2. **调度**：scheduler worker 在 agent 空闲时取出，发 `run_started`。
3. **执行循环**（Agentic Loop）：
   - `model_call_started` → `model_call_chunk`（流式）→ `model_call_completed` / `model_call_failed`
   - 若有 tool_calls：`tool_call_started` → `tool_call_chunk`（参数流）→ `tool_call_completed` / `tool_call_failed`
   - 长时工具输出：`tool_output_chunk`（shell/http/mcp）
   - 外部 agent 输出：`external_call_output_chunk`
   - 循环直到 LLM 返回纯文本。
4. **结束**：`run_completed`（含 token 统计）或 `run_failed`。

### 使用示例

```typescript
const result = await runsStart({
  task_id: "04-17-mytask",
  agent_id: "小蜗牛",
  inputs: { prompt: "请帮我分析这个代码文件" },
  context: {
    tab_attention: {
      tabs: [{ path: "src/main.ts", focus_time_ms: 5000, last_activated_at: 0, was_edited: true }]
    }
  }
});
// result.queue_id, result.status === "queued"
```

---

## runs.history - 获取历史 Runs

```typescript
// 请求（RunsListParams）
{ task_id?: string; agent_id?: string; offset?: number; count?: number; }  // offset 默认 0，count 默认 20

// 响应
{
  runs: Array<{
    id: string; status: string; created_at?: string; completed_at?: string;
    events?: TraceEvent[];   // 可选，附带事件
  }>;
  total: number; offset: number; count: number;
}
```

---

## runs.stop - 停止 Run

```typescript
// 请求（RunsStopParams）
{ run_id: string; }

// 响应
{ stopped: boolean; run_id: string; }
```

停止正在执行的 Run，中断 Agentic Loop，发 `run_cancelled` 事件。

---

## runs.delete - 删除 Run

```typescript
// 请求（RunsDeleteParams）
{ run_id: string; }

// 响应
{ deleted: boolean; run_id: string; task_id: string; }
```

删除 Run 目录及 trace.jsonl 等数据；删除后会推送 `task.history_stats_updated`。

---

## runs.token_stats - Token 统计

```typescript
// 请求
{ task_id: string; agent_id?: string; }

// 响应
{
  task_id: string; agent_id?: string;
  input_tokens: number;   // 累计输入
  output_tokens: number;  // 累计输出
}
```

---

## runs.estimate - Token 估算 + 注入计划

```typescript
// 请求
{
  task_id: string;
  agent_id: string;
  user_input?: string;
  context?: RunStartContext;
  history_mode?: string;
}

// 响应（含默认 injection_plan + 分层 token 统计）
{
  injection_plan: InjectionPlan,        // 默认注入计划，前端可改后随 runs.start 回传
  token_stats: {
    identity_tokens: number;            // Layer 1
    history_summary_tokens: number;     // Layer 2
    recent_history_tokens: number;      // Layer 3
    task_context_tokens: number;        // Layer 4
    environment_tokens: number;         // Layer 5
    working_set_tokens: number;         // Layer 6
    user_question_tokens: number;       // Layer 7
    total_tokens: number;
    layer_breakdown: {
      layer1_identity, layer2_history_summary, layer3_recent_history,
      layer4_task_context, layer5_environment, layer6_working_set, layer7_user_question: number
    };
    has_history_summary: boolean;
    recent_messages_count: number;
  };
  warnings: string[];                   // 如"大文件 path 将取片段"
  estimated_duration_ms: number;        // 预估耗时
}
```

---

## 队列管理接口

### runs.get_queue

```typescript
// 请求（RunsGetQueueParams）
{ task_id: string; agent_id?: string; }

// 响应
{
  task_id: string; agent_id?: string; count: number;
  items: Array<{ queue_id: string; enqueued_at: number; prompt_summary: string; }>;
}
```

### runs.cancel_queued

```typescript
// 请求（RunsCancelQueuedParams）
{ queue_id: string; }

// 响应
{ cancelled: boolean; queue_id: string; queue_type: "internal" | "external"; }
```

### runs.clear_queue

```typescript
// 请求（RunsClearQueueParams）
{ task_id: string; agent_id?: string; }

// 响应
{ cleared: number; }   // 清除数量
```

---

## 事件流（TraceEvent）

订阅 `tasks.subscribe` 后，所有 TraceEvent 以 WS 消息类型 `run.event` 推送（payload 是单个 TraceEvent）。事件由 `TraceEventType`（`crates/core/src/trace_event/types.rs`）经 `serde rename_all = "snake_case"` 序列化。

> **持久化 vs 仅推送**：部分事件写入 `trace.jsonl`（历史可回放），部分**不入库、只实时推送**（前端断连即丢）。下表用 ✅/⚡ 标注。

### Run 生命周期

| event_type | 持久化 | 说明 |
|---|---|---|
| `run_queued` | ⚡ | 入队 |
| `run_dequeued` | ⚡ | 出队 |
| `run_started` | ✅ | 开始执行（携带 run_id）|
| `run_completed` | ✅ | 完成（`head.token_usage` 含准确统计）|
| `run_failed` | ✅ | 失败 |
| `run_cancelled` | ✅ | 被 runs.stop 取消 |

### 核心执行

| event_type | 持久化 | 说明 |
|---|---|---|
| `model_call_started` | ✅ | LLM 调用开始 |
| `model_call_chunk` | ⚡ | 流式内容片段（高频）|
| `model_call_completed` | ✅ | 调用完成 |
| `model_call_failed` | ✅ | 调用失败 |
| `tool_call_started` | ✅ | 工具开始 |
| `tool_call_chunk` | ⚡ | 工具参数流式接收 |
| `tool_call_completed` | ✅ | 工具完成 |
| `tool_call_failed` | ✅ | 工具失败 |
| `tool_output_chunk` | ⚡ | 工具输出片段（shell/http/mcp 长时工具）|
| `external_call_output_chunk` | ⚡ | 外部 agent 输出片段 |

### 文件 / 后台工具 / Compact

| event_type | 持久化 | 说明 |
|---|---|---|
| `file_changed` | ⚡ | 文件变化，前端刷新文件树 |
| `tool_context_started` | ⚡¹ | 后台/常驻工具启动 |
| `tool_context_progress` | ⚡ | 后台工具进度 |
| `tool_context_completed` | ⚡¹ | 后台工具完成 |
| `tool_context_failed` | ⚡¹ | 后台工具失败 |
| `tool_context_cancelled` | ⚡¹ | 后台工具取消 |
| `compact_started` | ✅ | History Compact 开始 |
| `compact_progress` | ⚡ | Compact 进度 |
| `compact_completed` | ✅ | Compact 完成 |
| `compact_failed` | ✅ | Compact 失败 |

> ¹ 后台工具事件不入主 trace.jsonl，但会写入 `trace.background.jsonl`。

### 非 TraceEvent 的任务级事件

这些以独立的 WS 消息类型推送（非 `run.event`）：

- `task.history_stats_updated` —— payload `{ task_id, history_summary_tokens, history_messages_tokens, has_summary, recent_messages_count }`（run 完成、run 删除、compact 后推送）。

---

## 前端调用方式

```typescript
import { runsStart } from '../services/runApi';
import { tasksSubscribe } from '../services/taskApi';

const result = await runsStart({
  task_id: taskId, agent_id: agentId,
  inputs: { prompt: userInput },
  context: { tab_attention: { tabs: openTabs } },
});

// 事件订阅走 tasks.subscribe（见 taskApi.md）
await tasksSubscribe(taskId);
```

## 注意事项

1. **入队语义**：runs.start 只入队，返回 `queue_id`；前端监听 `run_queued` → `run_started` → … → `run_completed`。
2. **Tab Attention**：Layer 6 需要 `tab_attention.tabs`，否则 Working Set 不显示。`last_activated_at = 0` 的 tab 被推断为 focused file。
3. **流式事件**：`model_call_chunk` / `tool_call_chunk` / `*_output_chunk` 高频且**不持久化**，前端用 StreamBuffer 缓冲，断连不回放。
4. **Token 统计**：`run_completed.head.token_usage` 含准确统计；任务级累计用 `runs.token_stats`。
