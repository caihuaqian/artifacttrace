# taskApi.md - Task API

## 概述

Task API 提供任务的 CRUD、浏览、订阅等功能。通过 WebSocket 调用。

---

## API 列表

| API | 类型 | 说明 |
|-----|------|------|
| `tasks.list` | 查询 | 获取任务列表 |
| `tasks.create` | 创建 | 创建新任务 |
| `tasks.get` | 查询 | 获取单个任务 |
| `tasks.update` | 更新 | 更新任务属性 |
| `tasks.browse` | 查询 | 浏览任务文件 |
| `tasks.subscribe` | 订阅 | 订阅任务事件 |

---

## tasks.list

获取所有任务列表。

### 请求

```json
{
  "type": "tasks.list",
  "payload": {}
}
```

### 响应

```json
{
  "type": "tasks.list",
  "payload": {
    "tasks": [
      {
        "id": "04-17-mytask",
        "title": "分析代码项目",
        "status": "in_progress",
        "created_at": "2026-04-17T10:00:00Z",
        "updated_at": "2026-04-17T12:00:00Z",
        "total_input_tokens": 5000,
        "total_output_tokens": 2000,
        "marked_status": null
      }
    ]
  }
}
```

---

## tasks.create

创建新任务。

### 请求

```json
{
  "type": "tasks.create",
  "payload": {
    "title": "新任务标题",
    "template_id": "template-001",
    "description": "任务描述"
  }
}
```

### 参数说明

| 参数 | 必填 | 说明 |
|------|------|------|
| `title` | 是 | 任务标题 |
| `template_id` | 否 | Task 模板 ID |
| `description` | 否 | 任务描述 |

### 响应

```json
{
  "type": "tasks.create",
  "payload": {
    "task": {
      "id": "04-17-newtask",
      "title": "新任务标题",
      "status": "pending",
      "created_at": "2026-04-17T14:00:00Z",
      "updated_at": "2026-04-17T14:00:00Z"
    }
  }
}
```

---

## tasks.get

获取单个任务详情。

### 请求

```json
{
  "type": "tasks.get",
  "payload": {
    "task_id": "04-17-mytask"
  }
}
```

### 响应

```json
{
  "type": "tasks.get",
  "payload": {
    "task": {
      "id": "04-17-mytask",
      "title": "分析代码项目",
      "status": "in_progress",
      "created_at": "2026-04-17T10:00:00Z",
      "updated_at": "2026-04-17T12:00:00Z"
    }
  }
}
```

---

## tasks.update

更新任务属性。

### 请求

```json
{
  "type": "tasks.update",
  "payload": {
    "task_id": "04-17-mytask",
    "marked_status": "completed",
    "title": "新标题"
  }
}
```

### 参数说明

| 参数 | 必填 | 说明 |
|------|------|------|
| `task_id` | 是 | 任务 ID |
| `marked_status` | 否 | 标记状态（completed/in_progress/null） |
| `title` | 否 | 新标题 |

### 响应

```json
{
  "type": "tasks.update",
  "payload": {
    "task_id": "04-17-mytask",
    "marked_status": "completed",
    "marked_at": "2026-04-17T15:00:00Z",
    "updated": true
  }
}
```

---

## tasks.browse

浏览任务文件目录。

### 请求

```json
{
  "type": "tasks.browse",
  "payload": {
    "task_id": "04-17-mytask",
    "path": "outputs"
  }
}
```

### 参数说明

| 参数 | 必填 | 说明 |
|------|------|------|
| `task_id` | 是 | 任务 ID |
| `path` | 否 | 浏览路径（默认根目录） |

### 响应

```json
{
  "type": "tasks.browse",
  "payload": {
    "task_id": "04-17-mytask",
    "path": "outputs",
    "folders": [
      { "name": "docs", "type": "folder", "path": "outputs/docs" }
    ],
    "files": [
      { "name": "api.md", "type": "file", "path": "outputs/api.md", "ext": "md", "size": 1024, "is_artifact": true }
    ]
  }
}
```

---

## tasks.subscribe

订阅任务事件。

### 请求

```json
{
  "type": "tasks.subscribe",
  "payload": {
    "task_id": "04-17-mytask"
  }
}
```

### 响应

```json
{
  "type": "tasks.subscribe",
  "payload": {
    "subscribed": true,
    "running_count": 2,
    "history_count": 10,
    "queue_count": 5,
    "agent_queues": {
      "小蜗牛": [
        {
          "queue_id": "queue_001",
          "task_id": "04-17-mytask",
          "agent_id": "小蜗牛",
          "enqueued_at": 1234567890,
          "prompt_summary": "分析代码...",
          "depth": 1
        }
      ]
    }
  }
}
```

### 参数说明

订阅成功后，客户端会收到以下事件：

- `run.event` - TraceEvent 事件
- `task.history_stats_updated` - Token 统计更新
- `file_changed` - 文件变更通知

---

## 数据结构

### Task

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

### BrowseItem

```typescript
interface BrowseItem {
  name: string;
  type: 'folder' | 'file';
  path: string;
  ext?: string;
  size?: number;
  is_artifact?: boolean;
}
```

### BrowseResult

```typescript
interface BrowseResult {
  task_id: string;
  path: string | null;
  folders: BrowseItem[];
  files: BrowseItem[];
}
```

---

## 状态定义

| status | 说明 |
|--------|------|
| `idle` | 空闲状态 |
| `pending` | 等待中 |
| `in_progress` | 进行中 |
| `running` | 正在运行 |
| `completed` | 已完成 |

---

## 前端调用示例

```typescript
// 获取任务列表
const tasks = await tasksList();

// 创建任务
const newTask = await tasksCreate("分析代码项目");

// 更新任务状态
await tasksUpdate({ task_id: "04-17-mytask", marked_status: "completed" });

// 浏览文件
const result = await tasksBrowse("04-17-mytask", "outputs");

// 订阅事件
await tasksSubscribe("04-17-mytask");
```