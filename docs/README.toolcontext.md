# ToolContext 设计文档

## 概述

`ToolContext` 是工具执行的统一上下文，包含：
- 执行状态（cancel、switch_to_background、pid、output buffer）
- Run 信息（run_id、workspace_root 等）
- 事件发送回调

## 核心组件

### ToolContext (tool_context.rs)

```rust
pub struct ToolContext {
    // === 执行状态 ===
    pub id: String,                    // tool_context_id (tc_xxx)
    pub tool_call_id: String,          // LLM tool call ID
    pub tool_name: String,
    pub status: Mutex<ToolCallStatus>,
    pub cancel_flag: Arc<AtomicBool>,  // 取消信号
    pub switch_to_background_flag: Arc<AtomicBool>,  // 切后台信号
    pub pid: Mutex<Option<u32>>,       // 进程 PID
    pub output_buffer: Mutex<String>,  // 输出缓冲区

    // === Run 信息 ===
    pub run_id: String,
    pub agent_id: String,
    pub task_id: Option<String>,
    pub workspace_root: PathBuf,

    // === 事件回调 ===
    pub event_callback: Option<Arc<ToolContextEventCallback>>,
}
```

### ToolContextRegistry (tool_context_registry.rs)

全局注册表，管理所有运行中的 ToolContext：
- `register()` / `register_sync()` - 注册 ToolContext
- `get(id)` / `get_by_tool_call_id()` - 查找 ToolContext
- `cancel(id)` - 取消工具
- `switch_to_background(id)` - 切换到后台

---

## API 流程

### tools.cancel - 取消工具执行

**请求参数**：
```json
{
  "tool_context_id": "tc_xxx",  // 或 tool_call_id
}
```

**流程**：

```
前端 WebSocket → tools.cancel
    ↓
crates/api/src/ws/methods/tools.rs:handle_tools_cancel()
    ↓
get_tool_context_registry().cancel(id)
    ↓
tool_context_registry.rs:cancel(id)
    ↓
ctx.cancel() → 设置 cancel_flag = true
    ↓
ToolContext.cancel():
  1. status = Cancelled
  2. cancel_flag.store(true)
  3. 调用 cancel_callback(pid) → kill 进程
  4. 发送 Cancelled 事件
```

**涉及的源文件**：

| 文件 | 作用 |
|------|------|
| `crates/api/src/ws/methods/tools.rs` | 接收 WebSocket 请求，调用 Registry |
| `crates/executor/src/tool_context_registry.rs` | 全局注册表，查找和取消 ToolContext |
| `crates/executor/src/tool_context.rs` | ToolContext.cancel() 实现取消逻辑 |
| `crates/executor/src/tools/shell.rs` | ShellTool.cancel_callback() kill 进程 |

**ShellTool.polling 中的取消检测**：
```rust
// shell.rs execute_foreground 的 polling loop
if ctx.cancel_flag.load(Ordering::SeqCst) {
    child.kill().await;
    ctx.fail("Cancelled");
    return;
}
```

---

### tools.background - 切换到后台模式

**请求参数**：
```json
{
  "tool_context_id": "tc_xxx",  // 或 tool_call_id
}
```

**流程**（新设计 - agentic_loop 直接检测 flag）：

```
前端 WebSocket → tools.background
    ↓
crates/api/src/ws/methods/tools.rs:handle_tools_background()
    ↓
[设置 flag]
registry.switch_to_background(id) → ctx.switch_to_background_flag = true
    ↓
[发送 trace.background.jsonl 开始事件]
tool_context_started → trace.background.jsonl
    ↓
[agentic_loop 检测 flag（100ms polling）]
execute_tool_with_context 检测 switch_to_background_flag
    ↓
立即返回 Err(SwitchedToBackground(tool_context_id))
    ↓
[发送 trace.jsonl 完成事件]
emit_tool_call_completed(status="switched_to_background")
    ↓
agentic_loop 继续执行，不阻塞
```

**涉及的源文件**：

| 文件 | 作用 |
|------|------|
| `crates/api/src/ws/methods/tools.rs` | 接收请求，设置 flag，发送 trace.background.jsonl |
| `crates/executor/src/tool_context_registry.rs` | 设置 switch_to_background_flag |
| `crates/executor/src/agentic_loop/tool_execution.rs` | polling loop 检测 flag，返回 SwitchedToBackground |
| `crates/executor/src/tools/shell.rs` | 备选：内部检测 flag，spawn 后台任务 |

