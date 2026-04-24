# Tool Output 与 ToolContext 分析文档

## 概述

ToolContext 是工具执行的上下文容器，负责：
1. 记录工具执行过程中的输出
2. 实时推送输出到前端 WebSocket
3. 管理工具状态（Running/Completed/Failed/Cancelled）

---

## 1. ToolContext 输出记录机制

### 1.1 核心数据结构

```rust
// tool_context.rs
pub struct ToolContext {
    // 输出缓冲区（最多 64KB）
    pub output_buffer: Mutex<String>,
    
    // 事件回调（推送输出到前端）
    pub event_callback: Option<Arc<ToolContextEventCallback>>,
    
    // 状态
    pub status: Mutex<ToolCallStatus>,
    pub result: Mutex<Option<serde_json::Value>>,
    pub error: Mutex<Option<String>>,
}
```

### 1.2 emit_output 方法

```rust
// tool_context.rs:119-141
pub fn emit_output(&self, stream: &str, data: &str) {
    // 1. 写入 output_buffer（带大小限制）
    {
        let mut buf = self.output_buffer.lock().unwrap();
        append_with_limit(&mut buf, data);  // 最多 64KB
    }

    // 2. 推送事件到前端 WebSocket
    if let Some(callback) = &self.event_callback {
        callback(ToolContextEventType::OutputChunk, &serde_json::json!({
            "tool_context_id": self.id,
            "tool_call_id": self.tool_call_id,
            "run_id": self.run_id,
            "task_id": self.task_id,
            "agent_id": self.agent_id,
            "tool_name": self.tool_name,
            "stream": stream,       // "stdout" / "stderr" / "progress"
            "data": data,
        }));
    }
}
```

### 1.3 stream_output 辅助函数

用于后台工具的流式输出：

```rust
// tool_context.rs:408-460
pub async fn stream_output<S>(stream: S, ctx: Arc<ToolContext>, stream_name: &'static str)
where S: tokio::io::AsyncRead + Unpin + Send {
    const CHUNK_SIZE: usize = 100;
    const FLUSH_INTERVAL_MS: u64 = 100;

    loop {
        // 读取数据块
        match reader.read(&mut byte_buf).await {
            Ok(n) => {
                chunk_buf.extend_from_slice(&byte_buf[..n]);
                // 每 100 字节或每 100ms 推送一次
                if chunk_buf.len() >= CHUNK_SIZE {
                    ctx.emit_output(stream_name, &String::from_utf8_lossy(&chunk_buf));
                    chunk_buf.clear();
                }
            }
            // ...
        }
    }
}
```

---

## 2. ShellTool 输出实现分析

ShellTool 是**唯一有实时中间输出**的内置工具。

### 2.1 前台执行（execute_foreground）

```rust
// shell.rs:238-387
async fn execute_foreground(&self, command: &str, working_dir: &Path, ...) {
    // 1. 启动子进程
    let mut child = tokio::process::Command::new("sh")
        .arg("-c")
        .arg(command)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();

    // 2. 启动流式输出任务（关键！）
    if let Some(s) = stdout {
        tokio::spawn(Self::stream_foreground(s, ctx_clone.clone(), "stdout"));
    }
    if let Some(s) = stderr {
        tokio::spawn(Self::stream_foreground(s, ctx_clone.clone(), "stderr"));
    }

    // 3. 等待进程完成
    loop {
        // 检查取消、超时、切换后台
        match child.wait().await {
            Ok(status) => {
                // 完成：输出已在 ToolContext.output_buffer 中
                let output = ctx_clone.get_output();
                ctx_clone.complete(serde_json::json!({
                    "command": command,
                    "exit_code": status.code(),
                    "output_buffer": output,
                }));
                return;
            }
            // ...
        }
    }
}
```

### 2.2 stream_foreground 方法

逐行读取并推送输出：

