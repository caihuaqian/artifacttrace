# artifactApi.md - Artifact API

## 概述

Artifact API 提供 Artifact 的标记、列表、搜索、Trace 等功能。通过 WebSocket 调用。

---

## API 列表

### Task-level API

| API | 说明 |
|-----|------|
| `artifacts.list` | 获取任务的 Artifact 列表 |
| `artifacts.mark` | 标记文件为 Artifact |
| `artifacts.unmark` | 取消 Artifact 标记 |

### Global API

| API | 说明 |
|-----|------|
| `artifacts.global_list` | 全局 Artifact 列表 |
| `artifacts.search` | 搜索 Artifact |
| `artifacts.get` | 获取单个 Artifact |
| `artifacts.trace` | 获取 Artifact Trace |
| `artifacts.filters` | 获取筛选选项 |
| `artifacts.reindex` | 重建索引 |
| `artifacts.init_index` | 初始化索引 |
| `artifacts.index_status` | 获取索引状态 |

---

## artifacts.list

获取任务的 Artifact 路径列表。

### 请求

```json
{
  "type": "artifacts.list",
  "payload": {
    "task_id": "04-17-mytask"
  }
}
```

### 响应

```json
{
  "type": "artifacts.list",
  "payload": {
    "artifacts": [
      "outputs/api.md",
      "outputs/analysis.json"
    ]
  }
}
```

---

## artifacts.mark

标记文件为 Artifact。

### 请求

```json
{
  "type": "artifacts.mark",
  "payload": {
    "task_id": "04-17-mytask",
    "path": "outputs/api.md"
  }
}
```

### 响应

```json
{
  "type": "artifacts.mark",
  "payload": {
    "marked": true,
    "path": "outputs/api.md"
  }
}
```

---

## artifacts.unmark

取消 Artifact 标记。

### 请求

```json
{
  "type": "artifacts.unmark",
  "payload": {
    "task_id": "04-17-mytask",
    "path": "outputs/api.md"
  }
}
```

### 响应

```json
{
  "type": "artifacts.unmark",
  "payload": {
    "unmarked": true,
    "path": "outputs/api.md"
  }
}
```

---

## artifacts.global_list

获取全局 Artifact 列表（跨任务）。

### 请求

```json
{
  "type": "artifacts.global_list",
  "payload": {
    "task_id": "04-17-mytask",
    "ext": "md",
    "role": "output",
    "search": "api",
    "offset": 0,
    "limit": 50
  }
}
```

### 参数说明

| 参数 | 说明 |
|------|------|
| `task_id` | 按任务筛选（可选） |
| `ext` | 按扩展名筛选（可选） |
| `role` | 按角色筛选（可选） |
| `search` | 搜索关键词（可选） |
| `offset` | 分页偏移 |
| `limit` | 分页限制 |

### 响应

```json
{
  "type": "artifacts.global_list",
  "payload": {
    "artifacts": [
      {
        "id": "art_001",
        "path": "outputs/api.md",
        "name": "api.md",
        "ext": "md",
        "task_id": "04-17-mytask",
        "role": "output",
        "size": 1024,
        "created_at": 1234567890,
        "updated_at": 1234567900,
        "is_deleted": false
      }
    ],
    "total": 100,
    "offset": 0,
    "limit": 50
  }
}
```

---

## artifacts.search

搜索 Artifact。

### 请求

```json
{
  "type": "artifacts.search",
  "payload": {
    "query": "api",
    "task_id": "04-17-mytask",
    "offset": 0,
    "limit": 50
  }
}
```

---

## artifacts.get

获取单个 Artifact 详情。

### 请求

```json
{
  "type": "artifacts.get",
  "payload": {
    "artifact_id": "art_001"
  }
}
```

---

## artifacts.trace

获取 Artifact Trace（生产者/消费者）。

### 请求

```json
{
  "type": "artifacts.trace",
  "payload": {
    "artifact_id": "art_001"
  }
}
```

### 响应

```json
{
  "type": "artifacts.trace",
  "payload": {
    "artifact_id": "art_001",
    "produced_by": [
      {
        "run_id": "run_001",
        "task_id": "04-17-mytask",
        "agent_id": "小蜗牛",
        "status": "completed",
        "started_at": 1234567890,
        "finished_at": 1234567900
      }
    ],
    "used_by": [
      {
        "run_id": "run_002",
        "task_id": "04-17-mytask",
        "agent_id": "小蜗牛",
        "status": "completed",
        "started_at": 1234568000,
        "finished_at": 1234568100
      }
    ]
  }
}
```

---

## artifacts.filters

获取筛选选项（任务 ID、扩展名、角色）。

### 请求

```json
{
  "type": "artifacts.filters",
  "payload": {}
}
```

### 响应

```json
{
  "type": "artifacts.filters",
  "payload": {
    "task_ids": ["04-17-mytask", "03-27-another"],
    "extensions": ["md", "json", "txt"],
    "roles": ["output", "input", "modified"]
  }
}
```

---

## artifacts.reindex

重建 Artifact 索引。

### 请求

```json
{
  "type": "artifacts.reindex",
  "payload": {
    "force": true
  }
}
```

### 响应

```json
{
  "type": "artifacts.reindex",
  "payload": {
    "success": true,
    "stats": {
      "runs_count": 50,
      "artifacts_count": 100,
      "relations_count": 200
    },
    "duration_ms": 500
  }
}
```

---

## 数据结构

### ArtifactRecord

```typescript
interface ArtifactRecord {
  id: string;
  path: string;
  name: string;
  ext?: string;
  task_id?: string;
  role: string;
  size?: number;
  created_at?: number;
  updated_at?: number;
  is_deleted: boolean;
}
```

### RunRecord

```typescript
interface RunRecord {
  run_id: string;
  task_id: string;
  agent_id?: string;
  status: string;
  started_at?: number;
  finished_at?: number;
}
```

---

## Artifact 角色

| role | 说明 |
|------|------|
| `output` | Run 输出产物 |
| `input` | Run 输入文件 |
| `modified` | Run 修改的文件 |

---

## 前端调用示例

```typescript
// 任务 Artifact 列表
const paths = await artifactsList(taskId);

// 标记 Artifact
await artifactsMark(taskId, "outputs/api.md");

// 取消标记
await artifactsUnmark(taskId, "outputs/api.md");

// 全局列表
const result = await artifactsGlobalList({ task_id: taskId });

// Trace
const trace = await artifactsTrace("art_001");
```