**关键代码**：

```rust
// crates/executor/src/agentic_loop/tool_execution.rs:execute_tool_with_context()
loop {
    // Check switch_to_background (async mode)
    if switch_to_background_flag.load(Ordering::SeqCst) {
        tracing::info!("Tool {} switched to background", call.name);
        // 不 abort task，让它继续在后台运行
        return Err(ToolError::SwitchedToBackground(tool_context_id));
    }
    // ...
}
```

```rust
// crates/executor/src/agentic_loop/tool_execution.rs:execute_single_tool_with_trace()
match &result {
    Err(ToolError::SwitchedToBackground(tc_id)) => {
        // 发送 completed 事件，status = switched_to_background
        self.emit_tool_call_completed(..., "switched_to_background");
    }
    // ...
}
```

**备选路径**：ShellTool 内部检测：

```rust
// crates/executor/src/tools/shell.rs:execute_foreground() polling loop
if ctx.switch_to_background_flag.load(Ordering::SeqCst) {
    let pid = child.id();
    tokio::spawn(async move {
        // 后台等待进程完成
        loop {
            if cancelled { kill; return; }
            match child.wait() { complete; return; }
        }
    });
    ctx.running_in_background(json);
    return;  // 立即返回
}
```

---

## 事件流设计

### 输出流 (tool_output_chunk)

```
ShellTool.execute()
    ↓
ctx.emit_output("stdout", data)
    ↓
ToolContext.event_callback(OutputChunk, json)
    ↓
worker.rs 的 streaming_callback
    ↓
TraceEvent::tool_output_chunk()
    ↓
registry.publish_to_task() → 前端 WebSocket
```

### 启动事件 (tool_call_started / tool_context_started)

```
AgenticLoop.execute_tool_call()
    ↓
emit_tool_call_started() → trace.jsonl
    ↓
ToolContextRegistry.register_sync(ctx)
    ↓
ctx.event_callback(Started, json) → 前端
```

### 完成事件 (tool_call_completed)

```
ShellTool: child.wait() 完成
    ↓
ctx.complete(result)
    ↓
ToolContext.complete():
  1. status = Completed
  2. result = Some(result)
  3. event_callback(Completed, json)
    ↓
AgenticLoop 收到 result，继续执行
```

---

## 字段对照表

### TraceEvent::tool_output_chunk

| 参数 | 来源 | TraceEvent 字段 | content JSON 字段 |
|------|------|-----------------|-------------------|
| run_id | ctx.run_id | run_id | - |
| agent_id | ctx.agent_id | agent_id | - |
| task_id | ctx.task_id | task_id | - |
| tool_call_id | ctx.tool_call_id | tool_call_id | - |
| tool_context_id | ctx.id | tool_context_id | - |
| tool_name | ctx.tool_name | - | tool_name |
| stream | "stdout"/"stderr" | - | stream |
| data | 输出内容 | - | data |

### ToolContextStatusInfo（tools.status 返回）

| 字段 | 说明 |
|------|------|
| tool_context_id | 工具上下文 ID（tc_xxx） |
| tool_call_id | LLM tool call ID |
| tool_name | 工具名称 |
| run_id | Run ID |
| task_id | Task ID |
| agent_id | Agent ID |
| status | 状态（running/completed/failed/cancelled） |
| pid | 进程 PID（shell） |
| command | 命令（shell） |
| arguments | 工具参数 |
| start_time_ms | 开始时间戳 |
| duration_ms | 执行时长 |
| output_buffer | 输出缓冲区 |

---

## 注册时机

### 前台工具

```
AgenticLoop.execute_tool_call()
    ↓
create_tool_context() → Arc<ToolContext>
    ↓
emit_tool_call_started()
    ↓
registry.register_sync(ctx)  // 注册但不占 semaphore
    ↓
tool.execute(params, ctx)
```

### 后台工具（命令以 & 结尾）

```
ShellTool.execute()
    ↓
is_background_command(command) → true
    ↓
execute_background():
  1. spawn child process
  2. spawn stdout/stderr stream tasks
  3. spawn wait task (后台运行)
  4. ctx.running_in_background(json) → 立即返回
```

---

## 取消回调