```rust
// shell.rs:390-416
async fn stream_foreground<S>(stream: S, ctx: Arc<ToolContext>, stream_name: &'static str) {
    let mut reader = AsyncBufReader::new(stream);
    let mut buf = String::new();

    loop {
        buf.clear();
        match reader.read_line(&mut buf).await {
            Ok(0) => break,  // EOF
            Ok(_) => {
                // 关键：实时推送输出
                ctx.emit_output(stream_name, &buf);
            }
            Err(e) => break,
        }
    }
}
```

### 2.3 后台执行（execute_background）

```rust
// shell.rs:143-236
async fn execute_background(&self, command: &str, ...) {
    // 1. 切换到异步模式（发送 tool_context_started）
    registry.switch_async_mode(&ctx.id);

    // 2. 启动子进程
    let mut child = Command::new("sh").arg("-c").arg(command).spawn();

    // 3. 使用 stream_output 辅助函数（区别于前台）
    if let Some(s) = stdout {
        tokio::spawn(crate::tool_context::stream_output(s, ctx_arc.clone(), "stdout"));
    }
    if let Some(s) = stderr {
        tokio::spawn(crate::tool_context::stream_output(s, ctx_arc.clone(), "stderr"));
    }

    // 4. 后台等待任务
    tokio::spawn(async move {
        loop {
            match child.wait().await {
                Ok(status) => {
                    ctx_arc.complete(serde_json::json!({
                        "command": command,
                        "exit_code": status.code(),
                    }));
                    return;
                }
                // ...
            }
        }
    });

    // 5. 立即返回（告诉 LLM 工具在后台运行）
    ctx.running_in_background(...);
}
```

---

## 3. 其他 Tool 输出对比

### 3.1 MCP Tool Wrapper

```rust
// mcp/tool_wrapper.rs:53-81
async fn execute(&self, params: serde_json::Value, ctx: Arc<ToolContext>) {
    // 一次性调用 MCP server
    let result = self.client.call_tool(&self.tool.name, params).await;

    // 无中间输出！直接返回最终结果
    if result.is_error {
        ctx.fail(content);
    } else {
        ctx.complete(serde_json::json!({ "output": content }));
    }
}
```

**问题**：MCP tool 没有中间输出，用户看不到执行过程。

### 3.2 ReadFile Tool

```rust
// read_file.rs
async fn execute(&self, params: serde_json::Value, ctx: Arc<ToolContext>) {
    // 读取文件（一次性操作）
    let content = std::fs::read_to_string(path);

    // 无中间输出，直接返回
    ctx.complete(serde_json::json!({ "content": content }));
}
```

### 3.3 Http Tool

```rust
// http.rs
async fn execute(&self, params: serde_json::Value, ctx: Arc<ToolContext>) {
    // 发送 HTTP 请求
    let response = client.get(url).send().await;
    let body = response.text().await;

    // 无中间输出，直接返回
    ctx.complete(serde_json::json!({ "body": body }));
}
```

---

## 4. 对比总结

| Tool | 输出方式 | emit_output | 实时推送 |
|------|----------|-------------|----------|
| ShellTool | 流式（stdout/stderr） | ✅ 每行/每块 | ✅ |
| McpToolWrapper | 一次性 | ❌ | ❌ |
| ReadFile | 一次性 | ❌ | ❌ |
| Http | 一次性 | ❌ | ❌ |
| WriteFile | 一次性 | ❌ | ❌ |
| Glob | 一次性 | ❌ | ❌ |

---

## 5. 为什么 ShellTool 有中间输出？

ShellTool 执行的是**外部进程**：
- 进程有 stdout/stderr 管道
- 可以逐行/逐块读取
- 适合长时间运行、有实时输出的场景

其他工具执行的是**内部函数/API调用**：
- 调用完成后才有结果
- 没有中间输出流
- 通常很快完成，不需要实时反馈

---

## 6. MCP Tool 中间输出改进方案

### 方案 A：支持 MCP streaming（如果 MCP server 支持）

