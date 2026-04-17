# TaskDetail.md - 任务详情页

## 概述

TaskDetail 页面是 ArtifactTrace 的核心工作界面，提供任务执行、文件编辑、Run Feed 等功能。

---

## 页面布局

```
┌───────────────────────────────────────────────────────────────┐
│ TopBar: 返回按钮 + 任务信息 + AgentStatusBar                  │
├────────────┬───────────────────────────┬──────────────────────┤
│            │                           │                      │
│  File Tree │     Detail View           │   Task Channel       │
│  (240px)   │     (可调整 70%)          │   (可调整 30%)       │
│            │                           │                      │
│            │  - Run 详情               │  - Run Feed          │
│            │  - 文件预览/编辑          │  - 输入框            │
│            │                           │  - Agent 聊天        │
│            │                           │                      │
└────────────┴───────────────────────────┴──────────────────────┤
│ ArtifactTraceDrawer (抽屉，点击产物时显示)                    │
└───────────────────────────────────────────────────────────────┘
```

### 三列布局

| 列 | 组件 | 宽度 | 功能 |
|----|------|------|------|
| 左列 | TaskBrowseTree | 固定 240px | 任务文件树 |
| 中列 | TaskDetailView | 可调整 (70%) | Run 详情/文件编辑 |
| 右列 | TaskChannel | 可调整 (30%) | Run Feed + 输入框 |

---

## 组件结构

### TaskHeader

顶部信息栏，包含：

- **返回按钮**：返回任务列表页
- **任务信息**：标题、ID、状态
- **AgentStatusBar**：显示活跃的 Agent 及队列状态

```typescript
function TaskHeader({ task, isRunning, activeAgentCount, onBack, agentStatusBar, t }) {
  // 显示任务状态（idle/in-progress/completed/running）
  // 显示活跃 Agent 数量
  // 右侧放置 AgentStatusBar
}
```

### TaskBrowseTree

文件树组件，功能：

- 显示任务目录结构
- 标记 Artifact 文件（特殊图标）
- 支持右键菜单（标记/取消 Artifact、查看 Trace）
- 双击打开文件编辑器

### TaskDetailView

详情视图，根据选中内容显示：

- **Run 详情**：`RunProcessViewer`，显示单个 Run 的执行过程
- **文件编辑**：`EditorArea`，代码编辑器

### TaskChannel

右侧面板，支持四种模式：

| mode | 显示内容 |
|------|----------|
| `overview` | Run Feed（执行记录列表） |
| `workspace` | WorkspaceChatView（工作群消息） |
| `agent` | AgentChatPanel（单个 Agent 聊天） |
| `run_detail` | RunProcessViewer（Run 详情） |

```typescript
export type TaskChannelMode = 'overview' | 'workspace' | 'agent' | 'run_detail';
```

---

## Zustand Store

### useTaskChannelStore

管理任务执行状态：

```typescript
// 获取任务状态
const taskState = useTaskChannelStore((state) => state.taskStates[taskId]);

// 任务状态结构
interface TaskRunsState {
  runs: Record<string, RunState>;
  runIds: string[];
  runningRunIds: string[];
  feedCards: RunFeedCard[];
  feedCardsLoaded: boolean;
  historyLoaded: boolean;
  pendingQueue: QueueItem[];
  totalInputTokens: number;
  totalOutputTokens: number;
}
```

### useFolderStatusStore

管理文件树状态：

```typescript
const {
  selectedFilePath,    // 当前选中的文件路径
  setSelectedTaskId,   // 设置当前任务 ID
  setSelectedFilePath, // 设置选中文件
  setArtifactPaths,    // 设置 Artifact 路径列表
  isArtifact,          // 检查文件是否为 Artifact
} = useFolderStatusStore();
```

### useEditorStore

管理编辑器状态：

```typescript
const {
  initTask,      // 初始化任务编辑器
  clearTask,     // 清理任务编辑器
  tabs,          // 打开的标签页
  activeTabId,   // 当前活动标签页
  reloadTab,     // 重新加载标签页内容
} = useEditorStore();
```

---

## WebSocket 事件处理

### handleRunEvent

处理来自后端的事件：

```typescript
function handleRunEvent(msg: WsMessage) {
  // 1. history.compacted - 历史压缩完成
  // 2. task.history_stats_updated - Token 统计更新
  // 3. file_changed - 文件变更通知
  // 4. run.event - TraceEvent 处理
}
```

### file_changed 事件

文件变更时：

1. 刷新文件树
2. 检查变更文件是否在编辑器中打开
3. 保存滚动位置
4. 重新加载文件内容

---

## Run Feed

### RunFeedCard

每个 Run 显示为卡片：

- Agent 信息（头像、名称）
- 状态指示器（运行中/完成/失败）
- Token 使用统计
- 停止/删除按钮

### Feed Card 状态

| status | 说明 |
|--------|------|
| `running` | 正在执行 |
| `completed` | 已完成 |
| `failed` | 失败 |
| `pending` | 等待执行 |

---

## 输入框

### TargetedInputBox

底部输入框，支持：

- 选择目标 Agent
- 选择目标文件路径
- 发送文本消息
- 提交执行请求

### RunStartContext

发送 runs.start 时携带的上下文：

```typescript
const context: RunStartContext = {
  focused_file: selectedFilePath,
  selection: currentSelection,
  tab_attention: {
    tabs: tabAttentionStore.getTabs()
  }
};
```

---

## Artifact Trace

### ArtifactTraceDrawer

点击 Artifact 文件时弹出：

- 显示文件产生者（produced_by）
- 显示文件使用者（used_by）
- 关系图可视化

---

## URL 路由

- 路径：`/tasks/:taskId`
- taskId 从 `useParams()` 获取

---

## 状态流转

```
loading → loaded → (running/completed)
         ↓
         error → 显示错误 + 重试按钮
```

---

## 注意事项

1. **滚动位置保存**：文件变更时保存编辑器滚动位置
2. **WebSocket 连接**：页面初始化时连接 WebSocket
3. **订阅事件**：进入页面时订阅任务事件
4. **清理状态**：离开页面时清理编辑器和订阅