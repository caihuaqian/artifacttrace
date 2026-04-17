# runApi.md - Run API 接口文档

## 概述

Run API 是 ArtifactTrace 的核心接口，用于管理 Agent 执行流程。通过 WebSocket 协议进行通信，支持实时事件推送、队列管理、历史查询等功能。

---

## runs.start - 启动 Run（最重要）

### 掏述

启动一个新的 Run，或重新执行已有的 Run。这是系统中最核心的接口，负责：
- 初始化执行上下文
- 构建 7 层 Prompt 架构
- 调度 Agent 执行队列
- 推送实时事件流

### 请求参数

```typescript
{
  // 启动方式一：创建新 Run
  task_id?: string;      // Task ID（如 "04-17-mytask"）
  agent_id?: string;     // Agent ID（如 "小蜗牛"）
  mode?: 'task' | 'agent';  // 执行模式
  
  // 启动方式二：重新执行已有 Run
  run_id?: string;       // 已有 Run ID
  
  // 执行参数
  inputs?: {
    prompt?: string;     // 用户输入
    // 其他自定义参数...
  };
  
  // UI 上下文（7层 Prompt 的 Layer 5/6）
  context?: RunStartContext;
  
  // 历史模式
  history_mode?: 'one_on_one' | 'workgroup';
}
```

### RunStartContext 结构

```typescript
interface RunStartContext {
  // 文本选择（Layer 6: Current Working Set）
  selection?: {
    text: string;           // 选中的文本内容
    start_line: number;     // 起始行号
    end_line: number;       // 结束行号
    byte_offset: number;    // 字节偏移
    byte_count: number;     // 字节长度
  };
  
  // 已展开的目录（前端展开状态）
  expanded_dirs?: string[];
  
  // Tab 注意力追踪（Layer 6 核心）
  tab_attention?: {
    tabs: Array<{
      path: string;           // 文件路径
      focus_time_ms: number;  // 累计焦点时间（毫秒）
      last_activated_at: number;  // 最后激活时间戳（Active tab = 0）
      was_edited: boolean;    // 是否被编辑过
    }>;
    recent_closed?: Array<{
      path: string;           // 最近关闭的文件路径
      closed_at: number;      // 关闭时间戳
      was_edited: boolean;    // 关闭前是否编辑过
    }>;
  };
}
```

### 响应

```typescript
{
  run_id: string;      // Run ID（如 "run_20260417_xxxx"）
  status: string;      // 状态："queued" | "running"
  message?: string;    // 提示信息
  error?: string;      // 错误信息（如果失败）
}
```

### 执行流程

1. **入队阶段**
   - 请求进入 `runs.start` 处理器
   - 验证 task_id 和 agent_id 存在性
   - 生成 queue_id，发送 `run_queued` 事件
   - 调用 `registry.enqueue()` 加入调度队列

2. **调度阶段**
   - Scheduler 检查 agent 是否空闲
   - 如果空闲，立即启动执行
   - 如果忙碌，等待队列轮转

3. **执行阶段**
   - 发送 `run_started` 事件
   - 构建 7 层 Prompt（详见 promptBuild 文档）
   - 进入 Agentic Loop：
     - `model_call_started` → LLM 调用
     - 流式 `model_call_chunk` → 内容推送
     - `model_call_completed` → 调用完成
     - 如果有 tool_calls：
       - `tool_call_started` → 工具开始
       - `tool_call_chunk` → 参数流式接收
       - `tool_call_completed` → 工具完成
     - 循环直到 LLM 返回纯文本
   - 发送 `run_completed` 事件（含 token_usage）

### 使用示例

```typescript
// 发送消息启动 Run
const result = await runsStart({
  task_id: "04-17-mytask",
  agent_id: "小蜗牛",
  inputs: { prompt: "请帮我分析这个代码文件" },
  context: {
    tab_attention: {
      tabs: [
        { path: "src/main.ts", focus_time_ms: 5000, last_activated_at: 0, was_edited: true }
      ]
    }
  }
});
```

---

## runs.subscribe - 订阅 Run 事件

### 描述

订阅特定 Task+Agent 的 Run 事件流。订阅后，客户端会收到所有 TraceEvent 的实时推送。

### 请求参数

```typescript
{
  task_id: string;
  agent_id: string;
}
```

### 响应

```typescript
{
  subscribed: boolean;
  message?: string;    // "Already subscribed at task level"
}
```

### 事件流

订阅后，客户端通过 WebSocket 接收以下事件类型：

- `run.event` - TraceEvent 事件
- `task.history_stats_updated` - History 统计更新
- `history.compacted` - History Compact 完成