```rust
async fn execute(&self, params: serde_json::Value, ctx: Arc<ToolContext>) {
    // 检查 tool 是否支持 streaming
    if self.tool.annotations.streaming {
        // 流式调用
        self.client.call_tool_streaming(&self.tool.name, params, |chunk| {
            ctx.emit_output("output", chunk);
        }).await;
    } else {
        // 一次性调用
        let result = self.client.call_tool(...).await;
        ctx.complete(...);
    }
}
```

### 方案 B：进度回调

对于长时间 MCP 调用，发送进度事件：

```rust
async fn execute(&self, params: serde_json::Value, ctx: Arc<ToolContext>) {
    ctx.emit_progress("Calling MCP server...", None);
    
    let result = self.client.call_tool(...).await;
    
    ctx.emit_progress("Processing response...", Some(50));
    
    ctx.complete(...);
}
```

---

## 7. 输出流转完整路径

```
Tool.execute()
    ↓
ctx.emit_output("stdout", data)     ← 只有 ShellTool 调用
    ↓
┌────────────────────────────────────┐
│ 1. output_buffer += data (64KB max)│
│ 2. callback(OutputChunk, ...)      │
└────────────────────────────────────┘
    ↓
WebSocket → 前端 tool_output_chunk
    ↓
前端 ToolOutputBuffer 更新
    ↓
ToolOutputStatusBar 渲染
```

---

## 8. 源码文件汇总

| 文件 | 作用 |
|------|------|
| `executor/src/tool_context.rs` | ToolContext 核心，emit_output 实现 |
| `executor/src/tools/shell.rs` | ShellTool 流式输出实现 |
| `executor/src/mcp/tool_wrapper.rs` | MCP Tool Wrapper（无中间输出） |
| `executor/src/tools/read_file.rs` | ReadFile（一次性返回） |
| `executor/src/tools/http.rs` | Http（一次性返回） |
| `api/src/ws/runSlice.ts` | 前端 WebSocket 输出处理 |
| `frontend/src/components/ToolOutputStatusBar.tsx` | 前端输出渲染 |

---

## 9. Tool 开发规范

### 9.1 Tool Trait 接口

```rust
#[async_trait]
pub trait Tool: Send + Sync {
    fn name(&self) -> &str;                              // 工具名称
    fn source(&self) -> &str { "builtin" }               // 来源（builtin/mcp）
    fn description(&self) -> &str;                       // 描述（给 LLM 看）
    fn parameters_schema(&self) -> serde_json::Value;    // 参数 schema
    
    // 可选：取消回调（用于 kill 进程）
    fn cancel_callback(&self) -> Option<Arc<dyn Fn(u32) + Send + Sync>> { None }
    
    // 可选：执行超时
    fn execution_timeout(&self) -> Duration { Duration::from_secs(60) }
    
    // 必须实现：执行逻辑
    async fn execute(&self, params: serde_json::Value, ctx: Arc<ToolContext>);
}
```

### 9.2 ToolContext 接口规范

#### 9.2.1 输出相关

| 方法 | 用途 | 参数 | 调用时机 |
|------|------|------|----------|
| `emit_output(stream, data)` | 实时输出 | stream: "stdout"/"stderr"/"progress", data: 输出文本 | 有中间输出时 |
| `emit_progress(message, percent)` | 进度更新 | message: 进度描述, percent: 0-100 | 长任务进度更新 |
| `get_output()` | 获取累积输出 | 无 | 完成时获取历史输出 |

```rust
// 示例：实时输出
ctx.emit_output("stdout", "Processing file...\n");

// 示例：进度更新
ctx.emit_progress("Downloading...", Some(50));
```

#### 9.2.2 状态相关

| 方法 | 用途 | 参数 | 调用时机 |
|------|------|------|----------|
| `complete(result)` | 成功完成 | result: JSON 结果 | 执行成功结束时 |
| `fail(error)` | 执行失败 | error: 错误信息 | 执行失败结束时 |
| `running_in_background(info)` | 后台运行 | info: JSON 信息 | 切换到后台模式时 |

