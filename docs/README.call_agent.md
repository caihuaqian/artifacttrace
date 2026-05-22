# call_agent 工具执行流程

## 概述

`call_agent` 是一个工具，允许一个 Agent 调用另一个 Agent 执行子任务。执行完成后，结果通过 `return_run` 带回调用者 Agent。

## 关键代码路径

| 文件 | 作用 |
|------|------|
| `executor/src/tools/call_agent.rs` | call_agent 工具定义，调用 CallAgentHandler |
| `executor/src/agentic_loop/tool_execution.rs` | 工具执行入口，处理 tool_call |
| `executor/src/lib.rs` | 定义 `CallAgentHandler` trait，提供 `set_call_agent_handler()` |
| `api/src/callagent_handler/callagent_impl.rs` | ApiCallAgentHandler 实现，区分内置/外置 |
| `executor/src/external_loop/queue.rs` | ExternalAgentQueue，管理外置智能体排队 |
| `api/src/run_registry.rs` | RunRegistry，管理内置智能体排队 |
| `api/src/ws/methods/run/scheduler/worker.rs` | 内置智能体执行 Worker |
| `api/src/callagent_handler/event_handler_impl.rs` | `execute_external_agent()`，外置智能体执行 |

## 执行流程

### 1. 工具调用入口

```
工具触发
    ↓
tool_execution.rs: handle_tool_call()
    ↓
tools/call_agent.rs: execute()
    ↓
CallAgentHandler::handle_callagent()
```

### 2. 区分内置/外置智能体

在 `callagent_impl.rs:111-150`：

```rust
// 检查是否为外置智能体
if let Ok(registry) = ExternalAgentRegistry::load(&task_id, &workspace_root) {
    if let Some(Some(session)) = registry.get(&target_agent_id).ok() {
        // 外置智能体 → 使用 ExternalAgentQueue
    }
}
// 否则 → 内置智能体，使用 RunRegistry
```

判断逻辑：
1. 加载 `ExternalAgentRegistry`（从 `.at/external_agents/` 目录）
2. 查找 `target_agent_id` 对应的 session
3. 如果找到 → 外置智能体
4. 否则 → 内置智能体

### 3. 内置智能体流程

```rust
// callagent_impl.rs:152-187
let request = RunsStartParams {
    task_id: Some(task_id),
    agent_id: Some(target_agent_id),
    run_mode: Some("delegate".to_string()),
    parent_agent_id: Some(agent_id),  // 调用者 Agent
    parent_run_id: Some(run_id),      // 调用者 Run
    ...
};

let queue_id = registry.enqueue_only(&task_id, &target_agent_id, request).await;
return Ok(queue_id);  // 立即返回
```

**特点：**
- 直接入队，立即返回 `queue_id`
- 后台执行：`scheduler/worker.rs` 通过 `execute_run_worker()` 执行
- 完成后调用 `create_return_run()` 带回结果

### 4. 外置智能体流程

```rust
// callagent_impl.rs:95-147
let queue_result = external_queue.try_start_or_enqueue(
    &session_id,  // 排队 key（SESSION_ID）
    &external_run_id,
    &target_agent_id,
    &task_id,
    "send",
    queue_params,
    ...
).await;

match queue_result {
    ExecuteResult::Queued { queue_id, .. } => {
        // Session busy，入队
        return Ok(queue_id);  // 立即返回
    }
    ExecuteResult::Started { run_id, cancel_flag } => {
        // Session idle，立即启动
        execute_external_agent(...);  // spawn 后台执行
        return Ok(format!("external-{}", started_run_id));  // 立即返回
    }
}
```

**特点：**
- 根据 SESSION_ID 判断是否 busy
- Busy → 入队，返回 queue_id
- Idle → spawn 后台执行，返回 run_id
- **关键改动**：`execute_external_agent()` 现在是同步函数，内部 spawn，不再 await

### 5. 线程模型

```
┌─────────────────────────────────────────────────────────────┐
│                    主线程（Agent 执行）                        │
│                                                              │
│  1. call_agent 工具被调用                                     │
│  2. CallAgentHandler.handle_callagent()                      │
│  3. 判断内置/外置                                             │
│  4. 入队或 spawn 后台执行                                     │
│  5. 立即返回 queue_id/run_id                                 │
│                                                              │
└──────────────────────┬──────────────────────────────────────┘
                       │ spawn
                       ↓
┌─────────────────────────────────────────────────────────────┐
│               内置智能体执行线程                               │
│                                                              │
│  scheduler/worker.rs: execute_run_worker()                   │
│  - RunRegistry.enqueue_only() 入队                           │
│  - scheduler 通过 Notify 唤醒                                │
│  - 执行 Run（LLM + Tools）                                    │
│  - 完成后调用 create_return_run()                            │
│                                                              │
└─────────────────────────────────────────────────────────────┘

┌─────────────────────────────────────────────────────────────┐
│               外置智能体执行线程                               │
│                                                              │
│  event_handler_impl.rs: execute_external_agent()             │
│  - tokio::spawn() 启动                                        │
│  - 执行 external_agent_loop()（调用 runner.sh）               │
│  - TraceWatcher 监控 trace.jsonl                              │
│  - 完成后调用 create_return_run()                            │
│  - 触发下一个排队请求                                          │
│                                                              │
└─────────────────────────────────────────────────────────────┘
```

