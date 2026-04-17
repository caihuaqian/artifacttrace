# historyApi.md - History API

## 概述

History API 提供历史压缩、Token 估算等功能。通过 WebSocket 调用。

---

## API 列表

| API | 说明 |
|-----|------|
| `history.compact` | 压缩历史消息 |
| `history.estimate_tokens` | 估算 Token 数量 |

---

## history.compact

压缩历史消息，生成摘要。

### 请求

```json
{
  "type": "history.compact",
  "payload": {
    "task_id": "04-17-mytask",
    "model_id": "openai-gpt-4",
    "max_tokens": 4000
  }
}
```

### 参数说明

| 参数 | 说明 |
|------|------|
| `task_id` | 任务 ID |
| `model_id` | 用于生成摘要的模型 |
| `max_tokens` | 最大 Token 数量限制 |

### 响应事件

压缩完成后发送事件：

```json
{
  "type": "history.compacted",
  "payload": {
    "task_id": "04-17-mytask",
    "summary_id": "sum_001",
    "compacted_runs": 10,
    "saved_tokens": 5000
  }
}
```

---

## history.estimate_tokens

估算历史 Token 数量。

### 请求

```json
{
  "type": "history.estimate_tokens",
  "payload": {
    "task_id": "04-17-mytask"
  }
}
```

### 响应

```json
{
  "type": "history.estimate_tokens",
  "payload": {
    "task_id": "04-17-mytask",
    "total_tokens": 10000,
    "history_summary_tokens": 500,
    "history_messages_tokens": 8000,
    "recent_messages_tokens": 1500
  }
}
```

---

## 历史结构

### Layer 2: 历史摘要 + 历史消息

Prompt Build 中的历史层：

```
┌─────────────────────────────────────────────┐
│ Layer 2: History Summary + History Messages │
├─────────────────────────────────────────────┤
│                                             │
│ ## History Summary                          │
│                                             │
│ [压缩后的摘要内容]                          │
│                                             │
│ ## Recent History Messages                  │
│                                             │
│ [最近的原始消息，保留完整上下文]            │
│                                             │
└─────────────────────────────────────────────┘
```

---

## 压缩触发时机

| 时机 | 说明 |
|------|------|
| Token 超过阈值 | 自动触发压缩 |
| 用户手动请求 | 点击压缩按钮 |
| Run 完成后 | 检查是否需要压缩 |

---

## 压缩流程

1. **收集历史消息**：从 trace.jsonl 提取消息
2. **生成摘要**：调用 LLM 生成摘要
3. **保存摘要**：写入 `history_summary.json`
4. **更新统计**：发送 `task.history_stats_updated` 事件
5. **通知前端**：发送 `history.compacted` 事件

---

## 前端状态更新

### task.history_stats_updated

```json
{
  "type": "task.history_stats_updated",
  "payload": {
    "task_id": "04-17-mytask",
    "history_summary_tokens": 500,
    "history_messages_tokens": 8000,
    "has_summary": true,
    "recent_messages_count": 5
  }
}
```

---

## HistoryStatusBar 组件

前端显示历史状态：

- Token 统计（摘要/消息）
- 压缩状态指示
- 手动压缩按钮

---

## 注意事项

1. **压缩不可逆**：压缩后原始消息被替换为摘要
2. **保留最近消息**：最近的 N 条消息保留完整内容
3. **Token 预算**：压缩需在 Token 预算内进行
4. **异步执行**：压缩是异步操作，不阻塞 Run