```rust
// 示例：成功完成
ctx.complete(serde_json::json!({
    "output": result_text,
    "duration_ms": duration.as_millis(),
}));

// 示例：执行失败
ctx.fail(format!("Failed to read file: {}", error));

// 示例：后台运行（立即返回给 LLM，但继续执行）
ctx.running_in_background(serde_json::json!({
    "status": "running_in_background",
    "tool_context_id": ctx.id,
    "message": "Tool is running in background.",
}));
```

#### 9.2.3 取消相关

| 方法 | 用途 | 参数 | 调用时机 |
|------|------|------|----------|
| `is_cancelled()` | 检查取消状态 | 无 | polling loop 中检查 |
| `update_pid(pid)` | 更新进程 PID | pid: 进程 ID | 启动外部进程后 |
| `cancel_callback` | 取消回调 | 在 Tool trait 中定义 | 注册 kill 逻辑 |

```rust
// 示例：在 polling loop 中检查取消
loop {
    if ctx.is_cancelled() {
        child.kill().await;
        ctx.fail("Cancelled".to_string());
        return;
    }
    // ... 其他检查
}
```

### 9.3 Tool 实现模板

#### 9.3.1 简单工具（一次性返回）

```rust
pub struct MySimpleTool;

#[async_trait]
impl Tool for MySimpleTool {
    fn name(&self) -> &str { "my_simple_tool" }
    
    fn description(&self) -> &str { "Do something simple" }
    
    fn parameters_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "input": { "type": "string" }
            },
            "required": ["input"]
        })
    }
    
    async fn execute(&self, params: serde_json::Value, ctx: Arc<ToolContext>) {
        // 1. 解析参数
        let input = match require_str(&params, "input") {
            Ok(s) => s,
            Err(e) => {
                ctx.fail(e.to_string());
                return;
            }
        };
        
        // 2. 执行操作
        let result = do_something(input);
        
        // 3. 返回结果（必须调用 complete 或 fail）
        match result {
            Ok(output) => ctx.complete(serde_json::json!({ "output": output })),
            Err(e) => ctx.fail(e.to_string()),
        }
    }
}
```

#### 9.3.2 流式输出工具

```rust
pub struct MyStreamingTool;

#[async_trait]
impl Tool for MyStreamingTool {
    fn name(&self) -> &str { "my_streaming_tool" }
    
    // ... 其他方法
    
    async fn execute(&self, params: serde_json::Value, ctx: Arc<ToolContext>) {
        // 1. 启动外部进程或长任务
        let mut child = tokio::process::Command::new("my-program")
            .stdout(Stdio::piped())
            .spawn();
        
        // 2. 更新 PID（用于取消）
        if let Some(pid) = child.id() {
            ctx.update_pid(pid);
        }
        
        // 3. 启动流式输出任务
        let ctx_clone = Arc::clone(&ctx);
        if let Some(stdout) = child.stdout.take() {
            tokio::spawn(async move {
                let mut reader = BufReader::new(stdout).lines();
                while let Some(line) = reader.next_line().await.transpose() {
                    if let Ok(line) = line {
                        ctx_clone.emit_output("stdout", &line);
                    }
                }
            });
        }
        
        // 4. 等待完成，同时检查取消
        loop {
            if ctx.is_cancelled() {
                child.kill().await;
                ctx.fail("Cancelled".to_string());
                return;
            }
            
            match child.try_wait() {
                Ok(Some(status)) => {
                    let output = ctx.get_output();
                    ctx.complete(serde_json::json!({
                        "exit_code": status.code(),
                        "output": output,
                    }));
                    return;
                }
                Ok(None) => tokio::time::sleep(Duration::from_millis(100)).await,
                Err(e) => {
                    ctx.fail(e.to_string());
                    return;
                }
            }
        }
    }
    
    // 5. 提供取消回调
    fn cancel_callback(&self) -> Option<Arc<dyn Fn(u32) + Send + Sync>> {
        Some(Arc::new(|pid: u32| {
            // kill 进程的逻辑
            #[cfg(unix)]
            std::process::Command::new("kill")
                .arg("-TERM")
                .arg(pid.to_string())
                .spawn()
                .ok();
        }))
    }
}
```

