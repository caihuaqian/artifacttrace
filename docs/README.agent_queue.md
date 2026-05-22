# Agent Queue 机制说明

本文档说明内置智能体和外置智能体的排队执行机制，包括 `runs.start` 和 `call_agent` 两种触发方式。

## 核心改动（2026-05-11）

**统一队列架构：** 内置和外置智能体现在使用完全一致的调度模式：

| 特性 | 内置智能体 | 外置智能体 |
|------|-----------|-----------|
| 入队方式 | `enqueue_only()` | `enqueue_only()` |
| 调度器 | `RunRegistry.scheduler` | `ExternalAgentQueue.scheduler` |
| 执行方式 | scheduler worker 后台执行 | scheduler worker 后台执行 |
| return_run | worker 内统一创建 | worker 内统一创建 |

## 术语定义

| 术语 | 说明 |
|------|------|
| **内置智能体** | 运行在 ArtifactTrace 内部的 Agent，使用 LLM API + Tool 执行 |
| **外置智能体** | 运行在外部的 Agent（如 Kimi、Claude），通过 runner.sh 调用 |
| **SESSION_ID** | 外置智能体的会话标识，用于排队（同一 session 的请求串行） |
| **RunRegistry** | 内置智能体的队列管理器 |
| **ExternalAgentQueue** | 外置智能体的队列管理器 |

## 触发方式对比

| 触发方式 | 来源 | 入口文件 | 说明 |
|----------|------|----------|------|
| **runs.start** | 前端 WebSocket | `handlers/start.rs` | 用户点击发送按钮 |
| **call_agent** | Agent 内部 | `callagent_impl.rs` | Agent 调用子 Agent |

---

## 统一调度流程

```
入队（统一入口）
    │
    ↓ 判断内置/外置智能体
    │
┌───┴───┐
│       │
内置    外置
│       │
↓       ↓
RunRegistry  ExternalAgentQueue
.enqueue_only()  .enqueue_only()
│       │
↓       ↓
Notify.wakeup  Notify.wakeup
│       │
↓       ↓
Scheduler   Scheduler
(worker.rs)  (external_worker.rs)
│       │
↓       ↓
execute_run  execute_external
_worker()    _agent_worker()
│       │
↓       ↓
LLM+Tools   external_agent_loop
│       │
↓       ↓
create_return  create_return
_run()        _run()（统一）
│       │
↓       ↓
父Agent收到结果
```

---

## Return Run 机制（统一实现）

当子 Agent 执行完成后，需要创建 `return_run` 把结果带回父 Agent。

### 统一实现位置

| Agent 类型 | 触发位置 | 使用函数 |
|------------|----------|----------|
| **内置** | `scheduler/worker.rs:372` | `create_return_run()` |
| **外置** | `scheduler/external_worker.rs:210` | `create_return_run()` |

两个 worker 都调用同一个 `scheduler/history.rs:56` 的 `create_return_run()` 函数。

### 输出内容来源

**内置智能体：** 从 `trace.jsonl` 提取 `text` 类型输出

**外置智能体：** 从 `trace.jsonl` 提取 `text` + `references`（不包含 `thinking_chain`）

---

## Scheduler 启动

**位置：** `handlers/mod.rs:29-35`

```rust
pub fn init_scheduler(workspace_root: PathBuf) {
    start_scheduler(workspace_root.clone());           // 内置
    start_external_agent_scheduler(workspace_root);    // 外置
}
```

---

## 关键文件索引

| 文件 | 作用 |
|------|------|
| `handlers/start.rs` | runs.start 处理（前端发起） |
| `callagent_handler/callagent_impl.rs` | CallAgentHandler 实现 |
| `scheduler/worker.rs` | 内置智能体执行 Worker |
| `scheduler/external_worker.rs` | 外置智能体执行 Worker |
| `scheduler/history.rs` | create_return_run() 统一实现 |
| `run_registry/queue.rs` | 内置智能体队列操作 |
| `executor/external_loop/queue.rs` | 外置智能体队列操作 |