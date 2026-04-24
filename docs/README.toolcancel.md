# tools.cancel 接口设计文档

## 概述

`tools.cancel` 是统一的工具取消接口，自动根据工具状态判断取消方式：

| 工具状态 | 取消方式 | 事件发送 | 事件位置 |
|----------|----------|----------|----------|
| 前台（is_async=false） | cancel_foreground | ❌ 无（agentic_loop 发） | trace.jsonl |
| 后台（is_async=true） | cancel_async | ✅ 立即发送 | trace.background.jsonl |

---

## 调用路径

```
前端 WebSocket → tools.cancel
    ↓
tools.rs:handle_tools_cancel()
    ↓
registry.is_async(id) → 检查工具状态
    ↓
┌─────────────────────────────────────────────────────┐
│                     根据状态分支                      │
├──────────────────────────┬──────────────────────────┤
│  is_async = false        │  is_async = true         │
│  （前台工具）             │  （后台工具）             │
├──────────────────────────┼──────────────────────────┤
│  cancel_foreground()     │  cancel_async()          │
│  cancel_without_event()  │  cancel()                │
│                          │                          │
│  ✓ status = Cancelled    │  ✓ status = Cancelled    │
│  ✓ cancel_flag = true    │  ✓ cancel_flag = true    │
│  ✓ kill 进程             │  ✓ kill 进程             │
│  ❌ 不发送事件           │  ✓ 发送 Cancelled 事件   │
│                          │                          │
│  [agentic_loop 发事件]   │  [写入 trace.background] │
│  trace.jsonl             │                          │
└──────────────────────────┴──────────────────────────┘
```

---

## 关键代码

### API Handler (tools.rs)

```rust
async fn handle_tools_cancel(msg: &ClientMessage, ...) -> ServerMessage {
    // 查找 tool_context_id
    let tc_id = find_tool_context_id(msg);

    // 检查 is_async 状态
    let is_async = registry.is_async(&tc_id);

    match is_async {
        Some(true) => {
            // 后台工具：发送事件
            registry.cancel_async(&tc_id)?;
            emit_tool_context_cancelled();
        }
        Some(false) => {
            // 前台工具：不发送事件
            registry.cancel_foreground(&tc_id)?;
        }
        None => error("Tool not found")
    }
}
```

### Registry 方法 (tool_context_registry.rs)

```rust
/// 后台工具取消 - 发送事件
pub fn cancel_async(&self, id: &str) -> Result<bool, String> {
    let ctx = self.get(id)?;
    if !ctx.switch_to_background_flag.load(Ordering::SeqCst) {
        return Err("Tool is not in async mode");
    }
    ctx.cancel();  // 发送事件
    Ok(true)
}

/// 前台工具取消 - 不发送事件
pub fn cancel_foreground(&self, id: &str) -> Result<bool, String> {
    let ctx = self.get(id)?;
    if ctx.switch_to_background_flag.load(Ordering::SeqCst) {
        return Err("Tool is in async mode");
    }
    ctx.cancel_without_event();  // 不发送事件
    Ok(true)
}
```

### ToolContext 实现 (tool_context.rs)

```rust
/// 发送事件的取消（后台工具）
pub fn cancel(&self) {
    self.cancel_internal(true);
}

/// 不发送事件的取消（前台工具）
pub fn cancel_without_event(&self) {
    self.cancel_internal(false);
}

fn cancel_internal(&self, emit_event: bool) {
    // 1. 设置 status = Cancelled
    // 2. 设置 cancel_flag = true
    // 3. 调用 cancel_callback(pid) → kill 进程
    // 4. 仅当 emit_event=true 时发送事件
}
```

---

## 事件发送

| 工具类型 | trace.jsonl | trace.background.jsonl |
|----------|-------------|------------------------|
| 前台工具 | `tool_call_failed`（agentic_loop） | ❌ 无 |
| 后台工具 | ❌ 无 | `tool_context_cancelled`（API） |

---

## 响应格式

### 前台工具

```json
{
  "cancelled": true,
  "tool_context_id": "xxx",
  "is_async": false,
  "message": "Foreground tool cancelled. agentic_loop will emit event."
}
```

### 后台工具

```json
{
  "cancelled": true,
  "tool_context_id": "xxx",
  "is_async": true,
  "message": "Background tool cancelled. Event emitted."
}
```

---

## 设计优势

1. **统一接口**: 前端只需调用 `tools.cancel`，后端自动处理差异
2. **立即取消**: 所有取消操作立即执行 kill 进程，无延迟
3. **事件归属清晰**: 前台由 agentic_loop 管理，后台由 API 发送
4. **状态安全**: 自动检查工具状态，确保正确的事件发送路径

---

## 源码文件汇总

| 文件 | 作用 |
|------|------|
| `crates/api/src/ws/methods/tools.rs` | API handler，状态判断和取消逻辑 |
| `crates/api/src/ws/message/constants.rs` | 消息类型常量 |
| `crates/executor/src/tool_context_registry.rs` | Registry 取消方法 |
| `crates/executor/src/tool_context.rs` | ToolContext.cancel() 实现 |
| `crates/executor/src/agentic_loop/tool_execution.rs` | polling 检测和事件发送 |
| `crates/core/src/trace_event/factories/output.rs` | 事件工厂方法 |
| `frontend/src/components/BackgroundToolTab.tsx` | 前端取消按钮 |