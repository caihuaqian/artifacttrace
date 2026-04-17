# docsApi.md - Docs API

## 概述

Docs API 提供用户指南文档的获取功能。

---

## API 列表

| API | 说明 |
|-----|------|
| `docs.list` | 获取文档列表 |
| `docs.get` | 获取文档内容 |

---

## docs.list

获取所有文档列表。

### 请求

```json
{
  "type": "docs.list",
  "payload": {}
}
```

### 响应

```json
{
  "type": "docs.list",
  "payload": {
    "docs": [
      {
        "id": "getting-started",
        "title": "快速入门",
        "category": "guide",
        "path": "docs/guide/getting-started.md"
      },
      {
        "id": "agent-usage",
        "title": "Agent 使用",
        "category": "guide",
        "path": "docs/guide/agent-usage.md"
      }
    ]
  }
}
```

---

## docs.get

获取文档内容。

### 请求

```json
{
  "type": "docs.get",
  "payload": {
    "doc_id": "getting-started"
  }
}
```

### 响应

```json
{
  "type": "docs.get",
  "payload": {
    "doc": {
      "id": "getting-started",
      "title": "快速入门",
      "content": "# 快速入门\n\n...",
      "path": "docs/guide/getting-started.md"
    }
  }
}
```

---

## 文档目录结构

```
docs/
├── guide/
│   ├── getting-started.md
│   ├── agent-usage.md
│   └── artifact-management.md
└──── tech/
    ├── api/
    │   ├── runApi.md
    │   └── ...
    ├── backend/
    │   ├── FileWatcher.md
    │   └── ...
    └──── frontend/
        ├── TaskDetail.md
        └── ...
```

---

## 文档分类

| category | 说明 |
|----------|------|
| `guide` | 用户指南 |
| `tech` | 技术文档 |
| `api` | API 文档 |

---

## 前端使用

用于显示帮助文档和用户指南。

---

## 注意事项

1. **文档格式**：Markdown 格式
2. **路径相对**：相对于 workspace 目录
3. **实时更新**：文档修改后实时生效