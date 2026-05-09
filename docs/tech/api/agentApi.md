# agentApi.md - Agent API

## 概述

Agent API 提供 Agent 的 CRUD、历史记录、消息查询等功能。通过 WebSocket 调用。

---

## API 列表

| API | 类型 | 说明 |
|-----|------|------|
| `agents.list` | 查询 | 获取 Agent 列表 |
| `agents.get` | 查询 | 获取单个 Agent |
| `agents.create` | 创建 | 创建新 Agent |
| `agents.update` | 更新 | 更新 Agent 配置 |
| `agents.delete` | 删除 | 删除 Agent |
| `agents.history` | 查询 | 获取 Agent 历史记录 |
| `agents.history` (with run_id) | 查询 | 获取 Run 消息 |

---

## agents.list

获取所有 Agent 列表。

### 请求

```json
{
  "type": "agents.list",
  "payload": {}
}
```

### 响应

```json
{
  "type": "agents.list",
  "payload": {
    "agents": [
      {
        "id": "小蜗牛",
        "name": "小蜗牛",
        "description": "通用编程助手",
        "avatar": "🐌",
        "defaultModel": "openai-gpt-4",
        "toolPermissions": {
          "mode": "whitelist",
          "allowed": ["read_file", "write_file", "search_file"],
          "denied": ["delete_file", "run_shell"]
        },
        "metadata": {
          "version": "1.0",
          "createdAt": "2026-01-01"
        }
      }
    ]
  }
}
```

---

## agents.get

获取单个 Agent 详情。

### 请求

```json
{
  "type": "agents.get",
  "payload": {
    "agent_id": "小蜗牛"
  }
}
```

### 响应

```json
{
  "type": "agents.get",
  "payload": {
    "agent": { ... }
  }
}
```

---

## agents.create

创建新 Agent。

### 请求

```json
{
  "type": "agents.create",
  "payload": {
    "name": "数据分析助手",
    "description": "专门用于数据分析任务",
    "avatar": "📊",
    "default_model": "openai-gpt-4",
    "tool_permissions": {
      "mode": "whitelist",
      "allowed": ["read_file", "write_file", "call_agent"],
      "denied": []
    }
  }
}
```

### 参数说明

| 参数 | 必填 | 说明 |
|------|------|------|
| `name` | 是 | Agent 名称 |
| `description` | 否 | Agent 描述 |
| `avatar` | 否 | Agent 头像（emoji） |
| `default_model` | 否 | 默认模型 |
| `tool_permissions` | 否 | 工具权限配置 |

### 响应

```json
{
  "type": "agents.create",
  "payload": {
    "agent": { ... }
  }
}
```

---

## agents.update

更新 Agent 配置。

### 请求

```json
{
  "type": "agents.update",
  "payload": {
    "agent_id": "小蜗牛",
    "name": "新名称",
    "description": "新描述",
    "tool_permissions": {
      "mode": "all",
      "allowed": [],
      "denied": []
    }
  }
}
```

### 响应

```json
{
  "type": "agents.update",
  "payload": {
    "agent_id": "小蜗牛",
    "updated": true
  }
}
```

---

## agents.delete

删除 Agent。

### 请求

```json
{
  "type": "agents.delete",
  "payload": {
    "agent_id": "小蜗牛"
  }
}
```

### 响应

```json
{
  "type": "agents.delete",
  "payload": {
    "success": true
  }
}
```

---

## agents.history

获取 Agent 历史记录。

### 请求

```json
{
  "type": "agents.history",
  "payload": {
    "agent_id": "小蜗牛"
  }
}
```

### 响应

```json
{
  "type": "agents.history",
  "payload": {
    "runs": [
      {
        "id": "run_001",
        "status": "completed",
        "preview": "分析代码项目...",
        "created_at": "2026-04-17T10:00:00Z"
      }
    ]
  }
}
```

---

## agents.history (with run_id)

获取特定 Run 的消息记录。

### 请求

```json
{
  "type": "agents.history",
  "payload": {
    "agent_id": "小蜗牛",
    "run_id": "run_001"
  }
}
```

### 响应

```json
{
  "type": "agents.history",
  "payload": {
    "messages": [
      {
        "role": "user",
        "content": "请分析这个代码文件"
      },
      {
        "role": "assistant",
        "content": "我来分析..."
      }
    ]
  }
}
```

---

## 数据结构

### Agent

```typescript
interface Agent {
  id: string;
  name: string;
  description?: string;
  avatar?: string;
  defaultModel?: string;
  toolPermissions: ToolPermissions;
  metadata: AgentMetadata;
}
```

### ToolPermissions

```typescript
interface ToolPermissions {
  mode: 'all' | 'whitelist' | 'blacklist';
  allowed: string[];
  denied: string[];
}
```

### 权限模式说明

| mode | 说明 |
|------|------|
| `all` | 允许所有工具 |
| `whitelist` | 只允许 `allowed` 列表中的工具 |
| `blacklist` | 禁止 `denied` 列表中的工具 |

---

## 前端调用示例

```typescript
// 获取 Agent 列表
const agents = await agentsList();

// 创建 Agent
const newAgent = await agentsCreate({
  name: "数据分析助手",
  description: "专门用于数据分析",
});

// 更新 Agent
await agentsUpdate({
  agent_id: "小蜗牛",
  tool_permissions: { mode: "all", allowed: [], denied: [] },
});

// 删除 Agent
await agentsDelete("小蜗牛");

// 获取历史
const history = await agentsHistory("小蜗牛");

// 获取消息
const messages = await agentsHistoryMessages("小蜗牛", "run_001");
```