ShellTool 提供取消回调：

```rust
fn cancel_callback(&self) -> Option<Arc<dyn Fn(u32) + Send + Sync>> {
    Some(Arc::new(|pid: u32| {
        // SIGTERM → SIGKILL
        kill -TERM -{pid}
        sleep 3s
        kill -0 {pid} && kill -KILL -{pid}
    }))
}
```

当 `ctx.cancel()` 被调用时：
1. 设置 cancel_flag
2. 调用 cancel_callback(pid)
3. ShellTool polling loop 检测 cancel_flag，kill 进程

---

## Event 发送与持久化流程

事件有两条发送路径：

### 路径一：主事件（event_callback → mpsc → forwarder → trace.jsonl）

**适用事件**：`tool_call_started`, `tool_call_completed`, `tool_call_failed`, `model_call_started/completed/failed` 等

**完整流程**：

```
AgenticLoop.emit_tool_call_started()
    ↓
event_callback("tool_call_started", json_string)
    ↓
[worker.rs] create_event_forwarding_callback → event_tx.try_send(TraceEvent)
    ↓
[worker.rs] forwarder task: event_forward_rx.recv() → registry.publish()
    ↓
[run_registry.rs] publish() → write trace.jsonl + broadcast to WebSocket
```

**源码详解**：

#### 1. AgenticLoop 发送事件

```rust
// crates/executor/src/agentic_loop/tool_execution.rs:280-306
fn emit_tool_call_started(&self, id: &str, name: &str, args: &serde_json::Value, ctx: &RunnerContext, tool_context_id: &str) {
    if let Some(callback) = &self.event_callback {
        callback("tool_call_started", &serde_json::json!({
            "tool_call_id": id,
            "tool_name": name,
            "tool_context_id": tool_context_id,
            ...
        }).to_string());
    }
}
```

#### 2. worker.rs 创建 event_callback 并转发

```rust
// crates/api/src/ws/methods/run/scheduler/worker.rs:191-201
// 创建 mpsc channel
let (event_forward_tx, mut event_forward_rx) = mpsc::channel::<TraceEvent>(256);

// 创建回调函数，发送到 channel
let event_callback = create_event_forwarding_callback(
    event_forward_tx.clone(),
    &run_id,
    &agent_id,
    &task_id,
);
```

```rust
// crates/api/src/ws/methods/run/scheduler/events.rs:10-27
pub fn create_event_forwarding_callback(
    event_tx: Sender<TraceEvent>,
    run_id: &str,
    agent_id: &str,
    task_id: &str,
) -> EventCallback {
    Box::new(move |event_type: &str, data: &str| {
        if let Ok(json) = serde_json::from_str::<serde_json::Value>(data) {
            if let Some(evt) = parse_executor_event(event_type, &json, &run_id_cb, &agent_id_cb, &task_id_cb) {
                let _ = event_tx.try_send(evt);  // 发送到 channel
            }
        }
    })
}
```

#### 3. forwarder task 接收并持久化

```rust
// crates/api/src/ws/methods/run/scheduler/worker.rs:282-290
let forwarder_handle = tokio::spawn(async move {
    while let Some(evt) = event_forward_rx.recv().await {
        registry_clone.publish(&task_id_forward, &agent_id_forward, evt).await;
    }
});
```

#### 4. RunRegistry.publish() 持久化 + WebSocket 广播

```rust
// crates/api/src/run_registry/types.rs:publish()
pub async fn publish(&self, task_id: &str, agent_id: &str, event: TraceEvent) {
    // 1. 写入 trace.jsonl
    self.write_trace_event(task_id, agent_id, &event).await;
    
    // 2. 广播到 WebSocket
    if let Some(broadcast) = &self.broadcast_tx {
        let _ = broadcast.send(event);
    }
}
```

```rust
// crates/api/src/run_registry/types.rs:write_trace_event()
async fn write_trace_event(&self, task_id: &str, agent_id: &str, event: &TraceEvent) {
    let trace_path = task_dir.join(".at").join("trace.jsonl");
    // Append JSONL line
    let line = serde_json::to_string(event)?;
    tokio::fs::write(&trace_path, line + "\n").await?;
}
```

---

### 路径二：流式事件（streaming_callback → 直接 publish_to_task）

**适用事件**：`tool_output_chunk`（shell stdout/stderr 实时输出）

