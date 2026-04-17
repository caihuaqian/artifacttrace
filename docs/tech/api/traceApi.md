# traceApi.md - Trace API

## 概述

Trace API 提供 Trace 关系查询功能，用于追踪 Artifact 和 Run 之间的关系。

---

## API 列表

| API | 说明 |
|-----|------|
| `trace.artifact` | 获取 Artifact 的 Trace |
| `trace.run` | 获取 Run 的 Trace |
| `trace.relations` | 获取关系列表 |

---

## trace.artifact

获取 Artifact 的生产者/消费者关系。

### 请求

```json
{
  "type": "trace.artifact",
  "payload": {
    "artifact_path": "outputs/api.md",
    "task_id": "04-17-mytask"
  }
}
```

### 响应

```json
{
  "type": "trace.artifact",
  "payload": {
    "artifact_path": "outputs/api.md",
    "produced_by": [
      {
        "run_id": "run_001",
        "task_id": "04-17-mytask",
        "agent_id": "小蜗牛",
        "event_type": "artifact_created",
        "timestamp": 1234567890
      }
    ],
    "used_by": [
      {
        "run_id": "run_002",
        "task_id": "04-17-mytask",
        "agent_id": "小蜗牛",
        "event_type": "read_file",
        "timestamp": 1234568000
      }
    ]
  }
}
```

---

## trace.run

获取 Run 的 Trace 事件列表。

### 请求

```json
{
  "type": "trace.run",
  "payload": {
    "run_id": "run_001"
  }
}
```

### 响应

```json
{
  "type": "trace.run",
  "payload": {
    "run_id": "run_001",
    "events": [
      {
        "event_type": "run_started",
        "timestamp": 1234567890
      },
      {
        "event_type": "model_call_started",
        "timestamp": 1234567895
      },
      {
        "event_type": "tool_call_started",
        "timestamp": 1234567900
      },
      {
        "event_type": "artifact_created",
        "timestamp": 1234567910,
        "data": {
          "path": "outputs/api.md"
        }
      },
      {
        "event_type": "run_completed",
        "timestamp": 1234567920
      }
    ]
  }
}
```

---

## trace.relations

获取 Artifact 和 Run 的关系列表。

### 请求

```json
{
  "type": "trace.relations",
  "payload": {
    "task_id": "04-17-mytask",
    "run_id": "run_001",
    "relation_type": "produces"
  }
}
```

### 参数说明

| 参数 | 说明 |
|------|------|
| `task_id` | 按任务筛选 |
| `run_id` | 按 Run 筛选 |
| `relation_type` | 关系类型筛选 |

### 响应

```json
{
  "type": "trace.relations",
  "payload": {
    "relations": [
      {
        "run_id": "run_001",
        "artifact_path": "outputs/api.md",
        "relation_type": "produces",
        "timestamp": 1234567910
      }
    ]
  }
}
```

---

## 关系类型

| relation_type | 说明 |
|----------------|------|
| `produces` | Run 产生了 Artifact |
| `consumes` | Run 读取了 Artifact |
| `modifies` | Run 修改了 Artifact |

---

## Trace 数据来源

### trace.jsonl

每个 Run 目录包含 trace.jsonl：

```jsonl
{"event_type":"run_started","run_id":"run_001","timestamp":1234567890}
{"event_type":"artifact_created","run_id":"run_001","data":{"path":"outputs/api.md"},"timestamp":1234567910}
{"event_type":"run_completed","run_id":"run_001","timestamp":1234567920}
```

---

## 前端使用

### ArtifactTraceDrawer

点击 Artifact 文件时显示：

- 生产者列表（哪个 Run 创建）
- 消费者列表（哪个 Run 使用）

### RunProcessViewer

查看单个 Run 的执行过程：

- 模型调用
- 工具调用
- Artifact 创建

---

## 注意事项

1. **事件顺序**：按时间戳排序
2. **关系推断**：从 tool_call 推断文件关系
3. **跨任务 Trace**：支持跨任务查询关系
4. **索引加速**：Artifact Indexer 提供快速查询