#### 9.3.3 后台执行工具

```rust
pub struct MyBackgroundTool;

#[async_trait]
impl Tool for MyBackgroundTool {
    fn name(&self) -> &str { "my_background_tool" }
    
    fn execution_timeout(&self) -> Duration {
        Duration::from_secs(24 * 3600)  // 后台工具超时更长
    }
    
    async fn execute(&self, params: serde_json::Value, ctx: Arc<ToolContext>) {
        // 1. 判断是否应该后台执行
        let is_background = should_run_in_background(&params);
        
        if is_background {
            // 2. 切换到异步模式（发送 tool_context_started）
            let registry = get_tool_context_registry();
            if let Some(reg) = registry {
                reg.switch_async_mode(&ctx.id);
            }
            
            // 3. 启动后台任务
            tokio::spawn(async move {
                // 执行长时间任务...
                loop {
                    if ctx.is_cancelled() {
                        ctx.fail("Cancelled".to_string());
                        return;
                    }
                    // ... 任务逻辑
                }
                ctx.complete(result);
            });
            
            // 4. 立即返回（告诉 LLM 工具在后台）
            ctx.running_in_background(serde_json::json!({
                "status": "running_in_background",
                "tool_context_id": ctx.id,
                "message": "Tool is running in background.",
            }));
        } else {
            // 前台执行...
        }
    }
}
```

### 9.4 关键规范

#### 必须遵守

1. **必须调用 complete 或 fail**：execute() 结束时必须调用其中一个，否则 ToolContext 状态不会更新。

2. **使用 require_str 解析参数**：不要直接访问 params.get()，使用 `require_str()` 或 `optional_str()`。

3. **检查取消状态**：长时间任务必须在 polling loop 中检查 `ctx.is_cancelled()`。

4. **正确传递 Arc<ToolContext>**：使用 `Arc::clone(&ctx)` 传递到 spawn 的任务中。

#### 推荐做法

1. **更新 PID**：启动外部进程后调用 `ctx.update_pid(pid)`。

2. **提供 cancel_callback**：对于外部进程工具，提供取消回调。

3. **emit_output 实时输出**：有中间输出时使用，而不是等完成后一次性返回。

4. **emit_progress 进度更新**：对于可预估进度长任务，定期更新进度。

#### 不要做的事

1. **不要忘记更新 PID**：否则取消时无法 kill 进程。

2. **不要阻塞 execute()**：长时间任务应该 spawn 到后台，主函数等待或立即返回。

3. **不要重复调用 complete/fail**：这两个方法有状态检查，只会生效一次。

4. **不要在 emit_output 中传大块数据**：每块建议 ≤ 100 字节，避免前端渲染压力。

### 9.5 参数解析工具

```rust
// 必需参数（失败会返回友好错误）
pub fn require_str<'a>(params: &'a serde_json::Value, name: &str) -> Result<&'a str, ToolError>;

// 可选参数
pub fn optional_str<'a>(params: &'a serde_json::Value, name: &str) -> Option<&'a str>;

// 必需参数（通用）
pub fn require_param<'a>(params: &'a serde_json::Value, name: &str) -> Result<&'a serde_json::Value, ToolError>;

// 软错误（不抛异常，返回错误结果）
pub fn soft_error_param(message: impl Into<String>) -> ToolOutput;
```

### 9.6 完整示例：Echo Tool