**完整流程**：

```
ShellTool.execute()
    ↓
ctx.emit_output("stdout", data)
    ↓
[tool_context.rs] event_callback(OutputChunk, json)
    ↓
[worker.rs] streaming_callback → TraceEvent::tool_output_chunk()
    ↓
[worker.rs] tokio::spawn(registry.publish_to_task())
    ↓
[run_registry.rs] publish_to_task() → WebSocket broadcast (不写 trace.jsonl)
```

**源码详解**：

#### 1. ToolContext.emit_output() 调用 streaming_callback

```rust
// crates/executor/src/tool_context.rs:118-140
pub fn emit_output(&self, stream: &str, data: &str) {
    // 写入 output_buffer
    let mut buf = self.output_buffer.lock().unwrap();
    append_with_limit(&mut buf, data);

    // 调用 streaming_callback
    if let Some(callback) = &self.event_callback {
        callback(ToolContextEventType::OutputChunk, &serde_json::json!({
            "tool_context_id": self.id,
            "tool_call_id": self.tool_call_id,
            "tool_name": self.tool_name,
            "stream": stream,
            "data": data,
        }));
    }
}
```

#### 2. worker.rs streaming_callback 处理

```rust
// crates/api/src/ws/methods/run/scheduler/worker.rs:209-270
let streaming_callback = Box::new(move |_event_type, data: &serde_json::Value| {
    // 解析参数
    let tool_call_id = data.get("tool_call_id")...;
    let stream = data.get("stream")...;
    let output_data = data.get("data")...;

    // 创建 TraceEvent
    let event = TraceEvent::tool_output_chunk(
        &run_id, &agent_id, &task_id,
        tool_call_id, tool_context_id, tool_name, stream, output_data,
    );

    // 直接发送（不经过 forwarder）
    tokio::spawn(async move {
        registry_clone.publish_to_task(&task_id_clone, &event).await;
    });
});
```

#### 3. RunRegistry.publish_to_task() 只广播不持久化

```rust
// crates/api/src/run_registry/types.rs:publish_to_task()
pub async fn publish_to_task(&self, task_id: &str, event: &TraceEvent) {
    // 只广播到 WebSocket，不写入 trace.jsonl
    if let Some(broadcast) = &self.broadcast_tx {
        let _ = broadcast.send(event.clone());
    }
}
```

---

### 两条路径对比

| 特性 | 主事件路径 | 流式事件路径 |
|------|-----------|-------------|
| callback | `event_callback` | `streaming_callback` |
| 中间环节 | mpsc channel + forwarder | 直接 spawn |
| 持久化 | 写入 trace.jsonl | 不写入 |
| WebSocket | 广播 | 广播 |
| 事件类型 | started/completed/failed | output_chunk |
| 顺序保证 | forwarder 顺序处理 | 无顺序保证 |

---

### WebSocket 广播机制

```rust
// crates/api/src/run_registry/types.rs
pub struct RunRegistry {
    /// WebSocket broadcast sender
    broadcast_tx: broadcast::Sender<TraceEvent>,
}

// 创建时
let (broadcast_tx, _) = broadcast::channel(256);

// 前端订阅
// crates/api/src/ws/router.rs
WebSocket handler: broadcast_rx.subscribe() → send to client
```

前端通过 WebSocket 连接后，订阅 broadcast channel，收到所有事件：

```json
// WebSocket 消息格式
{
  "type": "trace_event",
  "payload": {
    "event_type": "tool_call_completed",
    "run_id": "run_xxx",
    "tool_call_id": "xxx",
    ...
  }
}
```

---

### 关键源文件汇总

| 文件 | 作用 |
|------|------|
| `crates/executor/src/agentic_loop/tool_execution.rs` | emit_tool_call_started/completed/failed |
| `crates/executor/src/tool_context.rs` | emit_output(), complete(), fail() |
| `crates/api/src/ws/methods/run/scheduler/worker.rs` | 创建 event_callback 和 streaming_callback |
| `crates/api/src/ws/methods/run/scheduler/events.rs` | parse_executor_event() 解析 JSON 为 TraceEvent |
| `crates/api/src/run_registry/types.rs` | publish() 写 trace.jsonl + broadcast |
| `crates/core/src/trace_event/factories/*.rs` | TraceEvent 构造工厂 |