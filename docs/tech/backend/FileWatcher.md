# FileWatcher.md - 文件变更监听机制

## 概述

FileWatcher 是 ArtifactTrace 的文件系统监听模块，负责实时检测文件变更并推送 `file_changed` 事件到前端。

---

## 监听范围

| 目录/文件 | 监听方式 | 说明 |
|----------|----------|------|
| `tasks/` | 递归 | 监听所有 Task 文件（排除 `.at/`） |
| `agents/{agentId}/agent.json` | 单文件 | Agent 配置文件 |
| `agents/{agentId}/AGENTS.md` | 单文件 | Agent 提示模板 |
| `agents/{agentId}/TOOLS.md` | 单文件 | 工具定义文件 |
| `templates/tasks/` | 递归 | Template 配置目录 |
| `skills/` | 递归 | Skills 目录 |
| `.at/settings.json` | 单文件 | 全局设置 |

### 排除目录

以下目录不监听：
- `.at/` 目录（包含 run 数据、trace.jsonl）
- `agents/{agentId}/run/` 目录（Agent 执行历史）

---

## 事件类型

```rust
pub enum FileChangeType {
    Created,    // 文件/目录创建
    Modified,   // 文件内容修改
    Deleted,    // 文件/目录删除
    Renamed,    // 文件重命名（源和目标）
}
```

### 事件分类

```rust
pub enum FileChangeCategory {
    TaskFile,         // Task 文件变更（需刷新文件树）
    AgentConfig,      // Agent 配置变更（需重新加载）
    TaskMd,           // TASK.md 变更
    TemplateConfig,   // Template 配置变更
    SkillConfig,      // Skill 配置变更
    SettingsConfig,   // Settings 配置变更
}
```

---

## FileChangeEvent 结构

```rust
pub struct FileChangeEvent {
    pub path: String,           // 相对路径（如 "src/main.ts"）
    pub task_id: String,        // Task ID（仅 TaskFile 类型）
    pub change_type: FileChangeType,
    pub timestamp: i64,         // 时间戳（毫秒）
    pub category: FileChangeCategory,
}
```

---

## 前端 file_changed TraceEvent

FileWatcher 检测到变更后，发送 `file_changed` TraceEvent：

```json
{
  "event_type": "file_changed",
  "timestamp": 1716200000000,
  "task_id": "04-17-mytask",
  "content": "{\"path\":\"src/output.ts\",\"change_type\":\"created\",\"category\":\"TaskFile\",\"task_id\":\"04-17-mytask\"}"
}
```

---

## 前端处理

### 1. 触发文件树刷新

```typescript
// TaskDetail.tsx 中处理 file_changed
const handleTraceEvent = (event: TraceEvent) => {
  if (event.event_type === 'file_changed') {
    // 解析 content
    const fileChange = JSON.parse(event.content || '{}');
    
    // 更新 refreshKey，触发 TaskBrowseTree 刷新
    setFileTreeRefreshKey(prev => prev + 1);
    
    // 如果当前正在编辑该文件，显示外部修改提示
    if (selectedFilePath === fileChange.path) {
      editorStore.markExternallyModified(fileChange.path);
    }
  }
};
```

### 2. TaskBrowseTree 刷新机制

```typescript
// TaskBrowseTree.tsx
useEffect(() => {
  if (refreshKey !== undefined && refreshKey > 0) {
    // 重置 rootNode，触发重新加载
    setRootNode({
      name: '',
      path: '',
      type: 'folder',
      loaded: false,
      expanded: true,
      children: [],
      loading: false,
    });
  }
}, [refreshKey]);
```

---

## 后端实现

### FileWatcher 结构

```rust
pub struct FileWatcher {
    watcher: notify::RecommendedWatcher,  // notify 库 watcher
    event_tx: mpsc::Sender<FileChangeEvent>,  // 事件发送通道
    state: FileWatcherState,
    workspace_root: PathBuf,
    watched_paths: Vec<PathBuf>,
}
```

### 启动流程

```rust
pub fn start_file_watcher(workspace_root: PathBuf) -> Result<mpsc::Receiver<FileChangeEvent>, notify::Error> {
    // 创建事件通道
    let (event_tx, event_rx) = mpsc::channel(256);
    
    // 创建 watcher
    let mut watcher = FileWatcher::new(workspace_root.clone(), event_tx)?;
    
    // 启动监听
    watcher.start()?;
    
    // 更新全局状态
    set_file_watcher_state(FileWatcherState::Active);
    
    // 保持 watcher 存活
    tokio::spawn(async move {
        let _watcher = watcher;
        std::future::pending::<()>().await;
    });
    
    Ok(event_rx)
}
```

### 事件分发

```rust
// file_watcher/dispatcher.rs
pub async fn dispatch_file_changes(
    mut event_rx: mpsc::Receiver<FileChangeEvent>,
    registry: Arc<RunRegistry>,
) {
    while let Some(event) = event_rx.recv().await {
        tracing::info!("[FileWatcher] Dispatching: category={}, path={}", event.category, event.path);
        
        // 发送 file_changed TraceEvent
        let trace_event = TraceEvent::file_changed(
            &event.task_id,
            &serde_json::to_string(&event).unwrap_or_default()
        );
        
        // 发布到所有订阅的客户端
        if !event.task_id.is_empty() {
            registry.publish_file_changed(&event.task_id, trace_event).await;
        }
    }
}
```

---

## 使用 notify 库

ArtifactTrace 使用 `notify` crate 进行文件监听：

```rust
use notify::{recommended_watcher, RecursiveMode, Watcher, Event};

let watcher = recommended_watcher(move |res: Result<Event, notify::Error>| {
    if let Ok(event) = res {
        // 处理事件...
    }
})?;

// 监听目录
watcher.watch(&tasks_path, RecursiveMode::Recursive)?;
```

---

## 注意事项

1. **延迟检测**：某些编辑器（如 vim）使用临时文件写入，可能触发多个事件
2. **批量写入**：大量文件变更会产生大量事件，前端需防抖处理
3. **排除 `.at/`**：避免监听 Run 数据目录，减少不必要的事件
4. **事件合并**：短时间内多个事件可合并处理

---

## 与 TraceEvent 的关系

根据 `should_persist()` 规则，以下事件类型**不会写入** `trace.jsonl`：

| 事件类型 | 说明 | 用途 |
|---------|------|------|
| `file_changed` | 文件变更通知 | 实时推送到前端刷新 UI |
| `model_call_chunk` | LLM 流式内容 | 运行时展示，完整内容在 `model_call_completed` 中持久化 |
| `tool_call_chunk` | 工具调用流式参数 | 运行时展示，最终结果在 `tool_call_completed` 中持久化 |
| `run_queued` / `run_dequeued` | Run 入队/出队通知 | 队列状态变化 |

### 关键区别

- **file_changed** — **不记录到 trace.jsonl**，仅通过 WebSocket 实时推送给前端
- **其他文件操作** — 通过 ToolCall 的 `side_effects` 持久化到 trace.jsonl：
  - `write_file` → `side_effects: [{ effect_type: "file_created" }]`
  - `apply_patch` → `side_effects: [{ effect_type: "file_modified" }]`
  - `delete_file` → `side_effects: [{ effect_type: "file_deleted" }]`

### 为何 file_changed 不持久化？

1. **非 Agent 行为** — 文件可能由外部编辑器修改，不是 Agent 执行的结果
2. **实时性优先** — 仅需通知前端刷新 UI，无需历史追溯
3. **避免冗余** — 真正的文件变更已通过 tool_call 记录的 side_effects 沉淀