```rust
pub struct EchoTool;

#[async_trait]
impl Tool for EchoTool {
    fn name(&self) -> &str { "echo" }
    
    fn description(&self) -> &str { "Echo text back" }
    
    fn parameters_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "text": { "type": "string", "description": "Text to echo" }
            },
            "required": ["text"]
        })
    }
    
    async fn execute(&self, params: serde_json::Value, ctx: Arc<ToolContext>) {
        let text = match require_str(&params, "text") {
            Ok(t) => t,
            Err(e) => {
                ctx.fail(e.to_string());
                return;
            }
        };
        
        // 简单工具：直接返回
        ctx.complete(serde_json::json!({
            "echoed": text
        }));
    }
    
    fn execution_timeout(&self) -> Duration {
        Duration::from_secs(5)  // echo 应该很快
    }
}
```

---

## 10. 超时机制分析

### 10.1 超时层级

超时机制有**两个层级**：

| 层级 | 位置 | 作用 |
|------|------|------|
| Tool 层 | `tool.rs::execution_timeout()` | Tool trait 默认超时 |
| Shell 层 | `shell.rs::execute_foreground()` | Shell 内部轮询超时检查 |

### 10.2 默认超时值

```rust
// tool.rs:111-113 (Tool trait 默认)
fn execution_timeout(&self) -> Duration {
    Duration::from_secs(60)  // 默认 60 秒
}

// shell.rs:14-16 (ShellTool 常量)
const MAX_BACKGROUND_TIMEOUT_SECS: u64 = 24 * 3600;  // 后台: 24 小时
const DEFAULT_FOREGROUND_TIMEOUT_SECS: u64 = 60;     // 前台默认: 60 秒
```

### 10.3 Shell 超时逻辑

```rust
// shell.rs:94-96 (ShellTool 覆盖 execution_timeout)
fn execution_timeout(&self) -> std::time::Duration {
    std::time::Duration::from_secs(MAX_BACKGROUND_TIMEOUT_SECS)  // 24 小时
}

// shell.rs:114-121 (前台命令超时计算)
let timeout_secs = if is_background {
    MAX_BACKGROUND_TIMEOUT_SECS  // 后台: 24 小时
} else {
    optional_str(&params, "timeout")
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(DEFAULT_FOREGROUND_TIMEOUT_SECS)  // 默认 60 秒
        .min(MAX_BACKGROUND_TIMEOUT_SECS)  // 上限 24 小时
};
```

### 10.4 超时执行路径

#### 前台命令（无 `&`）

当用户调用 `shell` 传入 `timeout=100`：

```
1. agentic_loop 调用 tool.execution_timeout()
   → 返回 24 小时（ShellTool 覆盖值）
   
2. agentic_loop 启动 polling loop（每 100ms 检查一次）

3. ShellTool.execute_foreground() 内部：
   - timeout_secs = 100（从 params.timeout 解析）
   - 自己的 polling loop（每 100ms 检查一次）

4. 100 秒后：
   - ShellTool 检测到超时 → child.kill() → ctx.fail("Timeout after 100s")
   - agentic_loop 检测到 ctx 状态变化 → 结束 polling
   
结果：ShellTool 内部超时先触发（100s），agentic_loop 超时（24h）不会触发
```

#### 后台命令（带 `&`）

```
1. ShellTool.execution_timeout() = 24 小时

2. ShellTool.execute_background():
   - timeout_secs = 24 小时（硬编码）
   - 立即返回 ctx.running_in_background()

3. agentic_loop 检测到 switch_to_background_flag
   → 返回 SwitchedToBackground 错误 → 继续下一轮循环

4. 后台任务继续运行（最多 24 小时）
   - 由 ToolContextRegistry 跟踪
   - 完成时写入 trace.background.jsonl
   
结果：后台命令超时 = 24 小时
```

### 10.5 agentic_loop 超时检查