---

## runs.history - 获取历史 Runs

### 描述

查询历史 Run 列表，可按 Task 或 Agent 过滤。

### 请求参数

```typescript
{
  task_id?: string;    // 按 Task 过滤
  agent_id?: string;   // 按 Agent 过滤
  offset?: number;     // 分页偏移（默认 0）
  count?: number;      // 每页数量（默认 20）
}
```

### 响应

```typescript
{
  runs: Array<{
    id: string;           // Run ID
    status: string;       // "running" | "completed" | "failed"
    created_at?: string;  // 创建时间（ISO 8601）
    completed_at?: string;// 完成时间
    events?: TraceEvent[];// TraceEvent 数组（可选）
  }>;
  total: number;      // 总数量
  offset: number;     // 当前偏移
  count: number;      // 当前数量
}
```

---

## runs.stop - 停止 Run

### 描述

停止正在执行的 Run。会立即中断 Agentic Loop，发送 `run_cancelled` 事件。

### 请求参数

```typescript
{
  run_id: string;
}
```

### 响应

```typescript
{
  stopped: boolean;
  run_id: string;
}
```

---

## runs.delete - 删除 Run

### 描述

删除 Run 目录及其所有数据（包括 trace.jsonl）。

### 请求参数

```typescript
{
  run_id: string;
}
```

### 响应

```typescript
{
  deleted: boolean;
  run_id: string;
  task_id: string;    // 所属 Task ID
}
```

---

## runs.token_stats - Token 统计

### 描述

获取 Task 或 Agent 的累计 token 使用量。

### 请求参数

```typescript
{
  task_id: string;
  agent_id?: string;  // 可选，按 Agent 过滤
}
```

### 响应

```typescript
{
  task_id: string;
  agent_id?: string;
  input_tokens: number;   // 累计输入 tokens
  output_tokens: number;  // 累计输出 tokens
}
```

---

## runs.estimate - Token 估算

### 描述

估算即将发送的请求会消耗多少 tokens。用于前端显示 token 预估。

### 请求参数

```typescript
{
  task_id: string;
  agent_id: string;
  user_input?: string;    // 用户输入内容
  context?: RunStartContext;  // UI 上下文
  history_mode?: string;
}
```

### 响应

```typescript
{
  system_prompt_tokens: number;      // Layer 1 tokens
  history_summary_tokens: number;    // Layer 2 tokens
  history_messages_tokens: number;   // Layer 3 tokens
  user_input_tokens: number;         // Layer 7 tokens
  context_tokens: number;            // Layer 5/6 tokens
  total_tokens: number;              // 总计
  has_summary: boolean;              // 是否有 History Summary
  recent_messages_count: number;     // 最近消息数量
}
```

---

## 队列管理接口

### runs.get_queue

获取 Agent 的调度队列状态。

```typescript
// 请求
{ task_id: string; agent_id?: string; }

// 响应
{
  task_id: string;
  agent_id?: string;
  items: Array<{
    queue_id: string;
    enqueued_at: number;
    prompt_summary: string;
  }>;
  count: number;
}
```

### runs.cancel_queued

取消队列中的待执行请求。

```typescript
// 请求
{ queue_id: string; }

// 响应
{ cancelled: boolean; queue_id: string; }
```

### runs.clear_queue

清空 Agent 的调度队列。

```typescript
// 请求
{ task_id: string; agent_id?: string; }

// 响应
{ cleared: number; }  // 清除的数量
```

---

## 前端调用方式

```typescript
import { runsStart, runsSubscribe, subscribeRunEvents } from '../services/runApi';

// 启动 Run
const result = await runsStart({
  task_id: taskId,
  agent_id: agentId,
  inputs: { prompt: userInput },
  context: { tab_attention: { tabs: openTabs } }
});

// 订阅事件
const unsub = subscribeRunEvents((msg) => {
  if (msg.msg_type === 'run.event') {
    const event = msg.payload as TraceEvent;
    handleTraceEvent(taskId, event, agents);
  }
});
```

---

## 注意事项

1. **队列机制**：runs.start 不会立即执行，而是先入队。前端需监听 `run_queued` 和 `run_started` 事件。
2. **Tab Attention**：Layer 6 需要 `tab_attention.tabs`，否则前端 Working Set 不显示。
3. **流式事件**：`model_call_chunk` 和 `tool_call_chunk` 是高频事件，前端使用 StreamBuffer 进行缓冲。
4. **Token 统计**：`run_completed` 事件的 `head.token_usage` 包含准确统计。