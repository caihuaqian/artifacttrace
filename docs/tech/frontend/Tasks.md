# Tasks.md - 任务列表页

## 概述

Tasks 页面显示所有任务的卡片列表，支持搜索、筛选、分页和创建新任务。

---

## 页面布局

```
┌───────────────────────────────────────────────────────────────┐
│ TopBar: 任务统计 + 刷新 + 筛选下拉 + 创建按钮                 │
├───────────────────────────────────────────────────────────────┤
│ SearchBox: 搜索框                                             │
├───────────────────────────────────────────────────────────────┤
│                                                               │
│  Task Cards Grid (auto-fill, minmax(280px, 1fr))             │
│                                                               │
│  ┌───────────┐  ┌───────────┐  ┌───────────┐  ┌───────────┐ │
│  │ TaskCard  │  │ TaskCard  │  │ TaskCard  │  │ TaskCard  │ │
│  │           │  │           │  │           │  │           │ │
│  │ 状态/Token│  │ 状态/Token│  │ 状态/Token│  │ 状态/Token│ │
│  └───────────┘  └───────────┘  └───────────┘  └───────────┘ │
│                                                               │
├───────────────────────────────────────────────────────────────┤
│ Pagination: < 1/10 >                                          │
└───────────────────────────────────────────────────────────────┘
│ NewTaskModal (创建任务时显示)                                 │
└───────────────────────────────────────────────────────────────┘
```

---

## Task Card 组件

### TaskCard 结构

```typescript
function TaskCard({ task, runningAgents, onClick, onMarkStatus, t }) {
  // 显示：
  // - FolderIcon + 任务标题 + ID
  // - 状态指示器（idle/in-progress/completed/running）
  // - Token 使用统计（↑input ↓output）
  // - 运行中的 Agent 数量
  // - 归档按钮（marked_status）
}
```

### 状态颜色映射

| status | 颜色 |
|--------|------|
| `idle` | text-tertiary |
| `in-progress` | system-orange |
| `completed` | system-green |
| `pending` | text-tertiary |
| `running` | system-blue |

### Token 显示

```typescript
// 格式化 Token 数量
function formatToken(n: number): string {
  if (n >= 1000000) return (n / 1000000).toFixed(1) + 'm';
  if (n >= 1000) return (n / 1000).toFixed(1) + 'k';
  return n.toString();
}

// 显示格式: ↑1.2k ↓800
function formatTokenUsage(input, output): string {
  return `↑${formatToken(input)} ↓${formatToken(output)}`;
}
```

---

## 筛选功能

### FilterType

```typescript
type FilterType = 'all' | 'in_progress' | 'completed';
```

### URL Hash 同步

筛选状态通过 URL hash 保存：

- `#filter=all` - 显示全部任务
- `#filter=completed` - 显示已归档任务
- 无 hash 或 `#filter=in_progress` - 显示进行中任务（默认）

```typescript
function parseFilterFromHash(): FilterType {
  const hash = window.location.hash.slice(1);
  if (hash === 'filter=all') return 'all';
  if (hash === 'filter=completed') return 'completed';
  return 'in_progress'; // 默认
}
```

---

## 分页机制

### 动态 pageSize

根据容器高度和宽度计算每页卡片数量：

```typescript
function calculatePageSize(totalHeight, containerWidth) {
  const topBarHeight = 130;
  const paginationHeight = 56;
  const cardHeight = 140;
  const cardWidthPlusGap = 280 + 16;

  const availableHeight = totalHeight - topBarHeight - paginationHeight;
  const rows = Math.floor(availableHeight / cardHeight);
  const columns = Math.max(1, Math.floor(containerWidth / cardWidthPlusGap));

  return Math.max(columns, Math.min(columns * 10, rows * columns));
}
```

### ResizeObserver

监听容器大小变化，动态调整 pageSize：

```typescript
useEffect(() => {
  const resizeObserver = new ResizeObserver(() => {
    updatePageSize();
  });
  resizeObserver.observe(container);
  return () => resizeObserver.disconnect();
}, []);
```

---

## 任务操作

### 创建任务

点击创建按钮打开 NewTaskModal：

```typescript
async function handleCreateTaskSubmit(title, templateId?, description?) {
  const newTask = await tasksCreate(title, templateId, description);
  setTasks(prev => [newTask, ...prev]);
  navigate(`/tasks/${newTask.id}`); // 直接跳转到详情页
}
```

### 标记状态

点击归档按钮更新 marked_status：

```typescript
async function handleMarkStatus(taskId, status) {
  // 乐观更新
  setTasks(prev => prev.map(t =>
    t.id === taskId ? { ...t, marked_status: status } : t
  ));

  await tasksUpdate({ task_id: taskId, marked_status: status });
}
```

---

## WebSocket 连接

### 初始化流程

```typescript
async function initWs() {
  await connectWs();
  setConnecting(false);
  loadTasks();
  loadAgents();
}
```

### 获取运行状态

通过 useTaskChannelStore 获取：

```typescript
const { isRunning, getActiveAgentCount } = useTaskChannelStore();

const runningTasks = tasks.filter(t => isRunning(t.id));
```

---

## 数据结构

### Task 接口

```typescript
interface Task {
  id: string;
  title: string;
  status: string;
  created_at: string;
  updated_at: string;
  total_input_tokens?: number;
  total_output_tokens?: number;
  marked_status?: 'completed' | 'in_progress';
}
```

---

## 搜索功能

实时搜索，匹配任务 ID 或标题：

```typescript
const filteredTasks = useMemo(() => {
  let result = tasks;

  // 按 marked_status 筛选
  if (filter === 'completed') {
    result = result.filter(t => t.marked_status === 'completed');
  } else if (filter === 'in_progress') {
    result = result.filter(t => t.marked_status !== 'completed');
  }

  // 搜索过滤
  if (searchQuery.trim()) {
    const query = searchQuery.toLowerCase();
    result = result.filter(task =>
      task.id.toLowerCase().includes(query) ||
      (task.title && task.title.toLowerCase().includes(query))
    );
  }

  return result;
}, [tasks, searchQuery, filter]);
```

---

## 组件依赖

| 组件 | 来源 |
|------|------|
| NewTaskModal | `../components/NewTaskModal` |
| FolderIcon | `../components/Icons` |
| taskChannelStore | `../store/taskChannelStore` |

---

## 状态流转

```
connecting → loaded → 显示任务列表
            ↓
            error → 显示错误 + 重试按钮
```

---

## 注意事项

1. **乐观更新**：标记状态时先更新本地状态，失败后回滚
2. **动态分页**：pageSize 根据窗口大小动态计算
3. **URL 同步**：筛选状态通过 URL hash 保存
4. **WebSocket 必需**：页面依赖 WebSocket 获取运行状态