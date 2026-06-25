# taskApi.md - Task API

## 概述

Task API 提供任务的 CRUD、浏览、删除文件、导出提示词、订阅事件等功能。通过 WebSocket 调用。

---

## API 列表

| API | 类型 | 说明 |
|-----|------|------|
| `tasks.list` | 查询 | 获取任务列表 |
| `tasks.create` | 创建 | 创建新任务 |
| `tasks.get` | 查询 | 获取单个任务 |
| `tasks.update` | 更新 | 更新任务属性（标记状态等）|
| `tasks.browse` | 查询 | 浏览任务文件 |
| `tasks.delete_file` | 删除 | 删除任务目录中的文件/目录 |
| `tasks.export_prompt` | 导出 | 导出 7 层 Prompt（Markdown）|
| `tasks.delete` | 删除 | **尚未实现**（返回 not implemented）|
| `tasks.subscribe` | 订阅 | 订阅任务事件（也是 Run 事件流的入口）|

---

## tasks.list

获取所有任务列表。

### 请求

```json
{ "type": "tasks.list", "payload": {} }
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
        "marked_status": "completed"
      }
    ]
  }
}
```

> `marked_status` 仅在已设置时出现；未设置时**该字段省略**（不是 `null`）。每个 task 对象都带 `total_input_tokens` / `total_output_tokens` 累计统计。

---

## tasks.create

创建新任务。

### 请求（`TasksCreateParams`）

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

| 参数 | 必填 | 说明 |
|------|------|------|
| `title` | 是 | 任务标题 |
| `template_id` | 否 | 模板 ID（从 `templates/{template_id}` 拷贝）|
| `description` | 否 | 任务描述（写入 TASK.md）|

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

> create 返回的 task 对象不含 token 统计。

---

## tasks.get

获取单个任务详情。

### 请求

```json
{ "type": "tasks.get", "payload": { "task_id": "04-17-mytask" } }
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
      "updated_at": "2026-04-17T12:00:00Z",
      "total_input_tokens": 5000,
      "total_output_tokens": 2000
    }
  }
}
```

> 带累计 token 统计；`marked_status` 同 list，未设置时省略。

---

## tasks.update

更新任务属性。

### 请求（`TasksUpdateParams`）

```json
{
  "type": "tasks.update",
  "payload": {
    "task_id": "04-17-mytask",
    "marked_status": "completed"
  }
}
```

| 参数 | 必填 | 说明 |
|------|------|------|
| `task_id` | 是 | 任务 ID |
| `marked_status` | 否 | 标记状态：`"completed"` / `"in_progress"` / `null`（清除）|
| `title` | 否 | 新标题（**预留，当前未实现**）|

### 响应（按更新字段不同）

设置 `marked_status` 时：
```json
{ "task_id": "04-17-mytask", "marked_status": "completed", "marked_at": "2026-04-17T15:00:00Z" }
```

其它字段（如未来 title）：
```json
{ "task_id": "04-17-mytask", "updated": true }
```

---

## tasks.browse

浏览任务文件目录。

### 请求

```json
{ "type": "tasks.browse", "payload": { "task_id": "04-17-mytask", "path": "outputs" } }
```

| 参数 | 必填 | 说明 |
|------|------|------|
| `task_id` | 是 | 任务 ID |
| `path` | 否 | 浏览路径（默认根目录）|

### 响应

```json
{
  "task_id": "04-17-mytask",
  "path": "outputs",
  "folders": [{ "name": "docs", "type": "folder", "path": "outputs/docs" }],
  "files":   [{ "name": "api.md", "type": "file", "path": "outputs/api.md", "ext": "md", "size": 1024, "is_artifact": true }]
}
```

---

## tasks.delete_file

删除任务目录中的文件或目录。

### 请求（`TasksDeleteFileParams`）

```json
{ "type": "tasks.delete_file", "payload": { "task_id": "04-17-mytask", "path": "outputs/old.md" } }
```

| 参数 | 必填 | 说明 |
|------|------|------|
| `task_id` | 是 | 任务 ID |
| `path` | 是 | 相对 task 目录的路径（含 `..` 或 `/` 开头会被拒）|

### 响应