```rust
// tool_execution.rs:276-291
loop {
    // Check timeout
    elapsed += check_interval;  // 每 100ms 增加
    if elapsed >= timeout {     // timeout = tool.execution_timeout()
        tracing::warn!("Tool {} timed out", call.name);
        cancel_flag.store(true, Ordering::SeqCst);
        execute_task.abort();

        // 调用 cancel_callback kill 进程
        if let Some(cb) = &ctx.cancel_callback {
            let pid = *ctx.pid.lock().unwrap();
            if let Some(p) = pid {
                cb(p);  // SIGTERM/SIGKILL
            }
        }

        return Err(ToolError::Timeout(timeout));
    }

    tokio::time::sleep(check_interval).await;
}
```

### 10.6 超时流程图

```
┌─────────────────────────────────────────────────────────┐
│                    ShellTool 超时                        │
├─────────────────────────────────────────────────────────┤
│                                                         │
│  前台命令（无 &）                                        │
│  ┌─────────────────────────────────────────────────────┐│
│  │ params.timeout → Shell 内部超时检查（先触发）        ││
│  │ execution_timeout() → agentic_loop 超时（后触发）   ││
│  │                                                     ││
│  │ 例：timeout=100                                     ││
│  │ Shell: 100s 超时 → ctx.fail()                       ││
│  │ agentic_loop: 24h 超时（不会触发）                  ││
│  └─────────────────────────────────────────────────────┘│
│                                                         │
│  后台命令（带 &）                                        │
│  ┌─────────────────────────────────────────────────────┐│
│  │ 立即返回 running_in_background                      ││
│  │ 后台任务最多运行 24 小时                             ││
│  │ 由 ToolContextRegistry 跟踪                         ││
│  └─────────────────────────────────────────────────────┘│
│                                                         │
└─────────────────────────────────────────────────────────┘
```

### 10.7 问题：ShellTool.execution_timeout() 覆盖不合理

**现状**：ShellTool 覆盖 `execution_timeout()` 返回 24 小时，无论前台/后台。

**问题**：前台命令使用 params.timeout 时，agentic_loop 不知道实际超时值。

**建议**：让 ShellTool 不覆盖 `execution_timeout()`，让 agentic_loop 使用默认 60 秒：
- params.timeout > 60 的前台命令：Shell 内部超时先触发
- params.timeout < 60 的前台命令：agentic_loop 超时先触发（可能需要调整）

或者：前台命令也用 agentic_loop 超时机制，Shell 只负责启动进程和流式输出。

---

## 11. Run 层级超时（Executor）

除了 Tool 超时，还有 Run 级别的总超时：

```rust
// executor.rs:48-49
pub run_timeout: Duration,  // 默认 600 秒（10 分钟）

// executor.rs:61
run_timeout: Duration::from_secs(600),
```

Run 超时使用**活动追踪**（activity-based timeout）：

```rust
// executor.rs:254-268
let timeout_checker = tokio::spawn(async move {
    loop {
        tokio::time::sleep(Duration::from_secs(10)).await;
        let elapsed = last_activity.elapsed();
        if elapsed > timeout {
            tracing::warn!(
                run_id_for_timeout, elapsed
            );
            let _ = timeout_tx.send(());  // 触发超时
        }
    }
});
```

**机制**：每 10 秒检查一次，如果自上次活动（LLM chunk/tool 完成）超过 run_timeout，则触发超时。

---

## 12. 超时配置建议

| 场景 | Tool 超时 | Run 超时 |
|------|-----------|----------|
| 快速查询（ls, cat） | 10-30s | 5 分钟 |
| 普通命令（npm install） | 60-120s | 10 分钟 |
| 长任务（build, test） | 300-600s | 30 分钟 |
| 后台服务（dev server） | 24h | 不限制 |

建议：
1. **不要覆盖 `execution_timeout()`**：让 Tool trait 默认 60s 生效
2. **Shell 内部超时只用于长时间前台任务**：params.timeout 用于覆盖
3. **后台任务用 ToolContextRegistry 跟踪**：不依赖超时机制
```