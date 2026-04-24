# ToolContext 重构

## Context

当前 RunnerContext 混合多个粒度状态，导致：
1. cancel_flag 无法正确传递给 tool streaming
2. Background 模式 cancel 后进程仍运行
3. streaming 输出绕多层回调
4. PID 需要在多处传递

## 目标

- **ToolContext**: 统一的 tool 执行上下文
- Foreground 执行 → 创建 ToolContext，执行完丢弃
- Background 执行 → 创建 ToolContext，放入 Registry 长期保存

## 核心架构

```rust
pub struct ToolContext {
    // 执行状态
    pub id: String,
    pub tool_name: String,
    pub cancel_flag: Arc<AtomicBool>,
    pub cancel_callback: Option<Arc<dyn Fn(u32) + Send + Sync>>,
    pub pid: Option<u32>,
    pub output_buffer: Mutex<String>,
    pub status: ToolContextStatus,
    
    // Run 信息（tool 执行需要）
    pub run_id: String,
    pub agent_id: String,
    pub task_id: Option<String>,
    pub workspace_root: PathBuf,
    pub task_dir: Option<PathBuf>,
    
    // 事件发送
    pub event_callback: Option<Arc<dyn Fn(&str, &str) + Send + Sync>>,
}

pub enum ToolContextStatus {
    Running,
    Completed,
    Failed,
    Cancelled,
}

impl ToolContext {
    pub fn emit_output(&self, stream: &str, data: &str) { ... }
    pub fn on_complete(&self, result: Result<ToolOutput, ToolError>) { ... }
    pub fn is_cancelled(&self) -> bool { ... }
    pub fn update_pid(&self, pid: u32) { ... }
    pub fn cancel(&self) { ... }
    pub fn resolve_path(&self, path: &str) -> PathBuf { ... }
}
```

```
┌─────────────────────────────────────────────────────────────┐
│                      ToolContext                             │
│                                                              │
│  - 执行状态: cancel_flag, cancel_callback, pid, output...    │
│  - Run 信息: run_id, agent_id, workspace_root...             │
│  - 事件: event_callback                                      │
│                                                              │
│  方法: emit_output(), on_complete(), cancel()...             │
└─────────────────────────────────────────────────────────────┘
         ↑
         │
┌─────────────────────────────────────────────────────────────┐
│                      Tool.execute(ctx: &ToolContext)         │
└─────────────────────────────────────────────────────────────┘
```

## Tool Trait

```rust
pub trait Tool: Send + Sync {
    fn name(&self) -> &str;
    fn description(&self) -> &str;
    fn parameters_schema(&self) -> Value;
    
    fn cancel_callback(&self) -> Option<Arc<dyn Fn(u32) + Send + Sync>> { None }
    
    async fn execute(&self, params: Value, ctx: &ToolContext);
    
    fn execution_timeout(&self) -> Duration { Duration::from_secs(60) }
}
```

## ToolContextRegistry

```rust
pub struct ToolContextRegistry {
    contexts: RwLock<HashMap<String, Arc<ToolContext>>>,
}

impl ToolContextRegistry {
    pub fn register(&self, ctx: ToolContext) -> Arc<ToolContext>;
    pub fn get(&self, id: &str) -> Option<Arc<ToolContext>>;
    pub fn cancel(&self, id: &str);
    pub fn list_running(&self) -> Vec<ToolContextInfo>;
}
```

## ShellTool 示例

```rust
impl Tool for ShellTool {
    fn cancel_callback(&self) -> Option<Arc<dyn Fn(u32) + Send + Sync>> {
        Some(Arc::new(|pid: u32| {
            #[cfg(unix)]
            {
                // 1. SIGTERM
                kill("-TERM", format!("-{}", pid));
                
                // 2. 等 3 秒
                sleep(Duration::from_secs(3));
                
                // 3. SIGKILL（如果还活着）
                if is_process_alive(pid) {
                    kill("-KILL", format!("-{}", pid));
                }
            }
        }))
    }
    
    async fn execute(&self, params: Value, ctx: &ToolContext) {
        let child = spawn_command(...);
        
        ctx.update_pid(child.id());
        
        // streaming
        loop {
            if ctx.is_cancelled() { break; }
            ctx.emit_output("stdout", data);
        }
        
        // 完成
        ctx.on_complete(Ok(output));
    }
}
```

## 执行流程

```
tool_execution.rs:
  
  1. 创建 ToolContext（复制 run_id, workspace_root 等）
  2. 注册 cancel_callback（从 Tool 获取）
  3. tool.execute(params, &ctx)
  4. Background 模式 → ctx.register_to_registry()
     Foreground 模式 → 执行完丢弃
```

---

## Phase 1: 重命名 + 创建 ToolContext

1. `background_tool.rs` → `tool_context.rs`
2. `BackgroundTool` → `ToolContext`
3. `BackgroundToolStatus` → `ToolContextStatus`
4. `BackgroundToolRegistry` → `ToolContextRegistry`
5. 增加 Run 信息字段

---

## Phase 2: 修改 Tool Trait

1. `execute(ctx: &ToolContext)`
2. 增加 `cancel_callback() -> Option<Arc<dyn Fn(u32)>>`

---

## Phase 3: 修改 13 个 Tool 实现

1. ShellTool: 实现 cancel_callback + streaming + on_complete
2. 其他 12 个: 参数改为 `&ToolContext`，调用 `ctx.on_complete()`

---

## Phase 4: 修改 tool_execution.rs

1. 创建 ToolContext
2. 注册 cancel_callback
3. 调用 tool.execute

---

## Phase 5: 清理

1. 删除 running_tool_registry.rs
2. 删除 context_legacy.rs
3. 删除 StepContext（不再需要）
4. 更新 imports

---

## 验证

- [ ] cargo build
- [ ] shell streaming 正常
- [ ] Background cancel kill 进程
- [ ] Foreground cancel 正常
- [ ] tools.list_running 返回正确信息