```json
{ "task_id": "04-17-mytask", "path": "outputs/old.md", "deleted": true }
```

> 文件用 `remove_file`，目录用 `remove_dir_all`。删除成功后会推送 `task.history_stats_updated`。

---

## tasks.export_prompt

导出某 agent 视角下的完整 7 层 Prompt（Markdown），供前端预览/复制。内部复用 `build_export_prompt`。

### 请求（`TasksExportPromptParams`）

```json
{
  "type": "tasks.export_prompt",
  "payload": {
    "task_id": "04-17-mytask",
    "agent_id": "小蜗牛",
    "user_input": "请帮我分析",
    "context": { "tab_attention": { "tabs": [] } },
    "history_limit": 20,
    "injection_plan": null
  }
}
```

| 参数 | 必填 | 说明 |
|------|------|------|
| `task_id` | 是 | 任务 ID |
| `agent_id` | 否 | 取该 agent 历史 |
| `user_input` | 否 | 用户输入（Layer 7）|
| `context` | 否 | UI 上下文（selection/expanded_dirs/tab_attention）|
| `history_limit` | 否 | 历史消息上限，默认 20 |
| `injection_plan` | 否 | 注入计划（Layer 4/6 文件加载）|

### 响应

```json
{
  "markdown": "<layer1_identity>...</layer1_identity>\n<context>...</context>\n<layer7_user_request>...</layer7_user_request>",
  "bytes": 12345,
  "token_stats": {
    "history_summary_tokens": 100,
    "recent_history_tokens": 200,
    "task_context_tokens": 300,
    "environment_tokens": 400,
    "working_set_tokens": 500,
    "user_question_tokens": 600,
    "total_tokens": 2100
  }
}
```

> `markdown` 用 `<layerN_...>` XML 标签分段，含 Layer 1 身份、`<context>` 包裹的 Layer 2~6、Layer 7 用户请求。

---

## tasks.delete

> **尚未实现**：handler 当前固定返回错误 `"tasks.delete not implemented yet"`。文档暂保留占位，待实现后补充。

---

## tasks.subscribe

订阅任务事件。**这也是 Run 事件流的订阅入口**（runApi.md 里所有 TraceEvent 都通过它推送）。

### 请求

```json
{ "type": "tasks.subscribe", "payload": { "task_id": "04-17-mytask" } }
```

### 响应（首次订阅）

```json
{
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
        "call_from": "user",
        "depth": 1
      }
    ]
  },
  "message": "Subscribed to task. New agents will automatically forward events."
}
```

### 响应（已订阅）

```json
{ "subscribed": true, "message": "Already subscribed to this task" }
```

### 订阅后收到的事件

- `run.event` —— TraceEvent 事件（payload 为单个 TraceEvent，见 runApi.md 事件流）
- `task.history_stats_updated` —— Token 统计更新，payload `{ task_id, history_summary_tokens, history_messages_tokens, has_summary, recent_messages_count }`
- `file_changed` —— 文件变更通知（前端刷新文件树）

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
  marked_status?: 'completed' | 'in_progress';  // 仅已设置时出现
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

### QueueItem

```typescript
interface QueueItem {
  queue_id: string;
  task_id: string;
  agent_id: string;
  enqueued_at: number;
  prompt_summary: string;
  call_from?: string;   // 调用来源
  depth: number;
}
```

---

## 状态定义

| status | 说明 |
|--------|------|
| `idle` | 空闲 |
| `pending` | 等待中 |
| `in_progress` | 进行中 |
| `running` | 正在运行 |
| `completed` | 已完成 |

---

## 前端调用示例

```typescript
// 列表 / 创建 / 更新 / 浏览 / 删除文件 / 导出提示词 / 订阅
const tasks = await tasksList();
const t = await tasksCreate("分析代码项目");
await tasksUpdate({ task_id: "04-17-mytask", marked_status: "completed" });
const b = await tasksBrowse("04-17-mytask", "outputs");
await tasksDeleteFile("04-17-mytask", "outputs/old.md");
const exp = await tasksExportPrompt({ task_id: "04-17-mytask", agent_id: "小蜗牛", user_input: "..." });
await tasksSubscribe("04-17-mytask");   // 订阅后开始收 run.event 等事件
```