### 6. return_run 创建

**内置智能体：**
- `scheduler/worker.rs:370-384`
- 执行完成后，调用 `create_return_run()`

**外置智能体：**
- `event_handler_impl.rs:290-304`（在 spawn 内部）
- 执行完成后，调用 `create_return_run()`

**return_run 参数：**
```rust
RunsStartParams {
    task_id: Some(task_id),
    agent_id: Some(parent_agent_id),  // 调用者 Agent
    inputs: Some(serde_json::json!({
        "child_run_id": child_run_id,
        "child_agent_id": child_agent_id,
        "child_result": output,        // 子 Agent 的输出
        "child_status": format!("{:?}", status),
    })),
    parent_agent_id: Some(child_agent_id),  // 标记来源
    run_mode: Some("return".to_string()),
    ...
}
```

### 7. 返回值处理

**工具返回值：**
- 内置：`queue_id`（如 `run_20260511_xxx`）
- 外置：`external-{run_id}`（如 `external-run_20260511_xxx`）

**return_run 的 child_result 内容：**
- 从 `trace.jsonl` 的 `model_call_completed` 事件读取
- 提取 `text` 类型输出（回复内容）和 `references` 类型输出（参考来源）
- 不包含 `thinking_chain`（思考过程不传递给父 Agent）
- 详见 `executor/src/external_loop/trace_reader.rs`

## 核心改动（2026-05-11）

### 问题
原代码在 `ExecuteResult::Started` 分支调用 `execute_external_agent().await`，导致阻塞等待外置智能体执行完成。

### 解决方案
1. `execute_external_agent()` 改为同步函数，内部 `tokio::spawn`
2. 调用时去掉 `.await`，直接返回
3. 所有准备工作（创建目录、发送事件、加载历史）都在 spawn 内部完成

### 代码位置
- `event_handler_impl.rs:116-220`：函数改为非 async，内部 spawn
- `callagent_impl.rs:144`：去掉 `.await`
- `queue_handler_impl.rs:133`：去掉 `.await`

## 数据流

```
┌─────────────┐
│ call_agent  │
│ 工具调用     │
└─────────────┘
      │
      ↓ 判断内置/外置
      │
┌─────┴─────┐
│           │
│ 内置      │ 外置
│           │
↓           ↓
RunRegistry  ExternalAgentQueue
.enqueue()   .try_start_or_enqueue()
      │           │
      │           ├─ Queued → 入队返回
      │           └─ Started → spawn 执行
      │
      ↓           ↓
scheduler    external_agent_loop
worker       (runner.sh)
      │           │
      │           ↓
      │       trace.jsonl
      │           │
      │           ↓
      │       TraceWatcher
      │           │
      │           ↓
      │       read_trace_result()
      │           │
      ↓           ↓
create_return_run()
      │
      ↓
┌─────────────┐
│ return_run  │
│ 带回结果     │
└─────────────┘
      │
      ↓
父 Agent 收到
child_result
```

## 排队机制

### 内置智能体（RunRegistry）
- 每个 `(task_id, agent_id)` 有独立队列
- 使用 `Notify` 唤醒 scheduler
- FIFO 执行

### 外置智能体（ExternalAgentQueue）
- 按 SESSION_ID 排队（同一 session 的请求串行）
- `try_start_or_enqueue()` 检查 session 是否 busy
- Busy → 入队，等待 `mark_completed()` 触发
- Idle → 立即执行
- 执行完成后触发 `ExternalAgentQueueNextHandler` 处理下一个排队请求

## 队列状态推送时机

### 外置智能体队列状态推送

推送 `external_agent_queue_updated` 事件的时机：

| 触发点 | 文件位置 | 说明 |
|--------|---------|------|
| 入队 | `callagent_impl.rs:121` | session busy，请求入队 |
| 开始执行 | `callagent_impl.rs:131` | session 从 idle 变 busy |
| 执行完成 | `event_handler_impl.rs:322` | session 从 busy 变 idle |

推送内容：
```json
{
  "type": "external_agent_queue_updated",
  "task_id": "...",
  "agents": [
    {
      "agent_id": "aki",
      "is_running": true,
      "queue_length": 2,
      "queue_items": [...]
    }
  ],
  "count": 1
}
```

### 统一队列状态推送（可选）

`push_all_agents_queue_status()` 函数可同时推送内置+外置智能体的队列状态，事件类型为 `agent_queue_updated`。

**当前未启用**，后续如需统一可替换 `push_external_agents_list`。