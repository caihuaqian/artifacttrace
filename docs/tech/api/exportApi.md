# exportApi.md - Export API

## 概述

Export API 提供 Prompt 导出功能，用于调试和分析。

---

## API 列表

| API | 说明 |
|-----|------|
| `export.prompt` | 导出 Prompt 内容 |

---

## export.prompt

导出指定 Run 的 Prompt 内容。

### 请求

```json
{
  "type": "export.prompt",
  "payload": {
    "run_id": "run_001",
    "format": "markdown"
  }
}
```

### 参数说明

| 参数 | 说明 |
|------|------|
| `run_id` | Run ID |
| `format` | 输出格式（markdown/json） |

### 响应

```json
{
  "type": "export.prompt",
  "payload": {
    "run_id": "run_001",
    "prompt": "# Agent Guidelines\n\n...\n\n# History Context\n\n...\n\n# User Request\n\n...",
    "layers": [
      { "layer": 1, "tokens": 500 },
      { "layer": 2, "tokens": 1000 },
      { "layer": 5, "tokens": 100 },
      { "layer": 6, "tokens": 2000 },
      { "layer": 7, "tokens": 50 }
    ],
    "total_tokens": 3650
  }
}
```

---

## 导出格式

### markdown

```markdown
# Agent Guidelines (Layer 1)

[AGENTS.md 内容]

---

# Tool Usage Patterns (Layer 1)

[TOOLS.md 内容]

---

# History Context (Layer 2)

[历史摘要和消息]

---

# Current Environment (Layer 5)

[工作目录、UI 状态等]

---

# Working Set (Layer 6)

[打开文件的内容]

---

# User Request (Layer 7)

[用户输入]
```

### json

```json
{
  "layers": {
    "layer1": { "content": "...", "tokens": 500 },
    "layer2": { "content": "...", "tokens": 1000 },
    "layer5": { "content": "...", "tokens": 100 },
    "layer6": { "content": "...", "tokens": 2000 },
    "layer7": { "content": "...", "tokens": 50 }
  },
  "total_tokens": 3650
}
```

---

## 使用场景

1. **调试 Prompt**：分析 Prompt 结构和内容
2. **Token 分析**：统计各层 Token 占比
3. **问题排查**：排查 Agent 响应异常原因
4. **优化调整**：优化 Prompt 构建

---

## 注意事项

1. **敏感信息**：导出可能包含敏感信息，谨慎处理
2. **大 Prompt**：大 Prompt 导出可能耗时
3. **格式选择**：markdown 便于阅读，json 便于分析